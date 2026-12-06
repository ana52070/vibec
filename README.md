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
<p align="center"><strong>读懂、审阅、敢负责：AI 写的代码，用线程画布看懂，用变更单驱动下一轮。</strong></p>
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

你在 Claude Code、Codex 等 harness 里让 AI 写代码，再用 vibec 打开同一个工程：从线程关系读到函数逻辑，再回到源码核对和编辑；在画布上直接提出下一轮修改、新增或疑问，汇总成**变更单**复制给 harness；AI 改完后按函数**审阅**，确定性**检查**和**负责清单**告诉你哪些已经可以放心、哪些还需要你验证。

<table>
  <tr>
    <td width="50%">🧵 <strong>先读线程，再读代码</strong><br />用线程泳道、调用卡片和数据流理解工程，从全局逐层进入函数。</td>
    <td width="50%">💬 <strong>说明有时效，问题有回路</strong><br />代码变化后说明标红；直接回答 AI 的提醒，下轮提示词自动带上答案。</td>
  </tr>
  <tr>
    <td>⌨️ <strong>读写在同一个工作区</strong><br />标签页编辑器、全工程补全、跳转定义、GBK 编码、快速搜索与内置终端。</td>
    <td>🔍 <strong>聚焦自己的改动</strong><br />库代码保留索引，业务代码进入画布；只看“上次审阅以来” AI 改了什么。</td>
  </tr>
  <tr>
    <td>🔁 <strong>在画布上提需求</strong><br />改函数、加草稿卡片、拖线、改规格、提问，汇总成变更单，一个出口复制给 harness。</td>
    <td>🛡️ <strong>分清事实与 AI 说法</strong><br />解析出的事实和 AI 的解读分开显示；确定性检查、意图核对和负责清单让“敢负责”可检查。</td>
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

### 循环与可信度

<table>
  <tr>
    <td width="50%" valign="top"><h3>🔁 变更单：画布即需求</h3><p>右键卡片「改这个函数」「在下面新增调用的函数」「提问」；右键空白新增函数 / 线程草稿（紫色虚线卡片）；从一张卡片拖线到另一张表示新的调用或通知；在详情里「改说明」把白话说明当规格改。</p><p>变更单面板是唯一的提示词出口：⚠ 回答、各类变更、补写说明、笔记都在这里逐项勾选，支持可视化 / 原文预览。AI 每完成一条执行 <code>vibec requests --done</code>，vibec 再按类型做<b>确定性意图核对</b>：新函数是否真的被调用、拖的线是否真的出现。</p></td>
    <td width="50%" valign="top"><h3>👀 审阅：只看本轮改了什么</h3><p>以你上次点「审阅完成」时的快照为基准，不依赖 feat 分支、不动暂存区。每个改动的函数列出白话说明、AI 写的<b>审阅要点</b>（改了什么、要确认什么、怎么测）和新旧对比，逐个勾“已审”。</p><p>提交面板显示全部本地分支的 Git 树；鼠标侧键 / Alt+← → 在画布、逻辑和源码之间后退前进。</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>🛡️ 事实 vs AI 说法</h3><p>调用、开线程、读写全局变量是解析出的<b>事实</b>；白话说明、步骤、提醒、审阅要点、AI 登记的数据流是<b>AI 的说法</b>，统一带紫灰色 AI 标记，数据流画成点线。详情分为「代码事实」与「AI 的解读」两区。</p><p>被调用函数或共享变量变了，调用方说明标成<b>可能过期</b>；函数指针、回调、函数表这类无法静态确定目标的调用标成<b>间接调用</b>，提醒你图上没画出来。</p></td>
    <td valign="top"><h3>✅ 确定性检查与负责清单</h3><p><code>vibec check</code> 用可插拔规则包做静态检查（当前：FreeRTOS / 嵌入式、通用并发）：中断里调用非 FromISR 接口或阻塞函数、中断与任务共写变量却没保护等，一键「让 AI 修复」进变更单。</p><p>每个函数可标「读懂 / 审过 / 实机验证（附验证记录）」，与函数体哈希绑定，代码一变自动失效；「负责」面板显示负责度和线程 / 中断入口的验证覆盖。</p></td>
  </tr>
