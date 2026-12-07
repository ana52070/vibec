import { useEffect, useRef, useState } from 'react';
import type { LoopAction, LoopState } from '../api';
export default function NewIssue({ initial, nextId, act, onClose, onCreated, error }: { initial: { title?: string; body?: string }; error?: string | null; nextId: number; act: (a: LoopAction) => Promise<LoopState | null>; onClose: () => void; onCreated: (id: number) => void }) {
  const [title, setTitle] = useState(initial.title ?? ''), [body, setBody] = useState(initial.body ?? ''), [slug, setSlug] = useState<string | null>(null), [busy, setBusy] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const autoSlug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 48) || 'issue';
  const effectiveSlug = slug ?? autoSlug;
  useEffect(() => { const previous = document.activeElement as HTMLElement; field.current?.focus(); return () => previous?.focus(); }, []);
  return <div className="loop-backdrop" onMouseDown={e => { if (e.target === e.currentTarget && !busy) onClose(); }} onKeyDown={e => {
    if (e.key === 'Escape' && !busy) { e.stopPropagation(); onClose(); }
    if (e.key === 'Tab') { const fields = [...e.currentTarget.querySelectorAll<HTMLElement>('input,textarea,button:not(:disabled)')]; const index = fields.indexOf(document.activeElement as HTMLElement); if ((e.shiftKey && index === 0) || (!e.shiftKey && index === fields.length - 1)) { e.preventDefault(); fields[e.shiftKey ? fields.length - 1 : 0]?.focus(); } }
  }}><form className="loop-dialog" role="dialog" aria-modal="true" aria-labelledby="loop-new-title" onSubmit={async e => {
    e.preventDefault(); if (busy || !title.trim()) return; setBusy(true);
    const next = await act({ type: 'create_issue', title: title.trim(), body: body.trim(), slug: effectiveSlug || undefined });
    setBusy(false); if (next) { const created = next.issues.find(i => i.id === nextId) ?? next.issues.at(-1); if (created) onCreated(created.id); onClose(); }
  }}><h2 id="loop-new-title">新建 issue</h2>{error && <p className="loop-bad" role="alert">{error}</p>}<label>标题 <span className="loop-muted">必填</span><input ref={field} required value={title} onChange={e => setTitle(e.target.value)} placeholder="这次要完成什么？" /></label><label>说明<textarea value={body} onChange={e => setBody(e.target.value)} placeholder="做到什么算完" rows={5} /></label><label>分支短述 <span className="loop-muted">可选</span><input value={effectiveSlug} onChange={e => setSlug(e.target.value.toLowerCase().replace(/[^a-z0-9-]/g, ''))} pattern="[a-z0-9]+(-[a-z0-9]+)*" /></label><div className="loop-muted loop-branch">feat/{nextId}-{effectiveSlug}</div><div className="loop-dialog-actions"><button type="button" disabled={busy} onClick={onClose}>取消</button><button className="loop-primary" disabled={busy || !title.trim()}>{busy ? '正在创建…' : '创建 issue'}</button></div></form></div>;
}
