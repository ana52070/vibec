# v0.2.0 协作循环前端 API 契约

本契约对应 `app/src/api.ts`，桌面与浏览器返回相同 JSON。时间均为 Unix 秒，SHA 为完整提交标识。数字 issueId 自增，PR 标识为 `<issueId>-<顺序号>`。所有接口失败均抛出 Error，错误文本包含中文原因。

## 函数完整签名

```ts
api.loopState(): Promise<LoopState>
api.loopAct(action: LoopAction): Promise<LoopState>
api.loopPrompt(options: PromptOptions): Promise<string>
api.loopChanges(prId: string): Promise<Changes>
api.loopFile(prId: string, rel: string): Promise<PrFile>
api.loopSaveImage(issueId: number, name: string, dataBase64: string): Promise<string>
api.loopImage(issueId: number, name: string): Promise<string>
```

`loopSaveImage` 接受原始 base64 或 data URL，返回唯一文件名；图片扩展名支持 png/jpg/jpeg/webp/gif，每张上限 12 MiB。报告 images 保存这些文件名。`loopImage` 返回可直接赋给 img.src 的 data URL。浏览器请求总上限 20 MiB。

`loopChanges` 使用 PR 登记时的 baseCommit/head，返回按函数分组的源码、行范围；`loopFile` 返回工程相对路径文件完整新旧文本，文件不存在的一侧为 null。它们在分支删除后仍使用已合入主干的提交读取。

## 类型完整定义

```ts
export interface LoopIssue {
  id: number; title: string; body: string;
  status: 'open' | 'in_progress' | 'awaiting_sync' | 'awaiting_uat' | 'closed' | 'cancelled';
  branch: string; base: string; created: number; finalSummary: string;
  featHead?: string; forkCommit: string; acceptedCommit: string | null; needsSync: boolean; needsTutorial: boolean; mergedSha: string | null;
}
export interface PrSections { what: string; why: string; principle: string; impact: string; verify: string }
export interface CommentReply { text: string; at: number }
export interface PrComment {
  id: string; author: string; fnName: string | null; file: string | null; line: number | null;
  text: string; at: number; resolved: boolean; replies: CommentReply[];
}
export interface DiffHunk { header: string; lines: string[] }
export interface PrFileDiff { path: string; hunks: DiffHunk[] }
export interface SmallPr {
  id: string; issueId: number; branch: string; title: string; sections: PrSections;
  status: 'open' | 'changes_requested' | 'merged'; stackOn: string | null;
  created: number; mergedSha: string | null; comments: PrComment[]; diff: PrFileDiff[];
  checkFindings: number | null; checkDetails: string[]; head: string; baseCommit: string; blocked: boolean;
}
export interface UatStep { do: string; expect: string; fail: string; source: 'ai' | 'user' }
export interface UatStepResult { ok: boolean | null; note: string; images: string[] }
export interface UatReport { commit: string; verdict: 'pass' | 'fail'; submittedAt: number; tutorialHash: string; steps: UatStepResult[] }
export interface UatEntry { tutorialHash: string; issueId: number; tutorial: UatStep[]; report: UatReport | null; valid: boolean }
export interface GraphCommit { sha: string; short: string; subject: string; parents: string[]; refs: string[]; time: number }
export interface GraphBranch { name: string; head: string; kind: 'main' | 'feat' | 'pr' | 'other'; issueId: number | null; prId: string | null }
export interface GraphData { commits: GraphCommit[]; branches: GraphBranch[] }
export interface LoopState {
  isRepo: boolean; currentBranch: string | null; mainHead: string | null;
  issues: LoopIssue[]; prs: SmallPr[]; uats: UatEntry[]; graph: GraphData;
  warnings: string[]; userSteps: UatStep[];
}
export interface PrFile { file: string; old: string | null; new: string | null; baseCommit: string; head: string }
export interface PromptOptions { issues?: number[]; comments?: string[]; extra?: string }
export interface PrReplyInput { commentId: string; text: string }
export interface CommentAnchor { file?: string; line?: number; fnName?: string }
export type LoopAction =
  | { type: 'create_issue'; title: string; body?: string; slug?: string }
  | { type: 'cancel_issue'; issueId: number }
  | { type: 'submit_pr'; issueId: number; branch: string; title: string; sections: PrSections; stackOn?: string; replies?: PrReplyInput[] }
  | ({ type: 'add_comment' | 'request_changes'; prId: string; text: string; author?: string } & CommentAnchor)
  | { type: 'resolve_comment'; prId: string; commentId: string }
  | { type: 'merge_pr'; prId: string; expectedHead: string }
  | { type: 'merge_stack'; prId: string; expectedHeads: Record<string, string> }
  | { type: 'set_tutorial'; issueId: number; steps: UatStep[] }
  | { type: 'add_tutorial_step'; issueId: number; step: UatStep }
  | { type: 'submit_uat'; issueId: number; commit: string; tutorialHash: string; verdict: 'pass' | 'fail'; steps: UatStepResult[] }
  | { type: 'set_final_summary'; issueId: number; summary: string }
  | { type: 'sync_main' | 'merge_final'; issueId: number };
export type ChangeKind = "added" | "modified" | "deleted";
export interface ChangedFn {
  id: string; file: string; qual: string; name: string; kind: ChangeKind;
  line: number | null; oldLine: number | null;
  old: string | null; new: string | null; hash: string;
  ranges: [number, number][];
}
export interface Changes {
  target: string; label: string; files: string[]; functions: ChangedFn[];
}
```

