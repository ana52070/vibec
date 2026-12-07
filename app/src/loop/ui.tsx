import type { ReactNode } from 'react';
import type { LoopIssue, LoopState, SmallPr } from '../api';
export type Tone = 'muted' | 'active' | 'good' | 'bad';
export function StatusPill({ children, tone = 'muted' }: { children: ReactNode; tone?: Tone }) { return <span className={`loop-status loop-${tone}`}>{children}</span>; }
export function BranchTag({ children }: { children: ReactNode }) { return <span className="loop-branch">{children}</span>; }
export function Empty({ children }: { children: ReactNode }) { return <div className="loop-empty">{children}</div>; }
export function AiSaying({ children }: { children: ReactNode }) { return <div className="loop-ai"><span className="loop-ai-label">AI 说法</span><div>{children}</div></div>; }
export function prStatus(pr: SmallPr): { text: string; tone: Tone } {
  if (pr.status === 'changes_requested') return { text: '已打回', tone: 'bad' };
  if (pr.blocked) return { text: '被阻塞', tone: 'bad' };
  return pr.status === 'merged' ? { text: '已合并', tone: 'good' } : { text: '待审', tone: 'active' };
}
export function issueStatus(issue: LoopIssue, state: LoopState): { text: string; tone: Tone } {
  if (issue.status === 'closed') return { text: '已完成', tone: 'good' };
  if (issue.status === 'cancelled') return { text: '已取消', tone: 'muted' };
  const prs = state.prs.filter(p => p.issueId === issue.id);
  if (prs.some(p => p.status === 'changes_requested')) return { text: '有打回', tone: 'bad' };
  const count = prs.filter(p => p.status !== 'merged').length;
  if (count) return { text: `待审（${count}）`, tone: 'active' };
  if (issue.needsSync) return { text: '待同步主干', tone: 'active' };
  const uat = state.uats.find(u => u.issueId === issue.id);
  if (uat?.report?.verdict === 'fail' && uat.valid) return { text: '验收不过', tone: 'bad' };
  if (issue.needsTutorial && prs.length) return { text: '待写教程', tone: 'active' };
  if (issue.status === 'awaiting_uat' || prs.length) return { text: '待验收', tone: 'active' };
  return { text: '等 AI 交活', tone: 'active' };
}
