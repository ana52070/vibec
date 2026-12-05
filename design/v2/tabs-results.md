# 中间标签栏交付记录

状态：已完成。

## 完成内容

- 文件标签支持组内排序、插入线与跨组移动；画布固定第一组最左。
- 文件右键菜单提供任务中全部项目，统一使用 ContextMenu；画布菜单仅关闭其他、关闭全部。关闭类菜单作用于所在组，全部保存覆盖两个组。
- 批量与单文件关闭共用应用内保存确认，列出未保存文件；全部保存失败时保留窗口/文件并显示错误。取消返回编辑，不保存直接执行关闭。
- 最多两个编辑组，各有标签和活动文件；点击切换当前组；Ctrl+P、资源管理器、搜索在当前组打开文件；右组最后一个文件关闭后回收。
- 跨组移动保留稳定标签 ID、同父节点与 Editor 实例，浏览器验收确认 DOM 身份与撤销记录保留。
- 同文件双实例独立编辑，一侧保存通知另一侧检查磁盘；干净实例自动重载，脏实例显示现有冲突保护。
- 菜单与 Ctrl+S 通过命令式接口保存。连续保存排队，关闭请求等待在途保存完成，避免保存命令被忽略。
- 支持 Ctrl+W、Ctrl+Tab、Ctrl+Shift+Tab、Ctrl+反斜杠；保留中键关闭、完整路径悬停与同名目录提示。
- 活动文件路径显示在标题栏；菜单可展开资源管理器、清空过滤并选中当前目标文件。
- 浏览器 beforeunload 保护；Tauri onCloseRequested 同步拦截并复用确认框，确认后 destroy，已增加对应权限。

## 变更位置与对外接口

| 文件 | 职责与接口 |
| --- | --- |
| app/src/editorGroups.ts | FileTab / GroupsState / GroupId；initialGroups、reduceGroups、closeCandidates 纯状态转换 |
| app/src/useEditorGroups.ts | useEditorGroups：当前组、保存引用、串行保存、关闭确认、快捷键与窗口监听 |
| app/src/EditorWorkspace.tsx | 双组网格布局、分隔条、ContextMenu、保存确认框；接收 groups / canvasLabel / editorProps / ranges / onReveal / children |
| app/src/EditorTabs.tsx | 标签拖动、中键、上下文菜单回调；新增 group / current / root / onMenu / onMove，标签使用稳定 id |
| app/src/Editor.tsx | forwardRef 暴露 EditorHandle.save(): Promise<boolean>；新增窗口内 vibec:file-saved 自定义事件，detail 为相对路径 |
| app/src/App.tsx | 当前组打开文件、工作区接线、文件面包屑、资源管理器 reveal 回调 |
| app/src/Explorer.tsx | 新增 reveal?: { rel: string; key: number }，key 递增可重新展开并滚动同一个文件；App 同时将 currentFile 切到目标 rel |
| app/src-tauri/capabilities/default.json | 新增 core:window:allow-destroy |
| app/src/shell.css | 末尾追加 et- 双组布局、拖动指示与对话框样式 |

无新增后端 API 或 Tauri 命令。

## 验证证据

以下均在本 worktree 执行：

- app 目录 npx tsc -b：通过。
- cargo check -p vibec-app：通过。首次检查缺少工作树 sidecar，运行项目已有 app/scripts/prepare-cli.mjs 生成后通过。
- cargo build -p vibec：通过。
- app 目录 npx vite build：通过，存在体积与 react-compiler-runtime 指令的构建警告。
- node app/scripts/test-editor-groups.mjs：通过，覆盖排序、关闭筛选、拆分、跨组身份、同路径防丢失与回退。
- app 目录 node scripts/test-explorer.mjs：通过。
- app 目录 node scripts/test-search-components.cjs：16 项匹配与 3 项渲染断言通过。
- python app/scripts/test-editor-tabs-browser.py：真实 Chrome / Playwright、1434 端口通过全部菜单、路径复制、资源定位、中键、排序、拆分、跨组拖动、DOM/撤销保留、宽度调整、当前组打开、保存同步与冲突、三种关闭选择、快捷键、面包屑和 beforeunload 验收，无 pageerror。
- 保存竞态回归通过拦截并延迟真实 file-changes 请求，检查连续保存排队以及保存中请求关闭最终执行。
- 浏览器真实重载触发 beforeunload 原生提示，选择取消后文档仍在；无脏文件时卸载事件不被阻止。
- 沙盒测试修改的文件以原始字节恢复，并比较测试前后 git diff --binary 完全一致；原有 src/lidar/lidar_processing.cpp 第 575 行附近的“加锁”注释保留。

截图：tabs-evidence/context-menu.png、tabs-evidence/split-editors.png、tabs-evidence/batch-close.png。

## 合并注意

- 目标组已有同路径文件时，跨组拖动激活目标并保留源实例，避免丢失独立编辑内容。
- Explorer reveal 与 currentFile 联动；本次 App 的 onReveal 已同时激活目标标签。合并到其他调用方时保留该接线。
- Tauri 原生标题栏关闭、Alt+F4、destroy 实际流程未在桌面运行验证；本次运行验证覆盖浏览器 beforeunload 分支，Tauri 权限通过 cargo check。
