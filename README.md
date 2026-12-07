<p align="center">
  <img src="docs/images/icon.png" alt="vibec 图标" width="96" height="96" />
</p>
<h1 align="center">vibec</h1>
<p align="center">
  <a href="https://github.com/ana52070/vibec/stargazers"><img src="https://img.shields.io/github/stars/ana52070/vibec?style=flat-square" alt="GitHub stars" /></a>
  <a href="https://github.com/ana52070/vibec/releases/latest"><img src="https://img.shields.io/github/v/release/ana52070/vibec?style=flat-square" alt="最新版本" /></a>
  <a href="https://github.com/ana52070/vibec/releases"><img src="https://img.shields.io/github/downloads/ana52070/vibec/total?style=flat-square" alt="下载量" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT 许可证" /></a>
  <img src="https://img.shields.io/badge/平台-Windows-0078D4?style=flat-square" alt="平台 Windows" />
</p>
<p align="center">简体中文 · <a href="README.en.md">English</a></p>
<p align="center"><strong>vibec 得越多，你对 AI 代码负责的能力越强：issue → 小 PR → 审阅 → UAT，全部长在 Git 上。</strong></p>
<p align="center">
  <a href="https://github.com/ana52070/vibec/releases/latest">下载</a> ·
  <a href="examples/stm32-freertos-demo">示例工程</a>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/workspace-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/images/workspace.png" />
    <img src="docs/images/workspace.png" alt="线程画布：上电入口、四个任务与串口中断，带调用关系和待回答提醒" width="1200" />
  </picture>
</p>

vibec 是给 vibecoding 用的 Windows 桌面客户端。代码是 AI 写的，你可能解释不清、看不懂、不敢负责——vibec 就是为这种焦虑做的。

你在 Claude Code、Codex 等 harness 里让 AI 写代码，vibec 把协作组织成一条基于 Git 的循环：你提 **issue**，vibec 开 feat 分支；AI 在独立 worktree 里交回一个个**小 PR**，每个都带五段说明（改了什么 / 为什么 / 原理 / 影响哪儿 / 怎么验证）；你逐个**审阅**，看懂就合并、不懂就评论打回；全部合完后照教程做 **UAT 人工验收**、贴图留证，验收通过才合进主干。线程画布和编辑器是审阅时的背景地图。

<table>
  <tr>
    <td width="50%">🧵 <strong>先读线程，再读代码</strong><br />用线程泳道、调用卡片和数据流理解工程，从全局逐层进入函数。</td>
    <td width="50%">💬 <strong>批量往返，不来回横跳</strong><br />提示词生成器一次勾选多个 issue 和未处理评论，AI 一批干完再回来。</td>
  </tr>
  <tr>
    <td>⌨️ <strong>读写在同一个工作区</strong><br />标签页编辑器、全工程补全、跳转定义、GBK 编码、快速搜索与内置终端。</td>
    <td>🔍 <strong>一次只审一件事</strong><br />小 PR 按函数分组展示新旧对比，评论锚在具体行上，确定性检查结果作为自动证据。</td>
  </tr>
  <tr>
    <td>🌳 <strong>Git 树是首页</strong><br />main 主干、每个 issue 的 feat 环、小 PR 节点、UAT 标记，项目全貌一眼看完。</td>
    <td>🛡️ <strong>负责靠行为，不靠自报</strong><br />合过哪些 PR、提过什么评论、UAT 报告填得多细，就是你负责的证据。</td>
  </tr>
</table>

## ✨ 功能

