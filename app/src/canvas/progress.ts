import type { LoopState, SmallPr } from '../api';
export type FunctionPr = SmallPr & { issueTitle?: string };

/** 仅由循环快照派生；缺失 touchedFunctions 的旧 PR 视为空。 */
export function functionProgress(state: LoopState | null): Map<string, FunctionPr[]> {
  const result = new Map<string, FunctionPr[]>();
  if (!state) return result;
  const issues = new Map(state.issues.map(issue => [issue.id, issue.title]));
  for (const pr of state.prs) {
    if (pr.status !== 'open' && pr.status !== 'changes_requested') continue;
    const entry = { ...pr, issueTitle: issues.get(pr.issueId) };
    for (const id of new Set(pr.touchedFunctions ?? [])) {
      const list = result.get(id) ?? []; list.push(entry); result.set(id, list);
    }
  }
  return result;
}
