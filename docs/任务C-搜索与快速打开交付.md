# 任务 C：搜索与快速打开交付

状态：已完成。工作树 `D:\vscode_project\vibec-wt-search`，分支 `feat/search`。组件由主工程统一接入，`App.tsx` 保持原样。

## 完成内容与变更位置

| 位置 | 内容 |
| --- | --- |
| `crates/vibec-core/src/search.rs` | 全文搜索、正则编译校验、5 个单元测试 |
| `crates/vibec-core/src/lib.rs`、`Cargo.toml` | 声明模块、添加 regex 依赖 |
| `crates/vibec-cli/src/main.rs` | `grep` 子命令与 JSON 输出 |
| `app/src-tauri/src/lib.rs` | 异步 `search_text` 命令，按窗口取根目录，通过阻塞任务执行搜索 |
| `app/src/api.ts` | 两套 `searchText` 实现与导出类型 |
| `app/vite.config.ts` | GET `/__vibec/grep` 中间件 |
| `app/src/SearchPanel.tsx` | 搜索输入、选项、函数匹配、文件分组、命中高亮与跳转 |
| `app/src/QuickOpen.tsx` | 模糊排序、文件与函数混排、行号跳转、键盘操作、最近文件 |
| `app/src/shell.css` | 末尾追加 `sr-`、`qo-` 样式 |
| `app/scripts/test-search-components.cjs` | 16 项匹配断言与 3 项服务端渲染断言，复用已有工具链 |

## 对外接口

### 搜索 API

```ts
api.searchText(q: SearchQuery): Promise<SearchResult>

interface SearchQuery {
  query: string;
  caseSensitive?: boolean;   // 默认 false
  wholeWord?: boolean;       // 默认 false
  regex?: boolean;           // 默认 false
  include?: string | null;   // 路径子串或 *、? 简单 glob
  maxResults?: number;       // 默认 2000
  includeExcluded?: boolean; // 默认 false
}
```

Tauri：`invoke("search_text", { q })`，根目录来自当前窗口。

浏览器：GET `/__vibec/grep?q=...&case=1&word=1&regex=1&include=*.cpp&all=1&max=2000`。布尔参数接受 `1`、`true`。

CLI：`vibec -C <工程> grep <查询> [--case] [--word] [--regex] [--include X] [--all] [--max-results N]`。以 `-` 开头的查询放在 `--` 后。

结果结构：`{ files: [{ rel, hits: [{ line, col, len, text, textStart }] }], total, truncated }`。`line` 从 1 起，`col`、`len` 和 `textStart` 均按 Unicode 字符计数；`textStart` 是补充字段，表示截取文本在原行中的偏移，前端高亮位置为 `col - textStart`。文本最多保留 300 个字符，围绕命中截取。`total` 是返回命中数量，发现超出上限的额外命中时 `truncated=true`。

默认排除 `default_exclude()` 里的目录。开启第三方目录后，仍跳过 `.git`、`node_modules`、`target`；始终跳过超过 2 MiB 的文件、前 8 KiB 含零字节的文件和符号链接。正文以 UTF-8 lossy 解码。全文正则逐行匹配；空查询返回空结果。组件提前拦截非法表达式、环视及回溯引用，CLI 和 Tauri 也会使用 Rust regex 校验。

### 组件接入

两个组件均为具名导出，props 与任务约定一致：

```tsx
import { SearchPanel } from "./SearchPanel";
import { QuickOpen, useQuickOpenHotkey } from "./QuickOpen";

// 在 App 或工程外壳组件顶层：
const [quickOpen, setQuickOpen] = useState(false);
const [searchFocusKey, setSearchFocusKey] = useState(0);
useQuickOpenHotkey(setQuickOpen);

// 搜索侧栏中：
<SearchPanel
  project={project}
  autoFocusKey={searchFocusKey}
  initialQuery=""
  onOpenFile={openFile}
  onOpenFn={openFunction}
/>

// 工程外壳中保持挂载：
<QuickOpen
  open={quickOpen}
  onClose={() => setQuickOpen(false)}
  files={project.files}
  project={project}
  onOpenFile={openFile}
  onOpenFn={openFunction}
/>
```

调用方的 `openFile(rel, line?)` 接收相对路径和从 1 起的行号，`openFunction(id)` 接收函数 ID。`files` 也可以传入主代理提供的完整工程文件列表。

`useQuickOpenHotkey(setQuickOpen)` 处理 Ctrl/Cmd+P、阻止浏览器打印并处理 Esc。Ctrl/Cmd+Shift+F 由 App 注册：阻止默认行为、切换到搜索侧栏、执行 `setSearchFocusKey(v => v + 1)`，组件会聚焦并全选输入。`initialQuery` 变化时会同步输入内容。

快速打开支持 `@` 只搜函数、末尾 `:正整数` 跳到指定行；函数结果带行号后缀时调用 `onOpenFile`，否则调用 `onOpenFn`。最近文件在组件调用 `onOpenFile` 时记录，按 `project.root` 隔离存入 localStorage，最多 10 个。

## 验证证据

以下命令均于本工作树实际执行并通过：

| 命令 | 结果 |
| --- | --- |
| `cd app; npx tsc -b` | 退出码 0，两个组件通过类型检查 |
| `cargo check -p vibec-app` | 退出码 0 |
| `cargo build -p vibec` | 退出码 0 |
| `cargo test -p vibec-core` | 5 个测试通过，0 失败 |
| `cd app; npx vite build` | 退出码 0 |
| `cd app; node scripts/test-search-components.cjs` | 16 项匹配断言、3 项渲染断言通过 |

首次 Tauri 检查提示 `resource path binaries\vibec-x86_64-pc-windows-msvc.exe doesn't exist`。使用现有 `node scripts/prepare-cli.mjs` 生成被 Git 忽略的 sidecar 后检查通过。

搜索单元测试覆盖普通匹配、大小写、全词、正则、结果截断、中文长行及原始坐标、二进制与大文件排除、第三方目录开关、glob、非法正则、UTF-8 lossy、零宽匹配、CRLF 和零结果上限。将搜索暂时替换为空实现时，原有 4 个测试全部失败；恢复后通过。

真实工程 `D:/vscode_project/vibec-sandbox/LD_MLScan_lingang` 的 CLI 与 Vite GET 接口结果一致：

| grep 查询与参数 | 命中 | 文件 |
| --- | ---: | ---: |
| `levelMeter` | 28 | 8 |
| `levelmeter --case` | 0 | 0 |
| `levelMeter --case` | 4 | 2 |
| `levelMeter --word` | 1 | 1 |
| `levelMeter[A-Za-z_]* --regex --include *.cpp` | 15 | 4 |

额外验证：HTTP `max=1` 返回 1 个命中且 `truncated=true`；`q=--help` 按普通文本查询；非法正则 `[` 返回明确的编译错误。

## 问题与后续验收

浏览器自动化因 native pipe 不可用无法连接，视觉布局与真实键盘交互需主代理接入后验收；组件已通过类型、匹配逻辑和服务端渲染检查。Tauri 命令已通过编译检查，实际窗口调用随 App 接入一起验收。

构建存在主包大于 500 kB、依赖 `use no memo` 指令及 Windows 链接器输出警告，命令均成功退出。

为遵守允许修改文件清单，构建生成的 `Cargo.lock` 与 `app/tsconfig.tsbuildinfo` 改动已还原。`regex` 已存在于锁文件的依赖图，集成时主代理需让 Cargo 统一更新 `vibec-core` 的直接依赖记录；如直接运行 `--locked`，应先完成这一步。
