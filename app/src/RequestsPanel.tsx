import { useEffect, useRef, useState } from 'react';
import { buildLoopPrompt, loopItems, type LoopInput } from './loopPrompt';
import PromptPreview from './PromptPreview';
import type { ProjectView } from './api';
import { activeRequest, requestLabels, verifyRequest, type Request, type RequestPatch } from './requests';
import { RequestVerifyBadge } from './SourceBadge';

interface Props {
  requests: Request[];
  project: ProjectView;
  copied: boolean;
  input: LoopInput;
  onExcluded: (ids: string[]) => void;
  onPrepare: () => Promise<ReturnType<typeof buildLoopPrompt>>;
  onCopy: (preview?: ReturnType<typeof buildLoopPrompt>) => Promise<void>;
  onSelect: (id: string) => void;
  onEdit: (r: Request) => void;
  onPatch: (patches: RequestPatch[]) => Promise<void>;
}
function TextEdit({ request, onPatch, onDirty }: { request: Request; onPatch: Props['onPatch']; onDirty: (dirty: boolean) => void }) {
  const [text, setText] = useState(request.text);
  return <textarea aria-label="变更说明" value={text} disabled={!activeRequest(request)} onChange={e => { setText(e.target.value); onDirty(e.target.value !== request.text); }} onBlur={() => {
    if (text !== request.text && (text.trim() || request.kind === 'link')) void onPatch([{ id: request.id, text: text.trim(), status: 'draft' }]).then(() => onDirty(false));
    else { setText(request.text); onDirty(false); }
  }} />;
}