</table>

当前支持 C/C++，包含 pthread、RTOS 任务、中断入口和全局变量读写。调用关系采用启发式解析：能推断对象类型时连接成员调用，虚函数候选以虚线表示；复杂动态调用仍需结合源码判断。

## 工作流

```mermaid
flowchart LR
    A[在 harness 中让 AI 写代码] --> B[vibec 打开同一工程]
    B --> C[读画布、逻辑和源码\n审阅本轮改动 · 看检查结果]
    C --> D[在画布上提需求\n回答提醒 · 提问]
    D --> E[变更单预览并复制提示词]
    E --> F[AI 读 .vibec/SKILL.md\n实现 · requests --done · check]
    F --> G[文件变化，画布自动刷新\n意图核对 · 说明过期]
    G --> C
```

初始化及以后每次打开工程时，vibec 自动写入或更新工程级 `.vibec/SKILL.md`。AI 在 harness 中按规则读源码、补说明、处理回答；`scope` 的库代码调整需要先获得用户确认。命令行初始化也可用 `vibec init`。

## 三层数据

| 层 | 保存什么 | 来源与位置 | 如何跟随代码 |
| --- | --- | --- | --- |
| 结构层 | 函数、调用、线程启动、成员变量、行号 | tree-sitter 自动解析源码 | 打开工程或文件变化时重算 |
| 语义层 | 函数的 summary / steps / note / choices、逻辑块标签、AI 推断的数据流 | AI 用 `vibec annotate` 写入 `.vibec/annotations.json` | 以忽略空白和注释的函数体哈希判断过期，变化后标红 |
| 用户层 | 卡片位置、备注、便签、问题回答、审阅记录 | 用户操作，保存在 `.vibec/layout.json` | 用户维护，AI 通过 CLI 读取备注和待处理回答 |
| 循环层 | 变更单（修改 / 新增 / 关系 / 规格 / 提问）、笔记 | 画布操作，保存在 `.vibec/requests.json`、`.vibec/notes.md` | AI 用 `vibec requests` 读取并标记完成，vibec 按类型核对 |
| 负责层 | 每个函数的读懂 / 审过 / 实机验证与验证记录 | 用户确认，保存在 `.vibec/ownership.json` | 与函数体哈希绑定，代码变化后自动失效；AI 只读 |

结构自动生成，语义按需更新，自己的阅读记录保留下来，不用人工维护两份代码。建议将 `.vibec/` 提交进 Git，让说明和阅读记录随代码一起演进。

## 🚀 快速开始

1. 从 [最新版本](https://github.com/ana52070/vibec/releases/latest) 下载 Windows 安装包并运行，仅安装到当前用户。
2. 下载本仓库源码或克隆仓库，在启动器选择“打开工程文件夹…”，打开 [examples/stm32-freertos-demo](examples/stm32-freertos-demo)。可以看到四个任务、串口中断、白话说明和可回答的问题。
3. 打开自己的工程时，勾选需要扫描的目录并确认库代码标记，完成初始化。启动器保留最近工程；每个工程在独立窗口打开。
4. 在启动器点击“vibec 命令行 → 加入 PATH”，重新打开终端或 harness，让 AI 能调用 `vibec`。
5. 点状态栏「变更单」，预览并复制提示词，交给 Claude Code、Codex 等 harness。AI 改完后在「审阅」面板逐个确认，再在画布上提下一轮需求。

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
| `vibec review [--mark]` | 列出上次审阅以来改动的函数及 AI 审阅要点；`--mark` 设为新的审阅基准（由用户操作）。 |
| `vibec requests [--json] [--all]` | 查看变更单；`--done <id> --note "做了什么"` 标记完成。 |
| `vibec check [--json]` | 确定性检查（规则包：FreeRTOS / 嵌入式、通用并发），按严重度输出。 |
| `vibec owner [--json]` | 查看函数负责清单与负责度；`owner set` 仅供用户使用，AI 不得设置。 |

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
