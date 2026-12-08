---
name: vibec
description: 在 vibec 中按 issue、小 PR、评论与 UAT 协作，并补写/更新函数白话说明。当用户说“更新画布”“补说明”“vibec -C <主工程根目录> stale”“同步 vibec”，或在一个含 .vibec/ 目录的工程里改完代码、准备交付本轮修改时使用。通过 vibec CLI 读取待处理函数、阅读源码、用大白话写回说明。也用于执行从 vibec 画布导出的修改提示词。
---

# vibec：协作循环与白话说明

vibec 是用户读代码用的桌面工具，它有两个视角：
- **代码视角**：真实源码，由你（AI）来写。
- **画布视角**：函数卡片、调用线、线程图。结构由 vibec 自动解析，**卡片上的白话说明由你来写**。

每段说明都绑定了对应函数体的哈希，并自动记录直接调用函数与读写全局变量的依赖指纹。函数自身一改，它的说明就会在画布上变红，标成“待重读”；依赖变了但自身未改时，会标成弱提示“可能过期”。
你的任务是让说明始终和代码一致，并且**让一个熟悉单片机但不熟悉 Linux C++ 的工程师一读就懂**。

## 分析范围

开工前运行 `vibec -C <主工程根目录> scope`（结构化结果用 `vibec -C <主工程根目录> scope --json`），查看库代码判定依据和候选目录。库文件保留解析和跳转；库函数不进入画布、线程、待说明、函数审阅和覆盖率。

检查候选目录的源码来源、版权声明和统一函数前缀，判断是否属于第三方、厂商或 RTOS 代码。**向用户说明具体理由并得到确认后**，再运行 `vibec -C <主工程根目录> scope --set-library <相对路径>`。误判用 `vibec -C <主工程根目录> scope --unset-library <相对路径>` 纳入工程分析。不要给库代码写白话说明。

`exclude` 会完全跳过扫描；旧配置保留第三方 exclude 项时，按 scope 提示检查配置，不强制迁移。

## 循环

```bash
vibec -C <主工程根目录> stale -l 15                 # 1. 列出缺说明/已过期的函数（已按重要程度排序）
vibec -C <主工程根目录> show "<ID>"                 # 2. 逐个阅读：源码 + 谁调它 + 它调谁 + 旧说明
# 3. 把说明写进临时 JSON 文件（不要在命令行里拼中文引号）
vibec -C <主工程根目录> annotate -f .vibec/tmp-annotate.json   # 4. 写回（哈希由 CLI 计算，不要手改 annotations.json）
vibec -C <主工程根目录> stale -l 15                 # 5. 重复，直到用户要的范围清零
```

- 所有命令必须用 `-C <主工程根目录>` 指定工程。
- 本轮**改过的函数必须处理**。其余缺失的说明按 `stale` 的顺序补，用户没要求全量补齐时，补前 15 到 30 个就停下来报告。
- `vibec -C <主工程根目录> stale` 还会列出“可能过期”一节（函数自身没改，但直接调用的函数或读写的全局变量变了，并给出原因）。处理 `stale` 时也要逐一检查这些项：看源码确认依赖变动是否影响该函数行为，必要时更新说明；确认说明仍然准确时也要重新执行 `vibec -C <主工程根目录> annotate` 写回，CLI 会自动刷新依赖指纹并消除“可能过期”标记（AI 无需手动提供依赖指纹）。
- 函数被删除或改名之后，运行 `vibec -C <主工程根目录> prune` 清掉旧说明。
- 写完删掉临时 JSON 文件。
- `vibec -C <主工程根目录> show` 里如果出现“用户备注”，那是用户自己写的疑问或现场信息：写说明时要参考（比如用户问的问题，能回答就写进 note），但不要修改 `.vibec/layout.json`。

## JSON 格式

```json
{
  "functions": [
    {
      "id": "src/lidar/lidar_processing.cpp#LidarProcessing::levelMeterDetectWorker",
      "summary": "物位计后台线程：等任务、算物料最高点、存结果",
      "steps": [
        "睡着等，直到队列里来了新点云或收到退出信号",
        "取出最新一帧（旧的直接丢掉，只算最新的）",
        "调 detectLevelMeter 算出物料最高点高度",
        "存进 latest_lm_z_，主线程下次写 PLC 时会读到"
      ],
      "note": "latest_lm_z_ 被两个线程同时读写，靠 lm_mutex_ 保护"
    }
  ],
  "flows": [
    { "from": "LidarProcessing::enqueueLevelMeterDetection", "to": "LidarProcessing::levelMeterDetectWorker", "label": "lm_queue_：待测点云" }
  ]
}
```