export default function RequestsPanel({ requests, project, copied, input, onExcluded, onPrepare, onCopy, onSelect, onEdit, onPatch }: Props) {
  const [preview, setPreview] = useState<ReturnType<typeof buildLoopPrompt> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const run = async (task: () => Promise<void>) => { setBusy(true); setError(''); try { await task(); } catch (e) { setError(String(e)); } finally { setBusy(false); } };
  const items = loopItems(input);
  const selected = buildLoopPrompt(input);
  const toggle = (id: string) => onExcluded(input.excluded?.includes(id) ? input.excluded.filter(x => x !== id) : [...(input.excluded ?? []), id]);
  const [dirty, setDirty] = useState<Set<string>>(new Set());
  const visible = requests.filter(r => r.status !== 'dropped');
  const checks = new Map(visible.map(r => [r.id, verifyRequest(r, project, requests)]));
  const doneItems = visible.filter(r => r.status === 'done');
  const doneMismatchCount = doneItems.filter(r => checks.get(r.id)?.state === 'mismatch').length;
  const [doneOpen, setDoneOpen] = useState(() => doneMismatchCount > 0);
  const prevMismatch = useRef(doneMismatchCount);
  useEffect(() => {
    if (doneMismatchCount > prevMismatch.current) setDoneOpen(true);
    prevMismatch.current = doneMismatchCount;
  }, [doneMismatchCount]);
  const group = (status: Request['status']) => visible.filter(r => r.status === status).map(r => {
    const target = project.functions.find(f => f.id === r.target);
    const check = checks.get(r.id) ?? null;
    return <article key={r.id} className={`request-item ${check ? `request-verify-${check.state}` : ''}`}>
      <div className="request-heading">{r.status === 'draft' && <input type="checkbox" aria-label={`本次发送 ${r.text}`} checked={!input.excluded?.includes(`request:${r.id}`)} onChange={() => toggle(`request:${r.id}`)} />}<span className="request-tag">{requestLabels[r.kind]}</span>
        <button className="request-target" onClick={() => onSelect(r.target || r.id)}>{target?.qual || r.name || r.target || (r.kind === 'question' ? '工程提问' : '未命名草稿')}</button>
      </div>
      <TextEdit key={r.id + r.text} request={r} onPatch={onPatch} onDirty={value => setDirty(old => { const next = new Set(old); if (value) next.add(r.id); else next.delete(r.id); return next; })} />
      {r.kind === 'link' && <div className="small dim">{r.linkKind === 'call' ? '调用' : '通知或传数据'} → {project.functions.find(f => f.id === r.to)?.qual || requests.find(x => x.id === r.to)?.name || r.to}</div>}
      {r.new && <div className="small">新规格：{r.new.summary}<ol>{r.new.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></div>}
      {r.file && <div className="small dim">{r.file}{r.line && `:${r.line[0]}-${r.line[1]}`}</div>}
      {r.quote && <details><summary>选中源码</summary><pre className="request-quote">{r.quote}</pre></details>}
      {r.doneNote && <div className={r.kind === 'question' ? 'request-answer' : 'small dim'}>{r.kind === 'question' ? '答案：' : '完成说明：'}{r.doneNote}</div>}
      <RequestVerifyBadge request={r} result={check} />
      <div className="request-actions">
        {activeRequest(r) && <><button onClick={() => onEdit(r)}>编辑</button><button onClick={() => void onPatch([{ id: r.id, status: 'done', doneNote: '用户标记完成' }])}>标为完成</button></>}
        <button onClick={() => void onPatch([{ id: r.id, status: 'dropped' }])}>删除</button>
      </div>
    </article>;
  });
  return <div className="requests-panel">
    <div className="requests-top"><h3>变更单</h3><button disabled={busy || !selected.items.length && !dirty.size} onClick={() => void run(async () => setPreview(await onPrepare()))}>预览</button><button className="requests-copy" disabled={busy || !selected.items.length && !dirty.size} onClick={() => void run(() => onCopy())}>{copied ? '已复制 ✓' : '复制提示词'}</button></div>
    {error && <p role="alert">{error}</p>}
    <div className="requests-list">
      {!items.length && <p className="dim">右键卡片、画布空白或编辑器选区提出需求。</p>}
      <p className="small dim">本次已选 {selected.items.length} 项 / 待发送 {items.length} 项</p>
      {['⚠ 问题回答', '补写白话说明', '笔记'].map(title => {
        const list = items.filter(item => item.group === title);
        return !!list.length && <section key={title}><h4>{title} · {list.length}</h4>{list.map(item => <article className="request-item" key={item.id}><label className="loop-choice"><input type="checkbox" checked={!input.excluded?.includes(item.id)} onChange={() => toggle(item.id)} /><span>{item.name && <code>{item.name}</code>} {item.summary}</span></label>{item.target && <button onClick={() => onSelect(item.target!)}>跳转卡片</button>}</article>)}</section>;
      })}
      {['修改', '新增', '关系', '规格', '提问'].map(title => {
        const ids = items.filter(item => item.group === title).map(item => item.id.slice('request:'.length));
        return !!ids.length && <section key={title}><h4>{title} · {ids.length}</h4>{group('draft').filter(element => ids.includes(String(element.key)))}</section>;
      })}
      <h4>已发送 · {visible.filter(r => r.status === 'sent').length}</h4>{group('sent')}
      <details open={doneOpen} onToggle={e => setDoneOpen(e.currentTarget.open)}><summary>已完成 · {doneItems.length}{doneMismatchCount > 0 && <span className="rv-summary-warn">✗ {doneMismatchCount} 项未核实</span>}</summary>{group('done')}</details>
    </div>
    {preview && <PromptPreview result={preview} copied={copied} busy={busy} onClose={() => setPreview(null)} onCopy={() => void run(() => onCopy(preview))} />}
  </div>;
}

export function RequestEditor({ request, project, onClose, onSave }: { request: Request; project: ProjectView; onClose: () => void; onSave: (r: Request) => Promise<void> }) {
  const [r, setR] = useState(request);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const change = (patch: Partial<Request>) => setR(v => ({ ...v, ...patch }));
  const draft = r.kind === 'new_fn' || r.kind === 'new_thread';
  return <div className="request-modal-backdrop" onMouseDown={e => { if (e.target === e.currentTarget && !busy) onClose(); }}>
    <form className="request-editor" role="dialog" aria-modal="true" aria-label={requestLabels[r.kind]} onSubmit={async e => {
      e.preventDefault(); setBusy(true); setError('');
      try { await onSave({ ...r, text: r.text.trim(), status: 'draft' }); onClose(); }
      catch (e) { setError(String(e)); } finally { setBusy(false); }
    }}>
      <h3>{requestLabels[r.kind]}</h3>
      {r.target && <div className="small dim">{project.functions.find(f => f.id === r.target)?.qual || r.target}</div>}
      {draft && <label>{r.kind === 'new_thread' ? '线程名' : '函数名（可选）'}<input autoFocus required={r.kind === 'new_thread'} value={r.name ?? ''} onChange={e => change({ name: e.target.value })} /></label>}
      {r.file && <p className="small dim">{r.file}{r.line && `:${r.line[0]}-${r.line[1]}`}</p>}
      {r.quote && <pre className="request-quote">{r.quote}</pre>}
      <label>{r.kind === 'link' ? '说明（可选）' : r.kind === 'question' ? '你的问题' : '要做什么'}<textarea autoFocus={!draft} required={r.kind !== 'link'} value={r.text} onChange={e => change({ text: e.target.value })} /></label>
      {r.kind === 'new_fn' && <label>所在线程<select value={r.lane ?? ''} onChange={e => change({ lane: e.target.value || null })}><option value="">由 AI 选择</option>{project.threadMap.roots.map(id => <option key={id} value={id}>{project.functions.find(f => f.id === id)?.qual || id}</option>)}</select></label>}
      {r.kind === 'new_thread' && <label>由谁启动<select value={r.parent ?? ''} onChange={e => change({ parent: e.target.value || null })}><option value="">由 AI 选择</option>{project.functions.filter(f => !f.library).map(f => <option key={f.id} value={f.id}>{f.qual}</option>)}</select></label>}
      {r.kind === 'link' && <label>关系类型<select value={r.linkKind ?? 'call'} onChange={e => change({ linkKind: e.target.value as 'call' | 'notify' })}><option value="call">调用</option><option value="notify">通知或传数据</option></select></label>}
      {r.kind === 'spec' && <>
        <div className="request-old"><strong>原说明</strong><p>{r.old?.summary || '尚无说明'}</p><ol>{r.old?.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></div>
        <label>新说明<input required value={r.new?.summary ?? ''} onChange={e => change({ new: { summary: e.target.value, steps: r.new?.steps ?? [] } })} /></label>
        <label>新步骤（每行一步，可增删）<textarea aria-label="新步骤" value={r.new?.steps.join('\n') ?? ''} onChange={e => change({ new: { summary: r.new?.summary ?? '', steps: e.target.value.split('\n') } })} /></label>
      </>}
      {error && <p role="alert">{error}</p>}
      <div className="request-actions"><button type="button" disabled={busy} onClick={onClose}>取消</button><button type="submit" disabled={busy}>{busy ? '保存中…' : '保存变更'}</button></div>
    </form>
  </div>;
}
