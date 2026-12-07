# vibec 设计规范 v1（v0.3 UI 重做）

> 方向：**Claude 桌面版的暖米色与留白** 为底色，借 **GitHub** 的 PR / 审阅 / 状态语义，借 **Linear** 的信息密度与键盘优先，借 **Codex** 的「任务 → 改动 → 审阅」工作流。
> 原则：一个工作台、一处提示词、一种状态语言。克制的颜色，只有一个强调色；层级靠留白、字重与极淡的面，而不是框线。

## 1. 设计参照与取舍

| 来源 | 学什么 | 不学什么 |
|---|---|---|
| Claude 桌面版 | 暖象牙底、侧栏比主区略深一档；衬线大标题 + 无衬线正文；大圆角输入框（composer）悬浮在底部、柔和阴影；侧栏「最近」列表；极少的边框 | 聊天气泡式布局 |
| GitHub (Primer) | 状态徽标语义（Open/Merged/Closed/Draft）；PR 页头（标题 + 状态 + 分支 → 分支）；Conversation/Files 两分；diff 文件头吸顶、行号槽、hover 出现「+」评论；时间线；Counter 计数胶囊 | 蓝色强调、密集的灰色边框盒子 |
| Linear | 收件箱：一行一事、左侧状态图标、右侧元信息弱化；⌘K 命令面板；分组标题小号大写；键盘可达 | 纯黑暗色默认 |
| Codex | 任务列表 → 打开即看改动摘要 + diff；「AI 说法」与「事实（检查/差异）」视觉分离；底部常驻输入 | 过度极简导致信息缺失 |

## 2. 颜色令牌（唯一来源：`app/src/theme.css`）

所有组件只用令牌，禁止新写裸色值（图表/代码高亮除外）。

### 浅色（默认）
| 令牌 | 值 | 用途 |
|---|---|---|
| `--bg` | `#FAF9F5` | 主内容区底色（暖象牙） |
| `--side` | `#F3F1EA` | 侧栏、标题栏、状态栏 |
| `--surface` | `#FFFFFF` | 卡片、输入框、弹层、diff |
| `--surface-2` | `#F5F3EC` | 次级面：代码块底、选中行、分组底 |
| `--hover` | `rgba(31,30,29,.05)` | 悬停 |
| `--active` | `rgba(31,30,29,.08)` | 按下 / 当前项 |
| `--rule` | `rgba(31,30,29,.10)` | 分隔线、卡片描边 |
| `--rule-strong` | `rgba(31,30,29,.18)` | 输入框描边、强调分隔 |
| `--ink` | `#1F1E1D` | 正文 |
| `--ink-2` | `#3D3C38` | 次级正文 |
| `--mute` | `#7A7870` | 说明、元信息 |
| `--faint` | `#A9A69C` | 占位符、禁用 |
| `--accent` | `#C96442` | 唯一强调色（Claude 陶土橙）：主按钮、焦点环、当前导航指示、进行中 |
| `--accent-soft` | `rgba(201,100,66,.10)` | 强调色浅底 |
| `--green` | `#2F7D4F` / `--green-soft` `rgba(47,125,79,.10)` | 通过、已合并到 feat、检查 0 问题 |
| `--purple` | `#7C5CC4` / `--purple-soft` | 已合入主干（GitHub merged 语义） |
| `--red` | `#B83A2E` / `--red-soft` | 打回、失败、危险操作 |
| `--amber` | `#B7791F` / `--amber-soft` | 待处理、待验收、需注意 |
| `--ai` | `#6E5E91` / `--ai-soft` `rgba(110,94,145,.08)` | 「AI 说法」标识与左边线 |

### 深色（`[data-theme=dark]`）
`--bg #262624`、`--side #1F1E1D`、`--surface #30302E`、`--surface-2 #2A2A28`、`--hover rgba(250,249,245,.06)`、`--active rgba(250,249,245,.10)`、`--rule rgba(250,249,245,.10)`、`--rule-strong rgba(250,249,245,.18)`、`--ink #F5F4EF`、`--ink-2 #D9D7CF`、`--mute #9C9A92`、`--faint #6F6D66`、`--accent #D97757`；状态色各提亮一档，soft 透明度 .16。

## 3. 字体与字号

- `--serif`：`"Source Serif 4","Noto Serif SC","Source Han Serif SC","Songti SC",Georgia,serif` —— **只用于**页面大标题（h1）、空状态标题、启动器品牌字。
- `--sans`：`"Inter","Segoe UI Variable","Segoe UI","Microsoft YaHei UI","PingFang SC",sans-serif` —— 一切界面文字。
- `--mono`：`"JetBrains Mono","Cascadia Mono",Consolas,"Microsoft YaHei UI",monospace` —— 代码、SHA、分支名、路径。

| 级别 | 规格 | 用途 |
|---|---|---|
| display | serif 24/32 600 | 页面主标题（PR 标题、issue 标题、启动器） |
| title | sans 15/22 600 | 区块标题 |
| body | sans 13/20 400 | 正文、列表 |
| small | sans 12/18 400 | 次级信息 |
| caption | sans 11/16 500，字距 .02em | 分组小标题（侧栏「ISSUES」）、徽标 |
| code | mono 12/18 | 代码、diff |

