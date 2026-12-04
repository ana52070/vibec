# 任务 A 验收记录

## 完成内容与变更位置

- `app/src/Explorer.tsx`：替代 Sidebar，提供资源树、文件名过滤、状态徽标、大纲、线程与本地折叠记忆；`ExplorerTree.ts` 负责纯函数。
- `app/src/Resizer.tsx`：导出 `useSidebarResize`、`Resizer`，实现指针捕获、180–560 / 300–900px 边界、双击默认值 264 / 460、键盘调整与持久化。
- `app/src/App.tsx`：必要导入与 hook 接线、左栏组件替换、body 样式及两处拖动条；文件点击临时选择包含指定行的函数或第一个函数，显示右栏详情。
- `app/src/shell.css`：修改网格列及浮层宽度，追加 ex-/rz- 样式。
- `app/src-tauri/src/files.rs`、`lib.rs`、`api.ts`、`vite.config.ts`：文件枚举与排除目录的双端接口。

## 对外接口

`ExplorerProps` 严格使用任务给定的六个属性：`project`、`version`、`currentFile`、`selectedFn`、`onOpenFile(rel, line?)`、`onOpenFn(id)`。`version` 变化重新请求文件列表。

- `api.listFiles(): Promise<string[]>` → Tauri `list_files`，前端无参数；预览 GET `/__vibec/files`。
- `api.excludedDirs(): Promise<string[]>` → Tauri `excluded_dirs`，无参数；预览 GET `/__vibec/excluded`。
- `list_files` 从窗口对应的根目录读取，通过阻塞线程池遍历全部文件类型，返回排序的正斜杠相对路径，最多 20000 项。跳过 `.git`、`node_modules`、`target`、`.vibec` 与符号链接。不可读子目录跳过，根目录读取错误返回失败。
- `excluded_dirs` 来自 `vibec_core::store::default_exclude()`；预览写死同一列表，并用测试与 core 原文比对。

## 验证证据

以下命令均在本 worktree 实际执行并通过：

| 目录 | 命令 | 结果 |
| --- | --- | --- |
| app | `npx tsc -b` | 退出码 0 |
| 仓库根目录 | `cargo check -p vibec-app` | 退出码 0 |
| 仓库根目录 | `cargo build -p vibec` | 退出码 0 |
| app | `npx vite build` | 72 个模块，退出码 0 |
| 仓库根目录 | `cargo test -p vibec-app --lib files::tests` | 2 通过 |
| app | `node scripts/test-explorer.mjs` | 排序、过滤、折叠、聚合、宽度边界与默认值通过 |
| app | `node scripts/test-files-preview.mjs` | 全类型、第三方/构建目录、内部目录排除、junction 跳过、排除列表一致性通过 |
| app | `python scripts/test-explorer-browser.py` | Chrome 无头端到端检查通过，无页面运行错误 |

浏览器工程为 `D:/vscode_project/vibec-sandbox/LD_MLScan_lingang`：接口与全部展开后的文件树均为 98 文件，其中 96 个 C/C++ 文件；验证了红/灰计数、文件过滤、祖先展开、高亮、大纲单击与双击、28 个线程、小节与文件夹记忆、双侧宽度持久化与复位、宽屏最小主区、窄窗口浮层、收起隐藏拖动条。截图保存在忽略目录 `target/explorer-wide.png` 与 `target/explorer-narrow.png`。

## 环境与状态说明

直接运行 cargo 前使用仓库现有 `node scripts/prepare-cli.mjs` 生成 Tauri externalBin；预览运行期间 Windows 曾锁住 CLI，关闭预览后重建通过。预览服务器已停止，生成的 tsbuildinfo 已还原。Vite 输出 chunk 体积与 React 编译运行时 `use no memo` 指令警告，构建成功。

桌面端以 Rust 测试和 cargo 检查验证，交互验证运行于 Chrome 预览。文件点击按任务要求保留临时函数映射，待主代理接入真正编辑器。宽屏空间不足时限制实际侧栏宽度以保留 180px 主区，保存的宽度偏好不变；窄窗口保持浮层模式。