`ChangedFn.line/oldLine` 为新旧函数首行（从 1 开始）；ranges 为相对新函数首行的零起始闭区间。old/new 是函数完整源码。非 C/C++ 文件可通过 diff、loopFile 展示，函数列表遵循现有 scope、include/exclude 过滤。

## 状态与页面使用

- `issues` 是归属入口，`prs.filter(p => p.issueId === issue.id)` 得到小 PR。保存的 open 按运行状态推导为 in_progress、awaiting_sync 或 awaiting_uat；closed/cancelled 为终态。
- issue 名下至少一个 PR 且全部 merged 后生成最终 PR 状态；needsSync 表示 feat 尚未包含主干最新提交，needsTutorial 表示教程为空。forkCommit 是创建时基点，acceptedCommit 是最终合并所验收的 feat 提交。finalSummary 为功能汇总；featHead 可用于提交 UAT 时的 commit。
- PR status 保留 open/changes_requested/merged，blocked 单独表示某个叠栈祖先被打回，避免覆盖本身状态。未处理评论是 `!comment.resolved`；回复保存在 comments[].replies。重新 submit 要逐条回应全部未处理评论。
- diff、head、baseCommit、checkFindings/checkDetails 是登记时的审阅快照及自动检查证据；分支追加提交后需重新登记才能合并。checkFindings=null 时 checkDetails 记录无法检查的原因，登记仍可成功。
- uats 按 issueId 关联。valid 同时检查 feat 提交与教程哈希；代码或教程变化使报告失效，报告内容保留。已关闭 issue 的有效验收记录保留，mergedSha 对应 Git 树最终合并节点。
- graph.commits 按拓扑序、最多 400 条；graph.branches 包含 main/master、feat/*、pr/*，用 issueId/prId 与状态关联。分支清理后通过 issue.mergedSha、PR mergedSha 和 UAT report 显示历史节点。
- warnings 是本次动作告警（待审超过 3 个、检出分支跳过删除等），应在操作结果中展示；下一次 state 查询不持久化告警。
- userSteps 是用户增改教程时积累的步骤，后续 AI 提示词自动带上。set_tutorial 可用于整份编辑，用户增改的步骤标 source=user；add_tutorial_step 强制保存为 user。
- merge_pr 必须携带用户所见的 PR head 作为 expectedHead；merge_stack 携带整摞待合 PR 的 id→head 映射 expectedHeads。版本改变时接口拒绝，前端应刷新并要求重新审阅。CLI pr merge 可用 --expected-head / --expected-heads JSON 显式传入；缺省时采用命令发起瞬间读取的登记版本。
- submit_uat 必须传入当前页面所测 commit 与 UatEntry.tutorialHash；教程改变后旧窗口不能提交 pass，需按当前教程重新验收。closed/cancelled 后教程、汇总与同步动作被拒绝，历史验收不受遗留分支的新提交影响。
- 提示词 options.comments 是 PR ID 数组，自动取其中未处理评论；所选 issue 的 UAT fail 报告自动带入提示词。附加话放 extra。

## 双端路由

| api 函数 | Tauri 命令 | 浏览器路由 |
|---|---|---|
| loopState | loop_state | GET /__vibec/loop/state |
| loopAct | loop_act {action} | POST /__vibec/loop/act |
| loopPrompt | loop_prompt {issues,comments,extra} | POST /__vibec/loop/prompt |
| loopChanges | loop_changes {prId} | GET /__vibec/loop/changes?prId=... |
| loopFile | loop_file {prId,rel} | GET /__vibec/loop/file?prId=...&rel=... |
| loopSaveImage | loop_save_image {issueId,name,dataBase64} | POST /__vibec/loop/save-image |
| loopImage | loop_image {issueId,name} | GET /__vibec/loop/image?issueId=...&name=... |

POST 使用 application/json；act 请求体就是 LoopAction，其他字段按上表，浏览器经 CLI 执行。Tauri 自动将驼峰参数映射到 Rust。协作数据在 Git 公共目录 vibec/，所有 worktree 共用文件锁；工程可为仓库子目录。

## 保留与移除

保留现有 annotation、checks、scope、symbols、Git stage/unstage/commit、编辑器、线程画布与用户回答接口。移除 requests/saveRequests、ownership/setOwnership、reviewInfo/reviewMark 与对应后端命令和路由。旧 annotation.review 字段继续兼容，SKILL 不再要求填写。
