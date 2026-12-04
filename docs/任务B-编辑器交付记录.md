# 任务 B：中间标签页编辑器交付记录

状态：已完成。

## 完成内容与位置

- `app/src/codeTheme.ts`：共享浅色 C++ 语法主题；`CodePane.tsx` 同步使用。
- `app/src/Editor.tsx`：可编辑 CodeMirror、保存与 mtime 冲突保护、外部修改检查、CRLF/BOM 保持、搜索替换、跳行、定义跳转与多候选、白话块与悬停说明、工作区 git gutter、审阅范围整行标记、2MB 只读限制。
- `app/src/EditorTabs.tsx`：固定画布标签、文件名与同名目录、脏状态、中键关闭、横向滚动。
- `App.tsx`：标签状态与关闭确认、隐藏保留编辑器实例、中间区域接入、预览保存后刷新。Inspector 增加编辑入口；BlockView 增加源码入口；LaneCanvas 增加右键菜单。
- LaneCanvas 额外做了定位所必需的补齐：选中函数加入展开集合；节点生成后重试平移；无线程归属的定位目标临时展示在右侧。
- `git.rs` / CLI / Tauri / `api.ts` / Vite 中间件：一致的读写及文件行改动接口。

## 对外接口

`EditorProps`、`EditorTabsProps` 按任务要求导出，字段及回调保持既定签名。

Inspector、BlockView、LaneCanvas 新增可选 `onOpenFile?: (rel: string, line: number) => void`。

前端 API：

```ts
readFileMeta(rel: string): Promise<{ text: string; mtime: number }>
writeFile(rel: string, content: string, expectedMtime?: number): Promise<number>
fileLineChanges(rel: string): Promise<{
  added: [number, number][];
  modified: [number, number][];
  deleted: number[];
}>
```

Tauri 异步命令：`read_file_meta(rel)`、`write_file(rel, content, expectedMtime: number | null)`、`file_line_changes(rel)`。mtime 使用 Unix 毫秒；冲突返回 `CONFLICT`。

预览接口：`GET /__vibec/file-meta?rel=`、`POST /__vibec/write`、`GET /__vibec/file-changes?rel=`。写入体为 `{ rel, content, expectedMtime }`，冲突为 HTTP 409。

Rust：`vibec_core::git::file_line_changes(root, rel) -> Result<LineChanges>`。CLI：`vibec -C <root> file-changes <rel>`，JSON 输出。

## 验证记录

- `cd app; npx tsc -b`：通过。
- `cargo check -p vibec-app`：通过。首轮发现缺少 sidecar，运行既有 `cd app; node scripts/prepare-cli.mjs` 生成后通过。
- `cargo build -p vibec`：通过。
- `cd app; npx vite build`：通过，保留 bundle 大小及依赖模块指令警告。
- `cargo test --workspace`：通过，新增 2 项真实仓库测试覆盖替换、新增、删除、未跟踪文件、越界及非仓库。
- `git diff --check`：通过。

浏览器预览使用端口 1442 和指定 LD_MLScan_lingang 沙盒；通过页面中的真实 CodeMirror 实例、键盘/鼠标事件及实际 HTTP IO 验证：

- 只读视图与编辑器显示 7 类不同语法色，函数上方显示白话块，悬停显示 summary、steps、note 和过期状态。
- Ctrl+S 写入文件并清除脏状态；Ctrl+F 显示中文查找替换；F12 与 Ctrl+点击从 lidar_processing.cpp 跳到 detection_strategy.cpp:7；Ctrl 悬停带下划线。
- updateLoop 展示 4 项候选，选择后打开 livox_adapter.h。
- 外部改动出现冲突条；两种处理按钮均验证。过期时间戳返回 409 CONFLICT，文件文本保持；读取两种越界路径返回 400。
- 采用磁盘版后 Ctrl+Z 不会恢复旧版本。保存期间继续输入保留脏状态，后续输入未被写进本次保存，也未误报外部冲突。
- CRLF 文档编辑保存后所有换行仍为 CRLF；2,280,022 字节文件静默重载为只读。
- 标签切换保留同一编辑器实例；关闭脏标签显示确认条。点击白话块进入函数逻辑，再点“打开源码”返回同一文件第 570 行。
- 临时修改函数体后审阅范围显示 1 条淡橙整行高亮，恢复后清除；git gutter 标出 575 行修改；画布右键源码入口跳到函数首行 570；编辑器定位按钮切回画布并选中 levelMeterDetectWorker。

## 问题与风险

- 关闭整个窗口时尚未加入未保存文件确认，按任务约定保留此项。
- Tauri 端完成编译与 workspace 测试，原生窗口交互未实测；交互验证使用浏览器预览。
- 原有函数级审阅忽略纯注释/空白修改，所以沙盒初始 575 行注释只显示 git gutter，不产生函数审阅范围。文件行标记 API 仍准确返回 `[575,575]`。
- 沙盒测试源码通过 git checkout 后恢复备份，最终仅保留原有 575 行 `// 加锁` 注释差异。
