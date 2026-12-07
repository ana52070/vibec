import { useState } from 'react';
import StatusBadge, { prBadge } from '../ui/StatusBadge';
import type { FunctionPr } from './progress';

export default function PrBadges({ prs }: { prs?: FunctionPr[] }) {
  const [expanded, setExpanded] = useState(false);
  if (!prs?.length) return null;
  return <div className="canvas-prs nodrag nopan" onClick={e => e.stopPropagation()} onDoubleClick={e => e.stopPropagation()} onPointerDown={e => e.stopPropagation()}>
    {(expanded ? prs : prs.slice(0, 1)).map(pr => <button key={pr.id} className="canvas-pr" title={`${pr.title}\n#${pr.issueId} ${pr.issueTitle ?? ''} · ${prBadge(pr).text}`} onClick={() => window.dispatchEvent(new CustomEvent('vibec:open-pr', { detail: pr.id }))}>
      <StatusBadge status={prBadge(pr)}>PR {pr.id}</StatusBadge>
    </button>)}
    {prs.length > 1 && <button className="canvas-pr-more" aria-expanded={expanded} title={prs.slice(1).map(pr => `PR ${pr.id} · ${pr.title}`).join('\n')} onClick={() => setExpanded(v => !v)}>{expanded ? '收起' : `+${prs.length - 1}`}</button>}
  </div>;
}
