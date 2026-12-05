# 编辑组与标签交互实施计划

目标：执行本次任务已定的 VS Code 式双编辑组设计。
架构：editorGroups 纯状态转换；useEditorGroups 管理保存引用与关闭保护；EditorWorkspace 布局与菜单；App 最小接线。
规范：design/v2/_brief-common.md 与任务八项已定设计。
约束：仅授权文件；样式追加 et- 小节；1434 预览；完整恢复沙盒；中文提交。

- [x] 状态测试先失败，再实现排序、拆分、跨组身份、关闭筛选和回退。
- [x] Editor 暴露 save(): Promise<boolean>；保存事件触发同文件检查。
- [x] 标签菜单、双组布局、批量关闭、窗口保护、App 接线与 Explorer reveal。
- [x] 运行状态测试、TypeScript、cargo check -p vibec-app、cargo build -p vibec、Vite 构建。
- [x] 浏览器检查菜单、拖动、快捷键、保存冲突及 beforeunload；恢复沙盒。
- [x] 审查并提交。

审查重点：跨组脏文档与撤销保留；保存失败阻止关闭；右组回收；监听清理。


验收记录：状态测试与浏览器全流程通过；浏览器回归发现连续保存命令被忙碌守卫忽略，已改为串行 Promise 队列，并加入延迟真实行标记请求的确定性回归。独立审查确认稳定实例、关闭保护和监听清理成立。
