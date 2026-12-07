# v0.2.0 后端与 CLI 交付报告

状态：已完成。工作分支：feat/loop-core。

## 完成内容

- issue 新建自动开 feat 分支、不切换工作区；列表、取消与最终合并自动关闭。
- 小 PR 使用真实分支登记、同分支更新、五段描述、逐条评论回复、打回、整摞合并、祖先阻塞与登记时 checks 证据。
- 循环 JSON 和图片统一存放 Git 公共目录 vibec/，操作系统文件锁跨进程、跨 worktree 生效，写临时文件并原子 rename。
- 按登记 SHA 固定审阅差异、函数级 ChangedFn 与文件源码，支持仓库子目录工程。
- 最终 PR 推导同步/UAT 状态，功能汇总、教程用户编辑及用户步骤积累、图片读写、验收提交与教程双哈希绑定、归档冻结。
- 所有合并先用固定 SHA 在临时 detached worktree 创建 --no-ff 合并提交，再 CAS 更新未检出分支；目标为当前干净工作区时快进到已生成合并提交；其他 worktree 已检出目标时拒绝。清理时保留已检出或产生新提交的分支并返回 warnings。
- 纯函数提示词、Git 树拓扑数据、AI CLI、Tauri 命令与浏览器中间件接线。
- 退役 requests、ownership、review-base、相关 CLI/Tauri/浏览器接口与旧前端入口，保留 annotations 兼容字段和 Git 面板。
- 更新协作 SKILL 及版本 0.2.0。

## 前端 API 契约

完整类型、函数、动作、状态说明和双端路由见 `docs/loop-core-api.md`，对应 `app/src/api.ts`。

前端必须在小 PR 合并时发送所见 expectedHead，整摞发送 expectedHeads；UAT 发送所测 commit 与所见 tutorialHash。后端据此拒绝旧页面对新版本的批准。

## 验证证据

| 命令 | 结果 |
|---|---|
| cargo build -p vibec --color never | 通过 |
| cargo test -p vibec-core --color never | 54 项通过，含 12 项循环/快照用例 |
| cargo test -p vibec --color never | 4 项通过 |
| cargo check -p vibec-app --color never | 通过；按现有脚本准备本地 CLI sidecar |
| app 下 npx tsc --noEmit | 通过 |
| app 下 npx vite build | 通过 |
| app 下 node --experimental-strip-types --test src/*.test.mjs | 21 项通过 |
| app 下 node scripts/test-loop-web.mjs | 7 个真实浏览器中间件接口全循环通过，含 PR、源码、图片、提示词、UAT、最终合并与跨站写入拒绝 |
| git diff --check | 通过 |

测试仓库均位于系统临时目录。浏览器链路使用实际 Vite 服务与编译后的 CLI。Tauri 完成编译检查，原生窗口交互留给后续前端验收。

## 独立审查

独立审查发现的 7 类问题已修复并覆盖回归：合并 SHA 重读竞态、旧审阅窗口、父 PR 历史重写、动态基点拒绝合法历史 PR、旧教程窗口、分支清理及归档可变性、子目录文件路径。

## 问题与风险

Vite 输出现有大包体及 react-compiler-runtime 指令提示，构建通过。Windows Rust 链接器输出创建 lib/exp 文件的提示。后续前端使用上述契约构建新界面；本次仅删除旧界面入口。