Markdown 阅读区（AI 说明、汇总）：sans 14/24，段距 12，最大行宽 72ch。

## 4. 间距、圆角、阴影、动效

- 间距 4 的倍数：4 / 8 / 12 / 16 / 24 / 32 / 48。区块间距 ≥ 24，卡片内边距 16。
- 圆角：`--r-sm 6px`（按钮、输入、徽标）、`--r-md 10px`（卡片、菜单）、`--r-lg 16px`（composer、对话框）、胶囊 999px。
- 阴影：`--shadow-1 0 1px 2px rgba(31,30,29,.06)`（卡片悬停）；`--shadow-2 0 4px 16px rgba(31,30,29,.08), 0 1px 3px rgba(31,30,29,.06)`（菜单、composer）；`--shadow-3 0 16px 48px rgba(31,30,29,.16)`（对话框）。静止卡片默认**无阴影**，只有极淡描边。
- 动效：`--ease cubic-bezier(.2,.8,.2,1)`，时长 120ms（悬停）/ 200ms（展开、面板）；尊重 `prefers-reduced-motion`。

## 5. 组件规范

- **按钮**：高 28（紧凑）/ 32（默认）。`primary`：accent 底白字；`secondary`：surface 底 + rule-strong 描边；`ghost`：透明，悬停 hover；`danger`：red 字，悬停 red-soft 底。每个视图同一时刻**只有一个 primary**。
- **状态徽标（StatusBadge）**：胶囊，soft 底 + 同色字 + 6px 圆点，caption 字号。统一语义：
  - 等 AI 交活 `muted`、进行中 / 待审 `accent`、已打回 / 失败 `red`、待验收 / 待同步 `amber`、已合并到 feat / 通过 `green`、已合入主干 `purple`、已取消 `muted` 删除线。
  - 全应用只能通过一个组件渲染状态，禁止各页面自己拼。
- **Counter**：数字胶囊，surface-2 底，caption。
- **卡片**：surface 底、rule 描边、`--r-md`，无阴影；可点击卡片悬停 shadow-1。
- **列表行**（Linear 式）：高 36，左侧状态点/图标，主文字 body，右侧元信息 mute small；悬停 hover 底；选中 active 底 + 左侧 2px accent 指示条。
- **AI 说法**：ai-soft 底或 2px ai 左边线 + 「AI 说法」caption 标签；与「事实」区（检查结果、diff、提交号）在视觉上必须可区分。
- **输入框**：surface 底、rule-strong 描边、`--r-sm`；焦点 2px accent 外环（`box-shadow: 0 0 0 3px var(--accent-soft)` + 描边 accent）。
- **对话框**：surface、`--r-lg`、shadow-3，标题 title 级，底部操作右对齐。
- **空状态**：serif 标题 + 一句说明 + 一个主操作。
- **图标**：统一 1.5px 线性 SVG（现有 `menuIcons.tsx` 风格），16px；禁止 emoji 当图标。

## 6. 信息架构：一个工作台

```
┌ 标题栏（side 色）：项目名 ▾ · 面包屑 · ⌘K 搜索 ·········· 设置 · 窗口按钮 ┐
├ 侧栏 240（side 色）    ┬ 主视图（bg）                        ┬ 检查器 320（可收起）┤
│ [循环]  收件箱  ●3      │  循环 / 画布 / 文件编辑器 / PR / 最终PR │ 上下文详情           │
│ [画布]                  │                                       │                     │
│ [文件]  [搜索]          │                                       │                     │
│ ISSUES                  │                                       │                     │
│  ● #2 串口版本 待审      │                                       │                     │
│  ● #1 报警回差 待验收    │                                       │                     │
│ ……                      │       ╭ 提示词托盘（composer）────╮     │                     │
│ ⚙ 设置                  │       ╰ 已加入 3 项 · 生成并复制 ─╯     │                     │
├ 状态栏（side 色）：分支 · 检查 N · 循环摘要 · 终端 ────────────────────────────────┤
```

- 侧栏导航取代顶部「循环 / 画布」标签；文件仍在主视图以编辑器标签页打开。
- 侧栏「ISSUES」列出未关闭 issue（状态点 + 标题 + 徽标），点击打开 issue；这是全应用的进度入口。
- **提示词托盘（composer）**：全局常驻在主视图底部的圆角卡片。可收起成一行「提示词 · 已加入 N 项」。任何地方都能「加入提示词」：画布函数卡片、编辑器选区、issue、PR 评论。托盘里以胶囊列出已加入的内容，可删除；有附加要求输入框；主按钮「生成并复制」。取代旧的 PromptDrawer 抽屉。
- **画布感知进度**：函数卡片上显示被哪个 open issue / PR 改动（小徽标 `#2` / `PR 2-1`，颜色同状态语义），点击跳到 PR。
- **PR 审阅页内嵌小画布**：只显示被改函数 + 直接调用者/被调用者 + 涉及的共享变量，可展开到完整画布并保持定位。

## 7. 可访问性

- 文本对比 ≥ 4.5:1（mute 在 bg 上已校验）；焦点环永远可见；所有图标按钮有 `aria-label` 与 `title`；键盘可完成：⌘/Ctrl+K 命令面板、Ctrl+P 快速打开、Ctrl+Enter 在托盘里生成并复制。
