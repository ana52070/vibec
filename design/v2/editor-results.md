# 编辑器三项改进交付

- **状态**：已完成。
- **分支**：`feat/editor`，先执行 `git merge master`，由 `1ac3426` 快进到 `cba20c1`。

## 完成内容

1. Tab 优先接受补全；无跨行选区时在光标处插入设置数量的空格，检测到文件以制表符缩进为主时插入 `\t`；跨行选区使用 `indentMore`，Shift+Tab 使用 `indentLess`。
2. 顶部保留路径、在画布上定位、看逻辑、保存。底部右侧按活动标签 ID 显示行列、选区字符数、缩进、编码、换行符、语言。编码菜单包含 UTF-8、UTF-8 BOM、GBK 的重新打开和保存；LF/CRLF 切换立即标记未保存，切回原值可恢复干净状态。画布保留原提示。
3. 工程补全合并 tree-sitter 工程符号、文档标识符及 C/C++ 关键字；支持大小写无关匹配、前缀优先、模糊匹配、类型字母图标、灰色详情、来源文件行号、自动弹出、Ctrl+Space、Tab/Enter 接受及 Esc 关闭。当前正在输入的唯一标识符不会作为自身补全项。
4. 符号扫描涵盖指定八种 C/C++ 扩展名，包含库目录，独立于画布配置。跳过内部/构建目录、符号链接与大于 2MB 的文件，总符号上限 200,000。使用已有 `text::decode` 支持 GBK。
5. 缓存按文件路径、纳秒 mtime、文件长度校验，只重扫变化文件并清理删除项。Tauri 按工程根目录保存在 AppState；CLI 在 `.vibec/symbols-cache-v1.json` 中保留进程间缓存。
6. Vite 缓存移至本工作树 `target/vite-cache`，解决共享 node_modules 导致的 `504 Outdated Optimize Dep`。全程没有执行 npm install。

## 变更位置

| 文件 | 关键实现 |
| --- | --- |
| `app/src/Editor.tsx` | `insertTab`、`completionSource`、`reportStatus`、`EditorHandle` |
| `app/src/EditorWorkspace.tsx`、`app/src/useEditorGroups.ts` | 按标签 ID 保存和上报编辑器状态 |
| `app/src/EditorStatusBar.tsx` | 活动文件状态栏与换行符菜单 |
| `app/src/App.tsx` | 状态栏右侧接入组件及必要 import |
| `app/src/api.ts`、`app/vite.config.ts` | 双端补全 API、CLI 预览中间件 |
| `app/src/shell.css` 末尾 | `ac-`、`sb-` 样式 |
| `crates/vibec-core/src/symbols.rs`、`lib.rs` | 符号扫描、缓存、匹配、单元测试与模块声明 |
| `crates/vibec-cli/src/main.rs` | `symbols` 子命令 |
| `app/src-tauri/src/lib.rs` | 异步 `complete` 命令及 AppState 缓存 |

## 对外接口

- `EditorProps.onStatus?: (info: EditorStatus) => void`。
- `EditorStatus`：`line, column, selected, tabs, tabSize, encoding, eol, language`。
- `EditorHandle`：原有 `save(): Promise<boolean>`；新增 `reopen(enc): Promise<void>`、`saveAs(enc): Promise<boolean>`、`setEol("LF" | "CRLF"): void`、`openEncodingMenu(button: HTMLButtonElement): void`。
- `api.complete(prefix: string): Promise<SymbolInfo[]>`，每项 `{ name, kind, detail, file, line }`。
- Tauri：`complete(prefix: String, limit: Option<usize>)`，默认 100，最大 500；在阻塞线程扫描。
- 浏览器：`GET /__vibec/symbols?prefix=X`，经 CLI 返回最多 100 项。
- CLI：`vibec [-C 工程目录] symbols [--json] [--prefix X] [--limit N]`，默认上限 200,000；未传 prefix 时返回完整索引。
- core：`SymbolCache::scan(root)`、`scan_disk(root)`、`matching(items, prefix, limit)`。
- `useEditorGroups` 新增 `statuses`、`setStatuses`，供工作区和状态栏协作。

## 验证证据

以下命令最终均返回退出码 0：

```text
cd app; npx tsc -b
cargo check -p vibec-app
cargo build -p vibec
cd app; npx vite build
cargo test -p vibec-core
git diff --check
```

core 全量测试 20 项通过，其中 symbols 测试 4 项，覆盖宏、函数定义/声明、枚举、typedef、全局变量、函数指针变量、struct/union/class/namespace、GBK、目录排除、忽略画布 exclude、大文件跳过、缓存变更/删除、大小写/前缀/模糊/结果上限及宏值截断。

初始缺少提取实现时测试失败；补齐后通过。函数指针回归测试先复现漏索引，再修复并通过。

Tauri 首次检查提示缺少 sidecar，执行已有 `node scripts/prepare-cli.mjs` 后重跑通过。Vite 输出大 chunk 和 React compiler directive 警告；Rust 输出 Windows 链接器创建库信息警告，均未导致构建失败。

### 索引规模与性能

运行开发构建 CLI，计时包含进程启动、扫描、缓存读写及 JSON 输出：

| 工程 | 源文件规模 | 符号数 | 首次无缓存 | 已有缓存 |
| --- | ---: | ---: | ---: | ---: |
| `LD_MLScan_lingang` | 96 个 | 1,307 | 0.891 秒 | 0.035 秒 |
| 临时规模夹具 | 1,200 个头文件 | 6,000 | 6.937 秒 | 0.126 秒 |

千文件首次建索引耗时高于 2 秒，后续按 mtime 增量扫描为 0.126 秒；首次请求等待索引建立，后续不重复解析未变更文件。

### 1442 浏览器预览

- 行中 `#define LED2_GPIO_PORT |GPIOB` 按 Tab，结果为行中多 4 个空格，行首不变。
- 跨行 Tab/Shift+Tab 缩进与还原；制表符占多数的文档在光标处插入 `\t`，状态显示“制表符”。
- 行列与“已选 3”更新；顶部编码按钮移除；底部编码菜单含重新打开、保存及三种编码。
- 干净文件切换 LF → CRLF，未保存圆点出现且保存按钮启用；切回 LF 后恢复干净状态。
- 沙盒临时头文件提供 USART 宏和声明。输入 `Usart` 自动出现 `USART1`、`USART1_BASE`、`USART_init`；宏值、函数签名及 `vibec_editor_qa.h:1` 正确显示。
- Tab 和 Enter 接受补全后文档为 `USART1`，弹窗关闭；Ctrl+Space 能手动呼出，Esc 关闭。
- 浅色、深色主题均检查；深色补全前景 `rgb(227,227,231)`、背景 `rgb(36,37,41)`，类型图标正确。
- 关闭测试文档后画布原提示恢复；恢复预览设置，停止 1442 服务。

沙盒临时头文件和生成缓存已移除；源码及 `.vibec` 与备份逐字节一致。原 `src/lidar/lidar_processing.cpp` 未提交修改保留；原 `.vibec/` 未跟踪状态保留。截图等过程文件没有加入提交。

## 问题与风险

- 原生 Tauri 窗口未做交互验收；Tauri 命令通过编译检查，交互证据来自浏览器预览。
- 千文件首次建索引约 6.9 秒，缓存后约 0.13 秒；实际大工程首次等待时间取决于文件体积和磁盘。

## 提交

本报告随本次功能提交。准确提交号以 `git log -1 --format=%H` 及最终交付消息为准。
