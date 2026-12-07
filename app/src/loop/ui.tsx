import type { ReactNode } from 'react';
import type { LoopIssue, LoopState, SmallPr } from '../api';
import StatusBadge from '../ui/StatusBadge';
import { issueBadge, prBadge, type StatusTone } from '../ui/status';
export type Tone = StatusTone | 'active' | 'good' | 'bad';
export function StatusPill({ children, tone = 'muted' }: { children: ReactNode; tone?: Tone }) {
  const mapped = tone === 'active' ? 'accent' : tone === 'good' ? 'green' : tone === 'bad' ? 'red' : tone;
  return <StatusBadge tone={mapped} cancelled={children === '已取消'}>{children}</StatusBadge>;
}
export function BranchTag({ children }: { children: ReactNode }) { return <span className="loop-branch">{children}</span>; }
export function Empty({ children }: { children: ReactNode }) { return <div className="loop-empty">{children}</div>; }
export function AiSaying({ children }: { children: ReactNode }) { return <div className="loop-ai"><span className="loop-ai-label">AI 说法</span><div>{children}</div></div>; }
export function prStatus(pr: SmallPr) { return prBadge(pr); }
export function issueStatus(issue: LoopIssue, state: LoopState) { return issueBadge(issue, state); }
