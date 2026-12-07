import { useEffect, useRef, useState } from 'react';
import { api, type LoopAction, type LoopState } from '../api';
import { autoSlug } from '../aiModel';
export default function NewIssue({ initial, nextId, act, onClose, onCreated, error }: { initial: { title?: string; body?: string }; error?: string | null; nextId: number; act: (a: LoopAction) => Promise<LoopState | null>; onClose: () => void; onCreated: (id: number) => void }) {
  const [title, setTitle] = useState(initial.title ?? ''), [body, setBody] = useState(initial.body ?? ''), [slug, setSlug] = useState<string | null>(null), [busy, setBusy] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const effectiveSlug = slug ?? autoSlug(title);
  const [configured, setConfigured] = useState(false), [aiBusy, setAiBusy] = useState(false), [aiError, setAiError] = useState(''), [candidates, setCandidates] = useState<string[]>([]);
  const revision = useRef(0), alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    const refresh = () => { api.aiConfig().then(c => { if (alive.current) { setConfigured(Boolean(c.model.trim() && c.baseUrl.trim())); setAiError(''); } }).catch(e => { if (alive.current) { setConfigured(false); setAiError(String(e)); } }); };
    refresh(); window.addEventListener('focus', refresh);
    return () => { alive.current = false; window.removeEventListener('focus', refresh); };
  }, []);
  const suggest = async () => {
    if (aiBusy || busy || !configured || !title.trim()) return;
    const current = revision.current;
    setAiBusy(true); setAiError(''); setCandidates([]);
    try {
      const values = await api.aiSlugs(title.trim(), body.trim());
      if (alive.current && current === revision.current) { setCandidates(values); setSlug(values[0]); }
    } catch (e) { if (alive.current) setAiError(String(e)); }
    finally { if (alive.current) setAiBusy(false); }
  };
  useEffect(() => { const previous = document.activeElement as HTMLElement; field.current?.focus(); return () => previous?.focus(); }, []);
  return <div className="loop-backdrop" onMouseDown={e => { if (e.target === e.currentTarget && !busy) onClose(); }} onKeyDown={e => {
    if (e.key === 'Escape' && !busy) { e.stopPropagation(); onClose(); }
    if (e.key === 'Tab') { const fields = [...e.currentTarget.querySelectorAll<HTMLElement>('input,textarea,button:not(:disabled)')]; const index = fields.indexOf(document.activeElement as HTMLElement); if ((e.shiftKey && index === 0) || (!e.shiftKey && index === fields.length - 1)) { e.preventDefault(); fields[e.shiftKey ? fields.length - 1 : 0]?.focus(); } }
  }}><form className="loop-dialog" role="dialog" aria-modal="true" aria-labelledby="loop-new-title" onSubmit={async e => {
    e.preventDefault(); if (busy || !title.trim()) return; setBusy(true);
    const next = await act({ type: 'create_issue', title: title.trim(), body: body.trim(), slug: effectiveSlug || undefined });
    setBusy(false); if (next) { const created = next.issues.find(i => i.id === nextId) ?? next.issues.at(-1); if (created) onCreated(created.id); onClose(); }
  }}><h2 id="loop-new-title">新建 issue</h2>{error && <p className="loop-bad" role="alert">{error}</p>}<label>标题 <span className="loop-muted">必填</span><input ref={field} required value={title} onChange={e => { setTitle(e.target.value); revision.current++; setCandidates([]); }} placeholder="这次要完成什么？" /></label><label>说明<textarea value={body} onChange={e => { setBody(e.target.value); revision.current++; setCandidates([]); }} placeholder="做到什么算完" rows={5} /></label><div className="loop-slug-heading"><label htmlFor="loop-new-slug">分支短述 <span className="loop-muted">可选</span></label><button type="button" disabled={!configured || !title.trim() || aiBusy || busy} title={!configured ? '请先在设置 → AI 模型中配置' : !title.trim() ? '请先填写标题' : '根据标题和说明生成 3 个英文短述'} onClick={() => void suggest()}>{aiBusy ? '起名中…' : 'AI 起名'}</button></div><input id="loop-new-slug" aria-label="分支短述" value={effectiveSlug} onChange={e => { revision.current++; setSlug(e.target.value.toLowerCase().replace(/[^a-z0-9-]/g, '')); }} placeholder="可留空，或点 AI 起名" pattern="[a-z0-9]+(-[a-z0-9]+)*" />
  {candidates.length > 0 && <div className="loop-slug-candidates" aria-label="AI 短述候选">{candidates.map(value => <button type="button" key={value} aria-pressed={effectiveSlug === value} onClick={() => { revision.current++; setSlug(value); }}>{value}</button>)}</div>}
  {aiError && <p className="loop-bad" role="alert">{aiError}</p>}<div className="loop-muted loop-branch">{effectiveSlug ? `feat/${nextId}-${effectiveSlug}` : `feat/${nextId}-…（创建时自动生成）`}</div><div className="loop-dialog-actions"><button type="button" disabled={busy} onClick={onClose}>取消</button><button className="loop-primary" disabled={busy || !title.trim()}>{busy ? '正在创建…' : '创建 issue'}</button></div></form></div>;
}
