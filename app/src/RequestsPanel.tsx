import { useState } from 'react';
import type { ProjectView } from './api';
import { activeRequest, possiblyHandled, requestLabels, type Request, type RequestPatch } from './requests';

interface Props {
  requests: Request[];
  project: ProjectView;
  copied: boolean;
  onCopy: () => void;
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

export default function RequestsPanel({ requests, project, copied, onCopy, onSelect, onEdit, onPatch }: Props) {
  const [dirty, setDirty] = useState<Set<string>>(new Set());
  const visible = requests.filter(r => r.status !== 'dropped');
  const group = (status: Request['status']) => visible.filter(r => r.status === status).map(r => {
    const target = project.functions.find(f => f.id === r.target);
    const hint = possiblyHandled(r, project);
    return <article key={r.id} className={`request-item ${hint ? 'request-handled' : ''}`}>
      <div className="request-heading"><span className="request-tag">{requestLabels[r.kind]}</span>
        <button className="request-target" onClick={() => onSelect(r.target || r.id)}>{target?.qual || r.name || r.target || '未命名草稿'}</button>
      </div>
      <TextEdit key={r.id + r.text} request={r} onPatch={onPatch} onDirty={value => setDirty(old => { const next = new Set(old); if (value) next.add(r.id); else next.delete(r.id); return next; })} />
      {r.kind === 'link' && <div className="small dim">{r.linkKind === 'call' ? '调用' : '通知或传数据'} → {project.functions.find(f => f.id === r.to)?.qual || requests.find(x => x.id === r.to)?.name || r.to}</div>}
      {r.new && <div className="small">新规格：{r.new.summary}<ol>{r.new.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></div>}
      {r.doneNote && <div className="small dim">完成说明：{r.doneNote}</div>}
      {hint && <div className="request-hint">可能已处理</div>}
      <div className="request-actions">
        {activeRequest(r) && <><button onClick={() => onEdit(r)}>编辑</button><button onClick={() => void onPatch([{ id: r.id, status: 'done', doneNote: '用户标记完成' }])}>标为完成</button></>}
        <button onClick={() => void onPatch([{ id: r.id, status: 'dropped' }])}>删除</button>
      </div>
    </article>;
  });
  return <div className="requests-panel">
    <div className="requests-top"><h3>变更单</h3><button className="requests-copy" disabled={!visible.some(r => r.status === 'draft') && !dirty.size} onClick={onCopy}>{copied ? '已复制 ✓' : '复制变更提示词'}</button></div>
    <div className="requests-list">
      {!visible.length && <p className="dim">右键卡片或画布空白处提出需求，也可从卡片连接点拖线规划新关系。</p>}
      <h4>待发送 · {visible.filter(r => r.status === 'draft').length}</h4>{group('draft')}
      <h4>已发送 · {visible.filter(r => r.status === 'sent').length}</h4>{group('sent')}
      <details><summary>已完成 · {visible.filter(r => r.status === 'done').length}</summary>{group('done')}</details>
    </div>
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
      <label>{r.kind === 'link' ? '说明（可选）' : '要做什么'}<textarea autoFocus={!draft} required={r.kind !== 'link'} value={r.text} onChange={e => change({ text: e.target.value })} /></label>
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
