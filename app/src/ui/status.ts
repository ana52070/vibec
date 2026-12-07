import type { LoopIssue, LoopState, SmallPr } from '../api';
export type StatusTone = 'muted' | 'accent' | 'red' | 'amber' | 'green' | 'purple';
export interface BadgeStatus { text: string; tone: StatusTone; cancelled?: boolean }
type Issue = Pick<LoopIssue, 'id' | 'status'> & Partial<LoopIssue>;
type State = { prs?: Pick<SmallPr, 'issueId' | 'status'>[]; uats?: LoopState['uats'] };
export function prBadge(pr: Pick<SmallPr, 'status'> & Partial<SmallPr>): BadgeStatus {
  if (pr.status === 'changes_requested' || pr.blocked) return { text: pr.blocked ? '被阻塞' : '已打回', tone: 'red' };
  return pr.status === 'merged' ? { text: '已合并到 feat', tone: 'green' } : { text: '待审', tone: 'accent' };
}
export function issueBadge(issue: Issue, state: State = {}): BadgeStatus {
  if (issue.status === 'closed') return { text: '已合入主干', tone: 'purple' };
  if (issue.status === 'cancelled') return { text: '已取消', tone: 'muted', cancelled: true };
  const prs = state.prs?.filter(p => p.issueId === issue.id) ?? [];
  if (prs.some(p => p.status === 'changes_requested')) return { text: '已打回', tone: 'red' };
  if (state.uats?.some(u => u.issueId === issue.id && u.valid && u.report?.verdict === 'fail')) return { text: '验收失败', tone: 'red' };
  if (prs.some(p => p.status === 'open')) return { text: '待审', tone: 'accent' };
  if (issue.needsSync || issue.status === 'awaiting_sync') return { text: '待同步', tone: 'amber' };
  if (issue.needsTutorial && prs.length) return { text: '待写教程', tone: 'amber' };
  if (issue.status === 'awaiting_uat' || prs.length) return { text: '待验收', tone: 'amber' };
  if (issue.status === 'in_progress') return { text: '进行中', tone: 'accent' };
  return { text: '等 AI 交活', tone: 'muted' };
}
