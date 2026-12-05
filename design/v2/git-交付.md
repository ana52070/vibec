# Git 暂存与提交交付

状态：已完成。

## 完成内容

- 未提交面板支持多行提交说明、Ctrl+Enter、手动提交、暂存全部后提交的应用内确认；成功后清空说明并在状态栏显示短 SHA。
- 文件按“暂存的更改”和“更改”分组，支持单文件及批量暂存、取消暂存；显示状态、文件名和目录，点击文件调用编辑器打开。
- “按函数审阅”折叠区保留函数选择和已审勾选。
- 主线不请求 branch 比较，灰色说明比较不可用；非仓库跳过改动请求；无 HEAD 可以暂存、取消暂存和首次提交。同时存在 main/master 时两者均按主线处理。
- 子目录工程的文件状态转换为工程内相对路径，跨边界重命名按工程内一侧显示新增或删除；提交后等待最新函数分析，旧响应不会覆盖最新结果。

## 变更位置与对外接口

| 位置 | 接口或职责 |
| --- | --- |
| `crates/vibec-core/src/git.rs` | `status(root) -> Result<GitStatus>`；`stage(root, paths: &[String])`；`unstage(root, paths: &[String])`；`commit(root, message: &str) -> Result<String>` |
| `GitStatus` / `FileStatus` | `{ staged, unstaged }`；文件为 `{ path, status, originalPath }`，原路径用于重命名操作 |
| `crates/vibec-cli/src/main.rs` | `git-status --json`、`stage <paths..>`、`unstage <paths..>`、`commit -m <message>`；沿用全局 `-C` |
| `app/src-tauri/src/lib.rs` | 异步命令 `git_status()`、`git_stage(paths)`、`git_unstage(paths)`、`git_commit(message)`，工程根目录按窗口读取 |
| `app/src/api.ts` | Tauri/浏览器两套 `gitStatus()`、`gitStage(paths)`、`gitUnstage(paths)`、`gitCommit(message)` |
| `app/vite.config.ts` | GET `/__vibec/git-status`；POST `/__vibec/git-stage`、`/__vibec/git-unstage` 接收 `{ paths }`；POST `/__vibec/git-commit` 接收 `{ message }`，返回 SHA 的 JSON 字符串 |
| `app/src/GitPanel.tsx` | `WorktreeProps` 新增 `status`、`onOpenFile(rel)`、`onCommitted(sha)`；`onRefresh` 返回 `Promise<void>`；原审阅 props 保留 |
| `app/src/App.tsx` | Git 状态、条件加载、刷新及 WorktreePanel props；复用已有 flash 状态 |
| `app/src/shell.css` | 末尾独立 `gc-` 样式小节 |
| `skills/vibec/SKILL.md` | 明确用户可手动提交，AI 继续按原规则管理分支与提交 |

## 验证证据

- `cargo test -p vibec-core`：21 项通过，涵盖初始仓库、中文路径、未跟踪、修改、删除、重命名、混合状态、字面路径、暂存/取消暂存、多行中文说明、空说明、身份缺失和路径校验，以及 main/master 同时存在、子目录工程与跨边界重命名的回归测试。
- `npx tsc -b`、`cargo check -p vibec-app`、`cargo build -p vibec`、`npx vite build`：通过。Tauri 检查先使用现有 `node scripts/prepare-cli.mjs` 准备 CLI 打包副本。
- `node --test app/src/answers.test.mjs app/src/answerSaver.test.mjs`：4 项通过。
- 1443 真实 Chrome / Playwright：单文件暂存、批量暂存和取消暂存、点击打开编辑器、函数已审、Ctrl+Enter 多行中文提交、成功清空与短 SHA、无暂存确认/取消/执行、身份缺失保留说明并重试：通过，浏览器异常为 0。
- `master`、无 HEAD、非 Git 仓库启动：均无红条、无 branch 请求；非仓库无 git-changes 请求。
- `python app/scripts/test-git-refresh-browser.py`：通过。只读拦截并延迟提交前分析响应，确认提交后重新分析，旧函数结果不会重新显示。该脚本的接口响应为模拟数据；上述操作流程脚本使用真实 Git。
- 独立代码审查发现子目录路径和刷新竞态两项重要问题；均已通过先失败、后通过的回归测试修复。
- 截图：`git-evidence/staged.png`、`git-evidence/confirm.png`。
- 预览服务已关闭，临时仓库已删除；所有新增和修改的文本文件通过 LF 检查，`git diff --check` 通过。
- 浏览器测试仅在沙盒临时副本中提交。复测脚本为 `app/scripts/test-git-browser.py <临时副本路径>` 与 `app/scripts/test-git-startup-browser.py <临时副本路径>`，要求临时副本位于系统临时目录，名称以 `vibec-git-preview-` 开头，预览服务器的 VIBEC_ROOT 指向该目录。

## 问题与风险

Vite 构建报告大于 500 kB 的产物提示及依赖中的 `use no memo` 指令提示；构建成功。Tauri 原生窗口交互未运行，已完成 Rust 命令编译检查和浏览器交互验收。

提交：见本文件所在提交。
