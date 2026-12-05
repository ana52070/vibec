# 外壳打磨交付说明

**状态：已完成。** 分支 `feat/shell`，预览端口 `1441`。

## 完成内容

- 设置窗口使用七类导航与白色圆角卡片，分类和各张卡片使用独立线条图标，控件下统一显示当前值；移除底部偏好数量。
- 主题、Tab 宽度和自动保存使用分段按钮；布尔项使用开关；数字使用步进器；缩放使用 80%、90%、100%（默认）、110%、125%、150% 下拉档位。快捷键同步使用这些档位。
- 三种窗口共享缩放效果。Tauri 调用 `getCurrentWebview().setZoom(scale)`；浏览器使用 CSS zoom 与 `calc(100dvh / scale)`，避免底边留白。旧比例在读取时归一到最近档位。
- 标签改为指针捕获，移动超过 4px 开始拖动，提供半透明跟随标签与插入线；支持同组排序、跨组移动、Esc/窗口失焦/指针取消退出，画布标签固定最左。保留 reducer 的重复文件保护。
- 所有动态窗口关闭原生拖放处理器，静态启动器配置 `dragDropEnabled: false`。Explorer.tsx 无 draggable/onDrag/onDrop，无需迁移。
- 移除标题栏小房子按钮。工程名提供打开其他工程、最近工程和显示工程目录菜单，并排除当前路径、禁用不存在的最近工程。

## 变更位置与接口

| 位置 | 关键内容 |
| --- | --- |
| `app/src/SettingsWindow.tsx` | 分类、卡片、NumberSetting 与控件 |
| `app/src/settings.ts` | SettingsEffects、缩放档位与读取归一化 |
| `app/src/TitleBar.tsx` | Icon 线条图标集合 |
| `app/src/EditorTabs.tsx` | 指针拖动、插入命中、浮动标签 |
| `app/src/App.tsx` | 仅标题栏相关菜单逻辑、入口与 home 按钮移除 |
| `app/src/shell.css` | 末尾追加 set-/et- 样式 |
| `app/src-tauri/src/lib.rs` | 仅工程、启动器窗口 builder |
| `app/src-tauri/src/settings.rs` | 设置窗口 builder |
| `app/src-tauri/tauri.conf.json` | 静态启动器 dragDropEnabled |
| `app/src-tauri/capabilities/default.json` | core:webview:allow-set-webview-zoom |
| `app/scripts/test-shell-browser.py` | 1441 浏览器回归，截图写系统临时目录 |

设置键、EditorTabsProps、`move` dispatch 参数保持原有语义；`settings.ts` 新增导出 `ZOOM_LEVELS`。移除内部 HTML5 拖放常量 `TAB_DRAG`，仓库无其他调用。无新增 Tauri 命令，菜单复用 launcher 和 revealPath API。

## 验证证据

- `cd app; npx tsc -b`：通过。
- `cargo check -p vibec-app`：通过。首次缺少打包侧 CLI 文件，执行项目既有 `node app/scripts/prepare-cli.mjs` 后通过。
- `cargo build -p vibec`：通过。
- `cd app; npx vite build`：通过。
- `node app/scripts/test-settings.mjs`：默认值、坏配置、范围、枚举、目录边界通过。
- `node app/scripts/test-editor-groups.mjs`：排序、拆组、跨组、重复保护和关闭回退通过。
- `node --test app/src/answers.test.mjs app/src/answerSaver.test.mjs`：4/4 通过。
- `python app/scripts/test-shell-browser.py`：七类设置在 880×620 下无横向溢出；全部卡片当前值和独立图标；主题切换；三种窗口全部六档缩放底边贴合；快捷键档位与上限；工程菜单；真实鼠标指针同组排序、跨组移动、重复保护、Esc 取消、110% 下拖动通过，无 pageerror。
- 已查看设置和工程截图。截图位于 `%TEMP%/vibec-shell-evidence`，不纳入提交。未安装依赖。

## 问题与风险

Tauri 原生缩放和 Windows 桌面指针拖动未桌面实测，Rust 编译与浏览器交互验收已通过。Vite 报告大于 500 kB 的产物与依赖 `use no memo` 指令警告；CLI 构建有 Windows 链接器信息警告，命令均成功退出。

本次改版将缩放与主题控件类型改为下拉和分段按钮，旧的 `test-settings-browser.py` 使用原控件操作方式；本次使用新增 `test-shell-browser.py` 验收。
