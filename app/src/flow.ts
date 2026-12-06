import { invoke } from "@tauri-apps/api/core";
// Local check (mirrors api.ts) so pure helpers in this file stay importable by node --test.
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type IssueStatus = "open" | "in_progress" | "awaiting_uat" | "closed" | "cancelled";
export type PrStatus = "open" | "changes_requested" | "merged";
export interface UatStep { do: string; expect: string; fail: string; source?: string }
export interface UatReportStep { ok: boolean; note: string; images: string[] }
export interface UatReport { commit: string; verdict: "pass" | "fail"; submittedAt: number | string; steps: UatReportStep[] }
export interface Uat { tutorial: UatStep[]; report: UatReport | null; valid: boolean }
export interface Issue { id: number; title: string; body: string; status: IssueStatus; branch: string; base: string; created: number | string; finalSummary: string; featHead: string; uat: Uat | null }
export interface PrSections { what: string; why: string; principle: string; impact: string; verify: string }
export interface PrComment { id: string; author: string; fnName: string; line: number | null; text: string; at: number | string; resolved: boolean }
export interface DiffHunk { header: string; lines: string[] }
export interface DiffFile { path: string; hunks: DiffHunk[] }
export interface SmallPr { id: string; issueId: number; branch: string; title: string; sections: PrSections; status: PrStatus; stackOn: string | null; created: number | string; mergedSha: string | null; comments: PrComment[]; diff: DiffFile[]; checkFindings: number | null }
export interface GraphCommit { sha: string; short: string; subject: string; parents: string[]; refs: string[]; time: number }
export interface GraphBranch { name: string; head: string; kind: "main" | "feat" | "pr" | "other"; issueId: number | null; prId: string | null }
export interface FlowState { isRepo: boolean; currentBranch: string; mainHead: string; issues: Issue[]; prs: SmallPr[]; graph: { commits: GraphCommit[]; branches: GraphBranch[] } }

export type FlowAction =
  | { type: "create_issue"; title: string; body: string }
  | { type: "create_pr"; issueId: number; slug: string; title: string; sections: PrSections; files: { path: string; content: string }[]; stackOn: string | null }
  | { type: "add_comment"; prId: string; text: string; fnName?: string; line?: number | null }
  | { type: "request_changes"; prId: string; text: string; fnName?: string }
  | { type: "resolve_comment"; prId: string; commentId: string }
  | { type: "merge_pr"; prId: string }
  | { type: "set_tutorial"; issueId: number; steps: UatStep[] }
  | { type: "add_tutorial_step"; issueId: number; step: UatStep }
  | { type: "submit_uat"; issueId: number; verdict: "pass" | "fail"; steps: { ok: boolean; note: string; images: { name: string; dataBase64: string }[] }[] }
  | { type: "merge_final"; issueId: number }
  | { type: "sync_main"; issueId: number }
  | { type: "cancel_issue"; issueId: number; deleteBranch: boolean }
  | { type: "set_final_summary"; issueId: number; summary: string };

export interface IssueProgress { open: number; merged: number; changes: number; total: number; unresolved: number }
export function issueProgress(issue: Issue, prs: SmallPr[]): IssueProgress {
  const mine = prs.filter(p => p.issueId === issue.id);
  return {
    open: mine.filter(p => p.status === "open").length,
    merged: mine.filter(p => p.status === "merged").length,
    changes: mine.filter(p => p.status === "changes_requested").length,
    total: mine.length,
    unresolved: mine.reduce((n, p) => n + p.comments.filter(c => !c.resolved).length, 0),
  };
}
export function issueStep(issue: Issue, prs: SmallPr[]): string {
  if (issue.status === "closed") return "已关闭";
  if (issue.status === "cancelled") return "已取消";
  if (issue.status === "awaiting_uat") return "待 UAT";
  const prog = issueProgress(issue, prs);
  if (prog.total === 0) return "等 AI 交活";
  if (prog.open > 0 || prog.changes > 0) return "待审";
  if (prog.merged === prog.total && prog.total > 0) return "待 UAT";
  return "等 AI 交活";
}
export function unresolvedCommentCount(prs: SmallPr[]): number { return prs.reduce((n, p) => n + p.comments.filter(c => !c.resolved).length, 0); }
export function awaitingUatCount(issues: Issue[]): number { return issues.filter(i => i.status === "awaiting_uat").length; }
export function prHasUnresolved(pr: SmallPr): boolean { return pr.comments.some(c => !c.resolved); }
export function defaultPromptSelection(state: FlowState): { issueIds: number[]; commentPrIds: string[] } {
  return {
    issueIds: state.issues.filter(i => i.status === "open" || i.status === "in_progress").map(i => i.id),
    commentPrIds: state.prs.filter(p => prHasUnresolved(p)).map(p => p.id),
  };
}
export type TreeBadge = "uat-pass" | "uat-pending" | "unresolved" | null;
export function treeBadgeForCommit(sha: string, state: FlowState): TreeBadge {
  for (const issue of state.issues) {
    if (issue.status === "closed" && issue.featHead && sha.startsWith(issue.featHead.slice(0, 7))) return "uat-pass";
    // mergedSha on PRs or featHead match for awaiting
    if (issue.status === "awaiting_uat" && issue.featHead && (sha === issue.featHead || sha.startsWith(issue.featHead.slice(0, 7)))) return "uat-pending";
  }
  // unresolved if any PR mergedSha? or branch head
  for (const br of state.graph.branches) {
    if (br.head === sha && br.prId) { const pr = state.prs.find(p => p.id === br.prId); if (pr && prHasUnresolved(pr)) return "unresolved"; }
  }
  return null;
}
export function canMergeFinal(issue: Issue): boolean { return !!(issue.uat?.valid && issue.uat.report?.verdict === "pass"); }
export function mergeFinalDisabledReason(issue: Issue): string {
  if (!issue.uat) return "尚无 UAT 教程/报告";
  if (!issue.uat.report) return "尚未提交 UAT 报告";
  if (!issue.uat.valid) return "代码已更新，报告已失效，需复测";
  if (issue.uat.report.verdict !== "pass") return "UAT 未通过";
  return "";
}

async function postJson<T>(url: string, body: unknown): Promise<T> {
  const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}
async function getJson<T>(url: string): Promise<T> { const r = await fetch(url); if (!r.ok) throw new Error(await r.text()); return r.json(); }

/** 后端把 UAT 放在顶层 uats 数组里（按 issueId），前端统一挂回 issue.uat 上。 */
function normalizeState(s: FlowState & { uats?: { issueId: number; tutorial: Uat["tutorial"]; report: Uat["report"]; valid: boolean }[] }): FlowState {
  if (Array.isArray(s.uats)) {
    for (const issue of s.issues) {
      const u = s.uats.find(x => x.issueId === issue.id);
      issue.uat = u ? { tutorial: u.tutorial ?? [], report: u.report ?? null, valid: !!u.valid } : (issue.uat ?? null);
    }
  }
  return s;
}

export const flowApi = {
  state: async (): Promise<FlowState> => normalizeState(inTauri ? await invoke<FlowState>("flow_state") : await getJson<FlowState>("/__vibec/flow")),
  act: async (action: FlowAction): Promise<FlowState> => normalizeState(inTauri ? await invoke<FlowState>("flow_act", { action }) : await postJson<FlowState>("/__vibec/flow", action)),
  prompt: (input: { issueIds: number[]; commentPrIds: string[]; extra: string }): Promise<{ prompt: string }> =>
    inTauri ? invoke<{ prompt: string }>("flow_prompt", { input }) : postJson<{ prompt: string }>("/__vibec/flow-prompt", input),
};
