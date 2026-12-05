# 库代码分析范围交付

状态：已完成。

## 完成内容

- 配置增加 `library`、`notLibrary`、`libraryAuto`（默认 true）。手动路径优先于内置识别，嵌套手动规则按最长路径优先；路径按组件边界匹配。
- 库文件继续解析，函数带 `library` 标记，保留函数查找、快速打开和源码编辑。库函数从泳道、临时定位卡片、线程地图、待说明、覆盖率及 Git 函数审阅过滤；Git 文件改动保留。
- 内置识别 FreeRTOS、RT-Thread、uC/OS、CMSIS、STM32 标准外设库、HAL/LL、纯启动目录、lwIP、FatFs、LVGL、mbedTLS、cJSON、SEGGER、Arduino core 和常见第三方目录。支持 FreeRTOS 三个特征文件和厂商文件名识别。
- 原默认第三方 exclude 转为库识别；已有配置的 exclude 保留原意，scope 输出提示。构建目录仍完全跳过。
- 资源树文件与文件夹灰色显示并带“库”标签，右键可切换。初始化目录保持扫描勾选，库标记独立切换，显示识别依据。
- CLI 输出一级、二级目录的判定、依据、解析文件数，以及版权/License、统一函数前缀候选。Skill 要求先查询范围，对候选说明理由并取得用户确认后才标库，不给库函数写白话说明。

## 变更位置与接口

| 位置 | 接口及作用 |
|---|---|
| `crates/vibec-core/src/scope.rs` | `detect(root, cfg)`、`Scope::decision/is_library`、`report(root, cfg)`、`set_library(root, path, library)` |
| `store.rs`、`lib.rs` | Config 默认兼容；`Project.scope`、`ProjectView.scope`；`FunctionView.library`；todo、stats、thread_map 过滤 |
| `git.rs` | changes() 仅增加两行库过滤，文件列表保留 |
| `crates/vibec-cli/src/main.rs` | `vibec scope [--json] [--set-library <path> / --unset-library <path>]` |
| `app/src-tauri/src/lib.rs` | 异步 `set_library(path: String, library: bool)`；scan_dirs 的目录增加 `library`、`reason`；init_project 增加可选 `library`、`notLibrary` 路径数组 |
| `app/src/api.ts`、`app/vite.config.ts` | `api.setLibrary(path, library)`；浏览器 POST `/__vibec/fs-set-library`，JSON `{rel, library}`，通过 CLI 修改同一配置 |
| `Explorer.tsx`、`lanes.ts`、`LaneCanvas.tsx`、`Launcher.tsx` | 树标记、菜单、泳道/定位过滤、初始化切换；Explorer props 保持现状 |
| `skills/vibec/SKILL.md`、`shell.css` | 分析范围工作流程及 sc- 样式 |

## 验证证据

- `cargo test -p vibec-core`：22 项通过。包含 scope 构造目录树、误判覆盖、自动开关、删除库路径、Keil 线程及第三方解析回归。先观察旧实现回归失败，再验证实现通过。
- `cargo build -p vibec`、`cargo check -p vibec-app`、`cd app; npx tsc -b`、`cd app; npx vite build`：全部通过。Tauri 首次检查缺少 sidecar，复制本次构建的 CLI 至忽略的 binaries 目录后通过。
- 临时 `target/scope-keil-fixture`：User/main.c 用 xTaskCreate 启动 TaskA、TaskB；FreeRTOS 含 tasks/queue/list/timers；Library 含 GPIO 驱动；Start 含启动汇编与 SystemInit。map 统计 3 个工程函数，线程为 main/TaskA/TaskB；stale 仅 3 个 User 函数；7 个库函数仍在完整解析视图并标记 library。
- scope 判定 FreeRTOS、Library、Start 为库；CLI 取消/恢复 FreeRTOS 标记时工程函数数在 8/3 间切换。未知版权目录输出候选；旧 vendor exclude 仍跳过且输出提示。
- 临时 Git 仓库的 changes 文件列表保留 Library 驱动，函数列表仅含 User 的 3 个函数。
- 1444 端口 Chromium 浏览器：目录和文件的库标签、右键取消/恢复、编辑库源码、线程刷新及 Ctrl+P 搜索 prvTimerTask 通过，无页面异常。选中 TaskA 再标记 User 为库的回归先失败，补上临时定位卡片过滤后通过。
- 启动器浏览器预览使用现有模拟扫描数据，验证 3rdpart 默认保持扫描勾选，库标记可单独切换。
- 截图：[资源树与画布](scope-library.png)、[右键菜单](scope-menu.png)、[启动器预览](scope-launcher.png)。

## 状态说明

Tauri 编译已通过，桌面原生交互由集成验收覆盖；本轮交互验收运行于浏览器预览。Vite 构建有体积和 react-compiler 指令提示，构建成功。scope 的文件数沿用解析扫描范围（C/C++/头文件），启动汇编参与启动目录识别。

预览服务关闭，临时工程删除；修改的文本统一 LF。提交信息：`实现库代码分析范围与手动覆盖`。
