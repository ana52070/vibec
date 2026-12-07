import { useEffect, useRef, type ReactNode } from 'react';
import { AiBadge } from '../SourceBadge';

export function AiBlock({
  children,
  label = 'AI 说法',
  title = 'AI 编写的说明',
}: {
  children: ReactNode;
  label?: string;
  title?: string;
}) {
  return (
    <div className="lp-ai">
      <div className="lp-ai-head">
        <AiBadge label={label} title={title} />
      </div>
      <div className="lp-ai-body">{children}</div>
    </div>
  );
}

export function PrStatus({ status, blocked = false }: { status: string; blocked?: boolean }) {
  const tone = status === 'merged' ? 'is-green' : blocked || status === 'changes_requested' ? 'is-red' : 'is-accent';
  const label = status === 'merged' ? '已合并' : blocked ? '被阻塞' : status === 'changes_requested' ? '已打回' : '待审';
  return <span className={`lp-status ${tone}`}>{label}</span>;
}

export function Empty({ children, hint }: { children: ReactNode; hint?: ReactNode }) {
  return (
    <div className="lp-empty-box">
      <p className="lp-empty-title">{children}</p>
      {hint ? <p className="lp-empty-hint">{hint}</p> : null}
    </div>
  );
}

export const shortSha = (s?: string | null) => s?.slice(0, 7) || '—';
export const timeText = (s?: number) => (s ? new Date(s * 1000).toLocaleString('zh-CN', { hour12: false }) : '—');

export function Modal({
  title,
  children,
  onClose,
  wide = false,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  wide?: boolean;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={`lp-modal ${wide ? 'lp-modal-wide' : ''}`}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div className="lp-section-head">
        <h2>{title}</h2>
        <button type="button" className="lp-modal-close" onClick={onClose} aria-label="关闭">
          关闭
        </button>
      </div>
      {children}
    </dialog>
  );
}
