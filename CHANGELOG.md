# 更新记录 · Changelog

## 1.2.0

AI 对话这一块重新排了版，还能让 Agent 不再每次都问你。

- **全部允许**：输入框下面多了一个开关，“每次问我”或“全部允许”，对所有 Agent 都有效，每个 Agent 各记各的，换了马上生效。全部允许时，跑命令、改文件都直接同意，并在那一步留下记录；它向你提的问题、交上来的计划照样等你。
- **更宽**：右栏放着对话时默认宽了四分之一以上，窗口越大越宽，换成别的栏目再收回去。能一直拖到中间只剩一小条；以前拖到一半就拖不动，是个错误，已经修好。整页对话时右栏自动让窄。几种宽度各记各的。
- **更好看**：模式、模型、思考深度收在一条里，不再挤成几行；输入框、同意卡片、选 Agent 的地方都重新排过，正文字号加大；“不允许”放到最右边，不容易点错。
- 中文界面里，各家 Agent 常见的模式名和思考档位写成中文。

The AI chat has a new layout, and agents no longer have to ask you every time.

- **Allow everything**: a switch under the message box, “Ask every time” or “Allow everything”. It works for every agent, is remembered per agent and takes effect at once. Commands and edits are then approved for you and noted on the step. Questions and plans still wait for you.
- **More room**: with a chat in it, the right column is over a quarter wider by default, grows with the window, and slides back for other panels. It can be dragged until only a strip is left in the middle. It used to stop halfway, which was a bug. In the full-page chat it steps back. Each width is remembered on its own.
- **Cleaner look**: mode, model and thinking share one line instead of wrapping. The message box, approval card and agent picker are redrawn, text is larger, and “Don't allow” sits apart on the right.

## 1.1.0

和 AI 对话的部分重做了一遍，多了一个 **AI 视角**（`Ctrl+4`）。

- **对话管理**：左边是全部对话，按时间、需求或 Agent 分组；能置顶、标状态、改名、搜名字和内容；没看过的有蓝点，等你回答的标红。中间用标签页同时开着几个，也可以随时放到右栏，边看画布边聊。
- **对话显示**：每一步在时间线上，成败一眼看得到；连着的读取和命令合成一行，子 Agent 单独一张；改了哪些文件汇总在最后，点开看逐行改动。报错会说人话，并给出下一步。
- **流程图**：回答里的 mermaid 直接画成图，可以放大、看源码。
- **分叉和重问**：从任意一轮分出新对话，或者改以前说过的话重新问，原来的都留着。需要 Agent 支持。
- **拿进以前的会话**：把在 Claude Code 等工具里聊过的接到 Vibec 里继续。
- **输入框**：排队的话能改、能拖顺序、能马上发；草稿自动保存；能附电脑上的文件；常说的话可以存起来；选中一段回答就能引用着问。
- 恢复会话失败时多试一种办法，少丢记忆；拒绝一步操作后立刻标出来，不再转圈。

Chatting with AI has been rebuilt, with a new **AI view** (`Ctrl+4`).

- **Managing chats**: every chat on the left, grouped by time, issue or agent. Pin, set a status, rename, and search names and messages. New answers get a blue dot, questions for you turn red. Keep several open in tabs, or move one beside the canvas.
- **Reading chats**: each step on a timeline with its result. Reads and commands in a row fold into one line, subagents get their own entry, and changed files are listed at the end with line diffs. Errors come in plain words with a next step.
- **Diagrams**: mermaid in answers is drawn as a diagram you can enlarge or view as source.
- **Fork and ask again**: branch a new chat from any turn, or edit an earlier message. The original stays. Needs support from the agent.
- **Import past sessions**: continue sessions from Claude Code and other tools.
- **Message box**: edit, reorder or send queued messages at once. Drafts are saved, any file can be attached, phrases can be stored, and selected text can be quoted.
- One more way to restore a session before starting fresh, and a rejected step is marked right away.

## 1.0.0

全新重写的第一个正式版。

- **画布**：把工程画成分线程、分函数的流程图，和源码互相跳转，可以直接在图上提要求。
- **和 AI 对话**：用 ACP 接入 Claude Code、Codex、Google Antigravity、DeepSeek Harness 等几十个 Agent，在客户端里装、登录、对话、同意权限，需求和打回意见直接发给它。
- **小 PR 审查**：改动逐处标在画布上，画布外的改动单独列出并说明影响，合入前可以照步骤验收。
- **Git**：提交树、分支、逐行差异、提交，看得见每次提交是哪个 AI 工具做的。
- **编辑器**：标签页、全局搜索、跳转、补全、冲突保护，支持 GBK 等编码。
- **终端和 SSH**：内嵌终端，可以直接进 Claude Code 等工具，读本机 SSH 配置一键连接。
- **插件**：面板、命令、设置项、配色，运行在沙盒里，权限逐条同意。
- 中文和英文界面，客户端内更新，自带示例工程。

The first stable release, rewritten from scratch.

- **Canvas**: your project as flowcharts by thread and function, linked to the source, editable to ask for changes.
- **Chat with AI**: connect Claude Code, Codex, Google Antigravity, DeepSeek Harness and dozens of other agents through ACP. Install, sign in, chat and approve in the client, and hand over issues and review comments directly.
- **Small PR review**: changes marked on the canvas, off-canvas changes listed with who they affect, and test steps before merging.
- **Git**: commit tree, branches, line diffs and commits, with the AI tool behind each commit.
- **Editor**: tabs, search across files, go to definition, completion, conflict protection, GBK and other encodings.
- **Terminal and SSH**: built-in terminal that can go straight into Claude Code and other tools, one-click SSH from your existing config.
- **Plugins**: panels, commands, settings and themes, sandboxed, every permission approved by you.
- English and Chinese interface, in-app updates, and a sample project.