`id` 用 `vibec -C <主工程根目录> stale` 或 `vibec -C <主工程根目录> show` 打印出来的完整 ID。只要能唯一确定函数，也可以写 `Class::method` 这种限定名。

## 积木块标签（让“函数积木”视图可读）

用户在 vibec 里双击函数，会看到函数体被拆成积木：判断、循环、调用、返回。没有标签的块直接显示原始代码，所以**线程入口、常驻循环、核心流程函数都要补块标签**。

```bash
vibec -C <主工程根目录> blocks "<ID>"     # 打印积木结构，每行开头是绝对行号
```

```json
{ "functions": [ { "id": "task_modbusTCP", "summary": "", "blocks": {
    "197": "自动跟踪关着吗？",
    "202": "睡着等，直到网页打开跟踪时发 cond 叫醒",
    "208": "从 PLC 读起升高度、箱型 → track_config"
} } ] }
```

- `summary` 留空表示“只补块标签”，会合并进已有说明。说明已经过期时不能这么做，必须连同 summary 一起重写。
- 键是 `vibec -C <主工程根目录> blocks` 输出里的**绝对行号**。CLI 会把它换算成相对函数首行的偏移来存，所以函数上方的代码变动不会让标签错位。
- **判断块**写成问句：`连接失败？`、`跟踪开着吗？`。
- **循环块**写清楚“循环什么、多久一次”：`逐台相机`、`一直循环，每 100 ms 一次`。
- **调用块**写成“为了什么而调用”，不要重复函数名。被调函数已有说明时，可以不写。
- 只打印日志的语句会被自动折叠，不用写标签。

## 写法规则（最重要）

**summary**：一句话，30 字以内，说清**这个函数在整个系统里负责什么**，不要讲怎么实现的。
- 好：`主循环每帧调用：拿雷达快照，算车长车高，结果交给 PLC`
- 差：`调用 tryCaptureSnapshot 并根据 algorithm.mode 分派到 processTm16Snapshot`

**steps**：3 到 6 步，每步 30 字以内。像单片机里写流程注释一样，按执行顺序来。
- 用**业务词**（车帮、雨棚、地磅、PLC 寄存器、物位计），不用代码词。实在需要提到变量名时，放在句尾的括号里。
- 有判断就写成“如果……就……，否则……”。有循环就写“每 100 ms 一次”。
- 数字都换算成**物理单位**再写。如果代码里的坐标和物理尺寸之间有换算关系（比如系统坐标是实际尺寸的 2 倍），就写真实尺寸，并在 note 里说明换算关系。
- 简单函数（读取器、设置器这类，少于 5 行）只写 summary，steps 留空。

**note**：只写读代码的人**必须知道的坑**，没有就不写。优先写这几类：
- 线程安全：哪个变量被哪几个线程共享、用什么保护
- 硬编码的 IP、账号、阈值
- 失败时的行为（抛异常、返回旧值、静默跳过）
- 你不确定的地方，写成 `（待确认）……`

note 若是需要用户确认或选择的问题，同时给 `choices`：2～3 个简短中文选项，例如 `["是有意的，保持", "是问题，改成分组 2"]`。纯提示性的 note 不给 choices。

**flows**：只登记**解析器看不到**的数据流，比如一个函数往队列里放数据、另一个线程从队列里取，或者 A 写共享缓存、B 读共享缓存、回调注册等等。label 写成 `对象名：传的是什么`。普通的函数调用不要写进 flows。

**禁止**：
- 照着代码一行一行翻译。
- 凭函数名猜功能。必须读过源码再写。
- 为了凑步数硬拆步骤。

## 处理用户回答

运行 `vibec -C <主工程根目录> answers` 查看用户对问题的回答（`vibec -C <主工程根目录> answers --json` 可读取结构化结果）。按回答修改代码或更新说明；更新说明时改掉或删掉对应的 note，去掉已解决问题的 choices。处理完再运行 `vibec -C <主工程根目录> answers` 确认，随后运行 `vibec -C <主工程根目录> stale`，补齐本轮改动涉及的说明。回答由用户维护，不要修改 layout.json。


## 确定性代码检查

每次改完代码、提交或交付本轮修改前，先在工程根目录运行：

```bash
vibec -C <主工程根目录> check           # 中文摘要输出，按错误 / 警告 / 提示分组
vibec -C <主工程根目录> check --json    # 结构化 JSON 输出
```

