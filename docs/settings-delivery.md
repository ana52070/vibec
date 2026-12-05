# 设置窗口交付记录

## 状态

已完成。分支：`feat/settings`。

## 完成内容

- 工程和启动器标题栏新增设置齿轮；三种窗口统一支持 Ctrl+,、Ctrl+=、Ctrl+-、Ctrl+0。
- 独立设置窗口固定 label `settings`，异步创建，880×620，最小 720×480，复用窗口并恢复焦点。
- 外观、编辑器、文件、画布、提示词、常规、关于七分类，共 20 项偏好，即时保存。
- 全局配置保存到应用配置目录 `settings.json`，通过 `settings-changed` 广播。预览使用 `vibec.settings` localStorage 和 storage 事件。
- 主要界面浅色、深色、跟随系统；统一缩放和界面字号；编辑器通过 Compartment 动态应用字体、字号、Tab、换行、白话说明、Git 标记、当前行高亮。
- 自动保存复用现有保存函数及磁盘冲突保护；支持失焦和延迟 1 秒。
- 画布卡片数、每行泳道数参数化，卡片细节默认设置接入现有开关。
- 提示词支持附加要求与 SKILL.md 路径开关；资源管理器和 Ctrl+P 支持额外目录前缀过滤。
- 最后一个工程关闭后按设置决定是否显示启动器；关于页展示应用版本、CLI 目录与 PATH 状态、设置目录入口和带确认的恢复默认值。

## 变更位置与对外接口

| 位置 | 接口或关键函数 |
| --- | --- |
| `app/src/settingsModel.ts` | `Settings`、`DEFAULTS`、`mergeSettings(value)`、`isExcluded(path, exclude)`；点号键扁平对象 |
| `app/src/settings.ts` | `useSettings()`、`updateSetting(key, value): Promise<void>`、`resetSettings()`、`useResolvedTheme()`、`SettingsEffects` |
| `app/src/Settings.tsx` | 设置页，无外部 props |
| `app/src/api.ts` | 两套 `getSettings()`、`saveSettings(value)`、`openSettings()`、`settingsInfo()`、`openSettingsDirectory()`；`listFiles` 统一过滤 |
| `app/src-tauri/src/settings.rs` | async 命令 `get_settings`、`save_settings(value: Value)`、`open_settings`、`settings_info`、`open_settings_directory` |
| `app/src-tauri/src/lib.rs` | 注册命令；Destroyed 事件读取 `general.showLauncherOnClose` |
| `app/src/main.tsx` | `?settings=1` 路由和三种窗口共享设置效果 |
| `app/src/TitleBar.tsx`、`Launcher.tsx`、`App.tsx` | `Icon.settings`、入口、提示词、排除过滤 |
| `app/src/Editor.tsx`、`codeTheme.ts` | 设置 Compartment、自动保存、`cppExtensions(dark = false)` |
| `app/src/lanes.ts` | `buildLanes(p, ix, expanded, pinned, cardsPerLane = 4)`；`placeLanes(model, size, perRow = 5)`，旧调用兼容 |
| `app/src/LaneCanvas.tsx` | 从 hook 读取画布参数和卡片细节 |
| `app/src/shell.css` | 末尾 set- 小节与深色变量覆盖 |
| `app/src-tauri/capabilities/default.json` | 增加 settings 窗口权限范围 |

## 验证证据

以下检查均通过：

- `cd app; npx tsc -b`
- `cargo check -p vibec-app`
- `cargo build -p vibec`
- `cd app; npx vite build`
- `node app/scripts/test-settings.mjs`：默认值、损坏配置回退、数值范围、枚举和目录前缀边界。
- `python app/scripts/test-settings-browser.py`：880×620 设置布局、跨窗口主题/字号/缩放、系统主题变化、缩放快捷键、编辑器动态配置保留未保存文本、白话说明显示、自动保存触发、画布细节同步、目录过滤、提示词、刷新持久化、恢复默认值确认、启动器设置入口；额外覆盖设置保存延迟 300ms 时逐键输入保留全部字符、编辑器保存延迟 2500ms 期间继续编辑后补存。页面异常为 0。
- `git diff --check`

浏览器预览使用 `VIBEC_ROOT=D:/vscode_project/vibec-sandbox/LD_MLScan_lingang`，端口 1435。自动保存验证拦截写入请求，检查延迟与失焦触发及请求内容，未执行实际文件写入。

Rust 检查前运行仓库已有 `node scripts/prepare-cli.mjs` 准备 sidecar。Vite 构建包含体积和第三方模块指令警告，退出码为 0。

截图在 `docs/settings-evidence/`：

- `settings-light.png`：顶部居中标题，左侧 210px 导航，右侧白色圆角设置卡片和胶囊下拉控件。
- `settings-dark.png`：深灰背景、浅色文字，主题、缩放与字号即时同步。
- `project-dark-editor.png`：工程编辑器深色配色、动态字号、行高亮和 Git gutter。
- `project-dark-canvas.png`：深色画布和展开的卡片细节。

## 问题与风险

- Tauri 独立窗口创建、窗口复用、配置目录打开及最后工程关闭行为未在桌面端实际验证；Rust 编译检查通过。
- `files.encoding` 与 `general.restoreTabs` 按要求存储并导出，读写编码和标签恢复留给对应功能接入。
- 折叠泳道保留现有优先逻辑，线程入口、跨泳道连接和固定卡片可超过常规卡片数。
- Windows 下 `Settings.tsx` 与 `settings.ts` 的无扩展名解析冲突；入口显式导入 `.tsx` 并对扩展名诊断做单行抑制，TypeScript、Vite 构建及预览均通过。
