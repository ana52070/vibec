import type { ReactNode } from 'react';
import type { BadgeStatus, StatusTone } from './status';
export { issueBadge, prBadge } from './status';
export default function StatusBadge({ status, tone = status?.tone ?? 'muted', children, cancelled = status?.cancelled }: { status?: BadgeStatus; tone?: StatusTone; children?: ReactNode; cancelled?: boolean }) {
  return <span className={`ui-status tone-${tone}${cancelled ? ' is-cancelled' : ''}`}><i aria-hidden="true" />{children ?? status?.text}</span>;
}