- 必须优先修复所有 `error` 级问题（例如中断中调用非 `FromISR` API、中断内阻塞延时等）。
- 若存在客观原因无法立即修改或确属刻意设计，须在最终汇报中逐条向用户明确说明。
- 一并排查 `warn` 级并发/临界区/`volatile` 提示，及时补齐保护或在汇报中说明取舍。


## 协作循环（v0.2.0）

issue 是功能意图，每个 issue 自动建立 feat/<id>-<短述>，目标为 main（没有 main 时为 master）。小 PR 必须挂在 issue 下，一笔改动一个意图，能单独合并、编译通过；每个 issue 一轮最多提交 3 个待审 PR，余下排队。先处理用户评论，再做新需求。

### 真实分支交付

1. 先运行 `vibec -C <主工程根目录> loop state` 查看 issue、名下 PR、未处理评论数和下一步建议。运行 `vibec -C <主工程根目录> pr show <prId>` 读取五段说明、未处理评论及其锚点、检查结果与登记的分支/head。先处理评论再推进需求。
2. 独立 worktree 推荐目录为 `<工程目录>/../<工程名>-wt/<分支名>`：

```bash
git worktree add <工程目录>/../<工程名>-wt/<分支名> -b pr/<issue>-<短述> feat/<issue>-<短述>
```

叠栈时最后一个参数改为被依赖 PR 的分支，并在登记时加 `--stack-on <prId>`。不要在用户主工作区切分支。

3. 在独立 worktree 正常修改、编译、测试、更新受影响函数的白话说明，再 git commit。提交信息用中文。
4. issue 第一轮就写好 UAT 教程草稿（2–4 条「操作 → 应看到」）和 Markdown 功能汇总草稿，随首个小 PR 一并保存。之后每交一个小 PR，都判断 UAT 是否需要调整，并在 `uat` 中声明 `impact`（`none` / `updated`）和一句话 `note`。`updated` 时同时更新教程；推荐在 desc.json 中携带 `tutorial` 和 `summary`，一次提交完成保存，也可先使用 `uat tutorial` 命令。
5. 写 UTF-8 desc.json，经 `vibec -C <主工程根目录> pr submit --issue <id> --branch <pr分支> --title <标题> --file desc.json` 登记，也可从 stdin 输入 JSON。不得把文件全文喂给 CLI 造提交。

```json
{
  "sections": {
    "what": "一句话说明改动意图",
    "why": "解释真实取舍",
    "principle": "只讲本次用到的原理，锚定 file:line，并给具体数值例子",
    "impact": "说明线程、中断、共享变量、数据流与调用方的影响",
    "verify": "编译、测试证据；自动验证不了的写清手动动作和观察结果"
  },
  "replies": [{"commentId": "评论标识", "text": "具体回应及修改证据"}],
  "uat": {"impact": "updated", "note": "新增串口查询操作"},
  "tutorial": [{"do": "串口发送 `T?`", "expect": "回复 `temp=xx.x,alarm=0/1`"}],
  "summary": "## 功能汇总\n- 支持串口温度与报警查询"
}
```

vibec 会在该提交的临时 detached worktree 上运行确定性 checks，结果作为自动证据保存。检查失败仍可登记，应在验证说明中解释。

**Markdown 表达格式**：PR 五段说明（`sections` 的 `what` / `why` / `principle` / `impact` / `verify`）、评论回复（`replies[].text`）、功能汇总（`summary`）和 UAT 条目均应使用 **Markdown**（标题、列表、表格、`` `行内代码` ``、代码块均可，可少量 HTML）。段落必须分行分点，不要把多件事挤成一整段。

循环查询与动作命令默认输出简洁中文摘要。`issue new`、`pr submit` 等动作成功后只返回结果与告警；无需再次读取完整状态来确认成功。需要机器处理完整字段时追加 `--json`：

```bash
vibec -C <主工程根目录> loop state --json --no-graph  # 获取教程、报告、userSteps 等完整循环字段，省略 Git 树
vibec -C <主工程根目录> loop state --json             # 同时需要 Git 树时使用
vibec -C <主工程根目录> pr show <prId> --json          # 需要完整 diff、已处理评论或回复时使用
vibec -C <主工程根目录> loop changes <prId> --json     # 按函数分组的新旧源码
vibec -C <主工程根目录> loop file <prId> <相对路径> --json # 文件完整新旧源码
```

`issue list`、`pr list` 也默认返回摘要，按需加 `--json`。`loop act`、`loop summary`、`loop sync`、`uat tutorial` 及用户动作命令同样遵循此输出约定；输入的 JSON 格式保持不变。

