## 项目背景（共用）

vibec 是一个给 vibecoding 用的桌面客户端：用户在 harness（Claude Code / Codex 等）里让 AI 写 C/C++ 代码，再用 vibec 打开同一个工程读懂它。技术栈：Tauri 2 + React 19 + TypeScript + Vite，Rust 后端。

- `crates/vibec-core/`：tree-sitter 解析 C/C++（函数、调用、线程）、`.vibec/` 读写（store.rs）、git 只读审阅（git.rs）。
- `crates/vibec-cli/`：`vibec` 命令行（浏览器预览模式也靠它取数据）。
- `app/src-tauri/src/lib.rs`：Tauri 命令。每个工程一个窗口，工程根目录按窗口 label 存在 `AppState`，命令里用 `root_of(&st, &window)?` 取根目录。**会建窗口或耗时的命令必须是 `async fn`**（Windows 上同步命令建窗口会死锁）。
- `app/src/api.ts`：前端 API。`api` 对象有两套实现：Tauri（`invoke`）和浏览器预览（`fetch('/__vibec/...')`，由 `app/vite.config.ts` 的中间件实现，环境变量 `VIBEC_ROOT` 指定工程）。**新加的后端能力两套都要实现**。
- `app/src/App.tsx`：主界面外壳。自绘标题栏 + 三栏 grid（`.body`：左栏 `.pane-left`、中间 `.center`、右栏 `.pane-right`、最右图标栏 `.rail`）+ 底部状态栏。`ix`（graph.ts 的 `Index`：`byId`、`byName`、`out`、`inc`）是函数索引；`project.functions[i]` 有 `id/name/qual/file/line/endLine/status('fresh'|'stale'|'missing')/annotation{summary,steps,note}`。
- 样式：仿 codeg 的中性灰白风格。变量在 `app/src/shell.css` 顶部（`--ink --mute --rule --side --hover --paper --bg --mono --ease --accent --green --red`），新样式**追加**到 shell.css 末尾自己的小节里，类名加功能前缀避免冲突。界面文字、代码注释都用中文。

## 通用规则

- 只在你的工作目录（git worktree）里改，只改“允许修改”列出的文件；新文件随意建。不要动 `app/node_modules`（是指向主仓库的目录联接，**不要 npm install**，需要的依赖已装好）。
- 完成后在当前分支 `git commit`（中文提交信息），不要 push、不要合并、不要切分支。
- 必跑验证：`cd app && npx tsc -b`、`cargo check -p vibec-app`、`cargo build -p vibec`、`cd app && npx vite build`。能用浏览器预览自测的话：`cargo build -p vibec` 后在 app 目录 `VIBEC_ROOT=D:/vscode_project/vibec-sandbox/LD_MLScan_lingang npx vite --port <你的端口> --strictPort --bypass-lock`，用完关掉。
- 问题返回协议：普通技术问题自己按合理默认值处理。需要主代理决定时，停止受影响的工作，保留成果，以“需要主代理决策”作为最终报告返回（写清问题、证据、尝试、当前改动、可选方案和建议）。不要向用户提问。同一个构建 / 测试问题最多换思路尝试两轮，仍失败就带错误原文交接。

## 交付格式

- **状态**：已完成 / 需要主代理决策 / 失败
- **完成内容**：具体行为
- **变更位置**：文件和关键函数
- **对外接口**：组件 props、新 API、新 Tauri 命令名和参数（主代理要据此合并）
- **验证证据**：实际跑过的命令和结果；没验证的写明
- **问题与风险**
- **提交**：commit hash