<table>
  <tr>
    <td width="42%" valign="top"><h3>线程画布</h3><p>一个线程一列，关键函数按调用顺序排列，其余收在列头的“+N”中。绿色线表示开线程，红色虚线表示叫醒或传数据；共享变量用“变量 × 线程”的读写矩阵展示。</p><p>右键拖动平移，左键框选多张卡片一起拖；用备注和便签记录自己的理解，位置自动保存。</p></td>
    <td width="58%"><img src="docs/images/workspace.png" alt="线程画布、调用线和共享变量入口" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/logic.png" alt="uart_task 函数逻辑大纲与右侧源码" width="720" /></td>
    <td valign="top"><h3>函数逻辑大纲</h3><p>双击卡片，把函数体读成判断、循环、调用和返回的缩进大纲。AI 为关键块补白话标签，日志语句淡化。</p><p>点 ▸ 就地展开被调函数，双击继续进入；悬停逻辑行，右侧源码高亮对应位置。</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>白话说明与 ⚠ 问答</h3><p>函数卡片显示职责、步骤和需要确认的提醒。函数体哈希变化后，原说明标成“待重读”，让 AI 有针对性地更新。</p><p>AI 可附上 choices 选项，你可以选一项、自定义回答或忽略。待处理回答自动并入“复制给 AI 的提示词”，AI 也能通过 <code>vibec answers</code> 读取并处理。</p></td>
    <td><img src="docs/images/question.png" alt="采温函数逻辑页：关于报警回差的提醒与选项回答框" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/editor.png" alt="CodeMirror 编辑器与 USART 符号补全，USART1 位于首位" width="720" /></td>
    <td valign="top"><h3>能直接修改的源码编辑器</h3><p>CodeMirror 语法高亮、函数上方白话说明、Git 行标记、Tab 智能缩进；全工程符号补全包含库头文件里的宏、函数和枚举，Ctrl+点击 / F12 跳转定义。</p><p>Ctrl+S 保存并检查外部修改冲突。自动识别 UTF-8、UTF-8 BOM、GBK（GB2312），按原编码保存，也可重开或转码。</p><p>标签页支持拖动排序、右键菜单和左右拆分；右下角状态栏显示行列、缩进、编码、换行符和语言。</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>搜索与 Ctrl+P 快速打开</h3><p>Ctrl+Shift+F 全局搜索，支持正则、区分大小写和全词匹配。Ctrl+P 模糊查找文件或函数，也能用中文白话说明搜函数；加 <code>:行号</code> 直接定位。</p><p>资源管理器提供 VS Code 式右键菜单：新建、重命名、删除到回收站、复制路径和在文件资源管理器中显示。</p></td>
    <td><img src="docs/images/quickopen.png" alt="Ctrl+P 用中文“温度”查找相关函数" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/git.png" alt="Git 未提交改动、暂存区、提交说明与函数审阅面板" width="720" /></td>
    <td valign="top"><h3>按函数审阅，再暂存和提交</h3><p>查看单个提交、本分支相对主线的改动或未提交改动。变动函数按线程分组，画布同步高亮，源码显示新旧对比。</p><p>勾选“已审”后，函数再次变化会自动恢复为未审。支持逐文件或全部暂存、取消暂存，以及填写说明后提交。</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>分析范围：让库代码回到背景</h3><p>自动识别 FreeRTOS、CMSIS、STM32 标准库 / HAL、启动文件、lwIP、3rdpart 等常见库代码。资源管理器显示“库”标记，右键可切换。</p><p>库代码保留解析、符号补全和跳转，不进入画布、待说明列表、函数审阅和覆盖率。AI 用 <code>vibec scope</code> 查看判定依据，经用户确认后调整标记。</p></td>
    <td><img src="docs/images/scope.png" alt="资源管理器中的 FreeRTOS、Library 和 Start 库标记" width="460" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/settings.png" alt="独立设置窗口：编辑器字体、字号、Tab 与说明显示选项" width="720" /></td>
    <td valign="top"><h3>独立设置窗口</h3><p>Ctrl+, 打开设置：浅色 / 深色 / 跟随系统、界面缩放档位、编辑器字体与行为、画布卡片与泳道参数、提示词附加要求等。</p><p>设置自动保存；文件分类中还可保存默认编码偏好。</p></td>
  </tr>
</table>

### v0.2.0：基于 Git 的协作循环

<table>
  <tr>
    <td width="50%" valign="top"><h3>🌳 循环首页</h3><p>工程窗口默认打开「循环」：左栏收件箱按 issue 分组列出小 PR，被打回的标红置顶；中间是 Git 树，main 是主干，每个 issue 的 feat 分支分叉出去、合并时回到主干形成一个环，小 PR 是环上的节点，通过 UAT 的合并点带勾；右栏是选中项的摘要和“下一步该做什么”。</p></td>
    <td width="50%" valign="top"><h3>🔍 小 PR 审阅</h3><p>五段说明默认只展开「改了什么」，其余折叠，统一标为 AI 说法；右侧按函数分组的新旧对比，可跳到线程画布看函数在哪条线程。点行号旁的 + 写锚定评论，「评论打回」「追问」「合并到 feat」三个动作；有依赖的小 PR 叠成一摞，整摞合并。合并时校验你审过的就是当前版本。</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>✅ 最终 PR 与 UAT</h3><p>小 PR 全部合完后生成 feat → main 的最终 PR：功能汇总、小 PR 清单、UAT 区。照 AI 写的教程逐步实测（做什么 / 应该看到 / 算失败），勾对错、写现象、贴照片或日志截图。报告绑定 feat 的提交号，代码或教程一变就失效；没有有效的通过报告，「合并到 main」点不了。你增补的步骤会被记住，下次写教程时带上。</p></td>
    <td valign="top"><h3>📝 提示词生成器</h3><p>勾选这次要做的 issue、未处理评论，UAT 不过的报告（含图片路径）自动带入；固定段把规矩说给 AI 听：独立 worktree 开真分支、一个意图一个 PR、一轮最多 3 个、五段说明、先回应评论、全部合完先同步主干再写教程。可视化 / 原文两种预览，一键复制。</p></td>
  </tr>
