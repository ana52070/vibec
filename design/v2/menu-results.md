# 资源管理器菜单与画布交互交付记录

状态：已完成。

## 完成内容与变更位置

- `Explorer.tsx`：文件、文件夹、空白菜单全部使用 `ContextMenu`；行内新建和改名支持 Enter、Esc、失焦确认及中文校验；F2、Delete、应用内回收站确认框；文件按首个函数定位。
- `ExplorerTree.ts`：目录路径末尾 `/` 表示目录，支持显示空目录。
- `App.tsx`：集中新增刷新和路径前缀匹配，改名同步标签，删除关闭标签；未保存标签会阻止对应路径改名和删除，提示先保存或关闭。
- `LaneCanvas.tsx`：左右键分工、部分相交框选、多选卡片和便签整体移动并保存；空白点击和 Esc 清选；右键移动达到 4px 视为拖动，显示 grabbing；卡片及空白点击菜单复用公共组件。
- `files.rs`、`api.ts`、`vite.config.ts`、`lib.rs`、`Cargo.toml`：两套文件操作、目录枚举和路径校验；桌面通过 trash crate、Windows 预览通过系统回收站删除。布局三类写入共用互斥锁，避免混合拖动覆盖便签或卡片位置。预览写接口校验 Origin 和 JSON 类型。
- `shell.css`：仅末尾追加 `exm-` 样式。

## 对外接口

Explorer 新增必需 props，回调返回 `void`：

| 名称 | 参数与行为 |
| --- | --- |
| `onLocate` | `(id: string)`，连接 App 现有 locate |
| `onRenamed` | `(from: string, to: string)`，操作成功后通知 |
| `onDeleted` | `(rel: string)`，操作成功后通知 |
| `onRefresh` | `()`，新建或手动刷新后重新加载工程 |
| `onBeforeRename` / `onBeforeDelete` | `(rel: string)`，操作前检查未保存标签，抛出中文错误即可阻止操作 |

新增 API 均返回 `Promise<void>`，目录枚举返回 `Promise<string[]>`：

| 前端 API | Tauri 命令及参数 | 预览路径 |
| --- | --- | --- |
| `createFile(rel)` | `create_file(rel)` | POST `/__vibec/fs-create-file` |
| `createDir(rel)` | `create_dir(rel)` | POST `/__vibec/fs-create-dir` |
| `renamePath(from, to)` | `rename_path(from, to)` | POST `/__vibec/fs-rename` |
| `deletePath(rel)` | `delete_path(rel)` | POST `/__vibec/fs-delete` |
| `revealPath(rel)` | `reveal_path(rel)` | POST `/__vibec/fs-reveal` |
| `listDirs()` | `list_dirs()` | GET `/__vibec/dirs` |

预览 POST 的 JSON 参数同表中命令参数；`rel: ""` 仅 reveal 用来显示工程根目录。目录枚举返回末尾带 `/` 的工程相对路径，保留 `listFiles()` 只返回文件的约定。

## 验证证据

- `cd app; npx tsc -b`：通过。
- `cargo check -p vibec-app`：通过。首次因缺少 sidecar 失败，运行项目既有 `node scripts/prepare-cli.mjs` 后通过。
- `cargo build -p vibec`：通过。
- `cd app; npx vite build`：通过，有包体超过 500KB 和依赖模块指令警告。
- `cargo test --workspace`：10 项测试通过，包括新增路径校验用例。
- `node --experimental-strip-types scripts/test-menu-fs.mjs`：通过空目录、新建、重名、非法名、内部目录、真实路径、链接、改名、回收站删除、跨站写请求拦截测试；新增路由及跨站测试均先观察到失败，再实现通过。
- 既有 `test-explorer.mjs`、`test-files-preview.mjs`、`test-search-components.cjs`：全部通过。
- `python app/scripts/test-menu-browser.py`：在临时目录复制的 LD_MLScan_lingang 工程、1433 端口通过。覆盖行内操作、未保存内容保护、标签联动、深层过滤结果新建、卡片与空白菜单、便签编辑删除、15 张卡片和 1 张便签混选整体移动，逐项比对保存坐标，部分相交选择、空白点击和 Esc、空白及卡片上右键平移、grabbing、拖后无菜单。Chrome 真实鼠标事件完成拖动验证，无页面运行错误。

## 实际边界

- 桌面端 reveal 的 Explorer 窗口效果未在 Tauri 窗口中交互验收；预览 reveal 按任务要求校验后返回成功。
- 新增依赖后生成的 Cargo.lock，以及 TypeScript 构建缓存，均恢复原状，遵守既有文件修改白名单；后续 Cargo 会正常解析 trash 依赖。
- 临时工程与预览进程在提交前清理；原沙盒未用于增删改名测试。