打回后继续在同一 PR 分支提交，逐条回应未处理评论，使用 replies 再次登记；同一分支更新原 PR、恢复待审。叠栈底层被打回时上层阻塞，需先修复底层。

### 最终 PR 与 UAT

小 PR 合并后系统自动尝试将主干同步进 feat；最终合并后也会尝试同步其他未关闭 issue。无冲突时无需另开一轮 AI；出现 `syncConflict` 时在 feat 上解冲突并确认编译、测试通过。第一轮保存草稿后，随每个 PR 维护教程与汇总，全部小 PR 合并且教程已存在时直接等待用户验收；教程缺失时补写。可单独运行 `vibec -C <主工程根目录> loop summary <issueId> --file summary.json` 写功能汇总，JSON 为 `{ "summary": "使用 Markdown 分点写明目标、实际完成情况及后续事项" }`。

也可用 `vibec -C <主工程根目录> uat tutorial <issueId> --file steps.json` 写开发期轻量验收教程，输入步骤数组或 `{ "steps": [...] }`：
- **条数**：写成 **2–4 条“行为清单”**（上限 **6** 条，超出命令会报错要求精简）。
- **写法**：每条一句「操作 → 应看到」，必填 `do` 和 `expect`；`fail` 可选（一般不填，仅必要时补充），`source` 默认 `"ai"`（可省略）。内容支持 Markdown 分点/行内代码。
- **只写用户能直接观察的行为**（上板现象、串口输出、界面表现等），**禁止**让用户核对 git 历史、提交号、代码行号或源码内容。可参考小 PR 第⑤段和 `state.userSteps` 中的用户积累步骤。

```json
[
  {
    "do": "串口发送 `T?`",
    "expect": "回复 `temp=xx.x,alarm=0/1`"
  }
]
```

UAT 不过时阅读报告、逐步结果和提示词中的图片绝对路径，在同一 feat 下另开修复 PR。报告绑定 feat HEAD 与教程内容；自动同步改变 feat HEAD 或更新教程后需要重新验收，自动同步保留教程。

**AI 不得执行 PR 合并、整摞合并、评论打回、UAT 报告提交、最终合并，也不得绕过界面直接 git merge 到主干。以上动作由用户执行。** AI 只能正常提交真实 PR 分支、登记/更新、回应评论、同步主干进 feat、写汇总与教程。

循环数据与自动同步的 `SKILL.md` 位于 `git rev-parse --git-common-dir` 指向的公共目录下的 `vibec/`（非 git 仓库的 `SKILL.md` 退回 `.vibec/SKILL.md`），全部 worktree 共享，与分支切换无关且不弄脏工作区；不要手工写这些 JSON。白话说明仍存 `.vibec/annotations.json` 并跟代码提交，用户备注与回答继续保留。

一轮完成后汇报 PR 标识、所属 issue、分支和提交、每条评论的回应、自动验证与需用户执行的教程步骤、剩余工作。


## 画布需求清单与对账

issue.needs 是用户在画布上提交的结构化意图，保留 needId、函数 ID、stepKey、before/after 与白话文本。先逐条阅读 needs，再实现代码。登记 PR 时在 desc.json 顶层填写 `"fulfills": ["needId", "..."]`，只声明本 PR 实现的条目。vibec 用本 PR base/head 的真实函数差异核实声明：声明且函数改动为已实现，声明但函数未动为待核实，未声明为没做；不属于需求的函数改动单独列出。不要把改动 .vibec 数据文件当作实现业务需求。

## 补写说明任务（annot）

提示词中的 annot 范围可能是选中的函数、整个工程缺说明的函数或过期的函数。只更新说明，不走 PR。使用上文 annotate CLI 写入 `.vibec/annotations.json`，由 CLI 计算函数哈希与依赖指纹。每个逻辑块都要写 blocks 白话标签：annotate 输入仍使用 blocks 命令输出的绝对行号，持久化 blocks 键为块相对函数首行的行偏移，与画布步骤 ID「函数ID:块行偏移」一致。保留其它函数的说明和用户备注。


## 代理身份

所有 AI 提交必须填写 agent 为 harness 自己的小写短名：claude-code、codex、gemini-cli、opencode、cline、openclaw、qwen-code、cursor、antigravity（未知短名原样保留）。desc.json 顶层 agent 覆盖 PR、教程和汇总；replies 与 tutorial 条目可分别填写 agent。单独写教程与汇总也填写 agent；annotate 顶层或每个 functions 条目填写 agent。不要冒用其他代理。
`pr submit`、`uat tutorial` 和 `loop summary` 支持 `--agent <短名>`；显式参数优先于 JSON 顶层字段。