</table>

确定性检查（<code>vibec check</code>，FreeRTOS / 嵌入式与通用并发规则包）、事实与 AI 说法分区、说明过期传播和间接调用标注都保留，并作为审阅时的证据。循环数据（issue、评论、UAT 报告与图片）存在仓库的 <code>.git/vibec/</code>，所有 worktree 共享、切分支不受影响。

当前支持 C/C++，包含 pthread、RTOS 任务、中断入口和全局变量读写。调用关系采用启发式解析：能推断对象类型时连接成员调用，虚函数候选以虚线表示；复杂动态调用仍需结合源码判断。

## 工作流

```mermaid
flowchart LR
    A[提 issue\n自动开 feat 分支] --> B[提示词生成器\n勾选 issue 与评论]
    B --> C[harness 里的 AI\nworktree 开 pr 分支 · 提交 · pr submit]
    C --> D{{逐个审阅小 PR}}
    D -->|看懂| E[合并进 feat]
    D -->|不懂 / 有想法| B
    E --> F[最终 PR\n照教程 UAT · 贴图]
    F -->|通过| G[合并进 main · issue 关闭]
    F -->|不过| B
```

初始化及以后每次打开工程时，vibec 自动写入或更新工程级 `.vibec/SKILL.md`。AI 在 harness 中按规则读源码、补说明、处理回答；`scope` 的库代码调整需要先获得用户确认。命令行初始化也可用 `vibec init`。

## 三层数据

| 层 | 保存什么 | 来源与位置 | 如何跟随代码 |
| --- | --- | --- | --- |
| 结构层 | 函数、调用、线程启动、成员变量、行号 | tree-sitter 自动解析源码 | 打开工程或文件变化时重算 |
| 语义层 | 函数的 summary / steps / note / choices、逻辑块标签、AI 推断的数据流 | AI 用 `vibec annotate` 写入 `.vibec/annotations.json` | 以忽略空白和注释的函数体哈希判断过期，变化后标红 |
| 用户层 | 卡片位置、备注、便签、问题回答、审阅记录 | 用户操作，保存在 `.vibec/layout.json` | 用户维护，AI 通过 CLI 读取备注和待处理回答 |
| 循环层 | issue、小 PR 的五段说明与评论、UAT 教程 / 报告 / 图片 | 界面操作与 AI 的 `vibec pr submit` 等命令，保存在仓库 `.git/vibec/` | 代码在 Git 分支上；报告绑定 feat 提交号与教程版本，任何变化即失效 |

结构自动生成，语义按需更新，自己的阅读记录保留下来，不用人工维护两份代码。建议将 `.vibec/` 提交进 Git，让说明和阅读记录随代码一起演进；循环数据在 `.git/vibec/`，不随提交走。

## 🚀 快速开始

1. 从 [最新版本](https://github.com/ana52070/vibec/releases/latest) 下载 Windows 安装包并运行，仅安装到当前用户。
2. 下载本仓库源码或克隆仓库，在启动器选择“打开工程文件夹…”，打开 [examples/stm32-freertos-demo](examples/stm32-freertos-demo)。可以看到四个任务、串口中断、白话说明和可回答的问题。
3. 打开自己的工程时，勾选需要扫描的目录并确认库代码标记，完成初始化。启动器保留最近工程；每个工程在独立窗口打开。
4. 在启动器点击“vibec 命令行 → 加入 PATH”，重新打开终端或 harness，让 AI 能调用 `vibec`。
5. 在「循环」首页点「+ 新建 issue」，再点「生成提示词」，复制给 Claude Code、Codex 等 harness。AI 交回小 PR 后逐个审阅，全部合完做 UAT，通过后合并到主干。

## 命令行

所有命令默认针对当前目录，可用全局参数 `-C <工程目录>` 指定工程。下表覆盖当前 CLI 的全部子命令；参数详情用 `vibec <命令> --help` 查看。

| 命令 | 用途 |
| --- | --- |
| `vibec init [--include src]` | 初始化分析目录配置，并生成工程级 `.vibec/SKILL.md`；`--include` 可重复。 |
| `vibec map [--json]` | 查看工程模块、线程和说明覆盖率，JSON 输出完整视图。 |
| `vibec stale [-l 20] [--json]` | 按重要程度列出缺失或过期说明的函数。 |
| `vibec show <ID或函数名> [--no-code]` | 查看源码、调用关系、现有说明、用户备注和回答。 |
| `vibec blocks <ID> [--json]` | 查看函数体的判断、循环和调用块，用于补逻辑标签。 |
| `vibec annotate [-f annotations.json]` | 从 JSON 文件或标准输入写入白话说明与数据流，CLI 计算哈希。 |
| `vibec prune` | 清理已删除函数的说明。 |
| `vibec answers [--json]` | 读取用户已回答、等待 AI 处理的问题。 |
| `vibec scope [--json]` | 查看分析范围及库代码判定依据，用 `--set-library` / `--unset-library` 调整。 |
| `vibec symbols [--prefix USART] [--json]` | 列出工程和库头文件的符号索引，可按前缀过滤。 |
| `vibec grep <查询> [--regex] [--case] [--word]` | 全工程文本搜索，输出 JSON；可用 `--include`、`--all` 和 `--max-results` 控制范围。 |
| `vibec read-file <相对路径> [--encoding gbk] [--json]` | 自动或按指定编码读取源码。 |
| `vibec write-file <相对路径> [--encoding utf-8]` | 从 UTF-8 标准输入读取内容并按指定编码保存，可用 `--expected-mtime` 检查并发修改。 |
| `vibec file-changes <相对路径>` | 输出文件工作区行级改动标记（JSON）。 |
| `vibec changes [worktree或branch或提交SHA] [--json]` | 查看所选范围涉及的函数；默认未提交改动。 |
| `vibec git-info [--ref 分支] [--author 作者]` | 输出分支、主线、提交列表等 Git 信息（JSON）。 |
| `vibec git-status [--json]` | 查看暂存和未暂存文件。 |
| `vibec stage <相对路径>...` | 暂存指定文件。 |
| `vibec unstage <相对路径>...` | 取消指定文件的暂存。 |
| `vibec commit -m "提交说明"` | 提交暂存区。 |
| `vibec check [--json]` | 确定性检查（规则包：FreeRTOS / 嵌入式、通用并发），按严重度输出。 |
| `vibec loop state [--json] [--no-graph]` | 循环总览：每个 issue 的状态、名下小 PR、未处理评论与下一步建议。 |
| `vibec issue new <标题> [--slug ..]` / `issue list` / `issue cancel <id>` | 新建 issue（自动开 feat 分支，不动工作区）、列出、取消（删分支）。 |
| `vibec pr submit --issue <id> --branch <pr分支> --title <标题> --file desc.json` | AI 在 worktree 里提交后登记小 PR（五段说明、对评论的 replies）；同一分支再提交即更新。 |
| `vibec pr list` / `pr show <id>` | 查看小 PR、五段说明、未处理评论与检查结果。合并、打回由用户在界面操作。 |
| `vibec uat tutorial <issueId>` / `vibec loop summary <issueId>` | AI 写 UAT 教程与最终 PR 功能汇总。UAT 报告提交与最终合并由用户操作。 |
| `vibec loop prompt [--issues 1,2] [--comments 3-1]` | 生成与界面一致的提示词。 |

## 从源码构建

依赖：**Rust stable、Node.js 20+、Windows WebView2 Runtime**；Windows 原生构建还需 Visual Studio C++ Build Tools（MSVC 与 Windows SDK）。前端与 Tauri 的具体版本由仓库锁文件固定。

在仓库根目录的 PowerShell 中执行：

```powershell
cd app
npm ci
npm run tauri dev
# 构建 Windows 安装包
npm run tauri build
```

Tauri 命令会先准备 CLI sidecar：开发时缺少二进制才编译，打包时重新编译 release 版。安装包输出到仓库根目录的 `target/release/bundle/nsis/`，包含 `vibec.exe`。

浏览器预览用于调试 UI，先在仓库根目录编译 CLI，再启动 Vite：

```powershell
cargo build -p vibec
cd app
$env:VIBEC_ROOT = (Resolve-Path ../examples/stm32-freertos-demo).Path
npm run dev
```

默认打开 `http://localhost:1420/`；`/#fn=uart_task` 直接进入函数逻辑，`/?launcher=1` 预览启动器示例数据。浏览器预览会读写 `VIBEC_ROOT` 指向的工程，拍图或调试可使用工程副本。

## 技术架构

```text
crates/
  vibec-core/   Rust 核心：C/C++ 解析、线程/调用图、符号索引、说明、编码与 Git
  vibec-cli/    CLI：为 harness 与浏览器预览提供工程读写接口
app/            Tauri 2 + React 19 桌面客户端
  src/          画布、逻辑大纲、CodeMirror 编辑器、资源管理器与设置
  src-tauri/    原生窗口、文件操作、CLI sidecar 与打包
skills/
  vibec/        随应用分发并写入工程的 AI 工作规则
examples/
  stm32-freertos-demo/  自带白话说明的 STM32 / FreeRTOS 风格示例
```

## 路线图

- 长期目标：支持主流编程语言（解析、检查规则包均按语言 / 领域可插拔）。
- 计划中：macOS / Linux 桌面支持。
- 计划中：完善复杂 C++ 调用关系和工程导航。

## 许可证

[MIT](LICENSE) · Copyright (c) 2026 ana52070
