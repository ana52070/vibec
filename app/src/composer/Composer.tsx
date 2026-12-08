import { useEffect, useRef, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { api, type LoopState, type ProjectView } from '../api';
import { useSettings } from '../settings';
import { defaultPromptIssues } from '../loop/pageModel';
import Counter from '../ui/Counter';
import Icon from '../ui/Icon';
import { useComposer } from './ComposerContext';
import { promptOptions } from './model';
import './composer.css';

export default function Composer({ state, project, active=true }: { state: LoopState | null; project?:ProjectView; active?:boolean }) {
  const c = useComposer(), settings = useSettings();
  const [extra, setExtra] = useState(''), [busy, setBusy] = useState(false), [message, setMessage] = useState('');
  const [preview, setPreview] = useState<string | null>(null), [view, setView] = useState<'visual' | 'raw'>('visual');
  const dialog = useRef<HTMLDialogElement>(null), pending = useRef(false);
  const textarea = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const el = textarea.current;
    if (el) { el.style.height = 'auto'; el.style.height = `${Math.min(120, el.scrollHeight)}px`; }
  }, [extra, c.expanded]);
  useEffect(() => {
    const append = (e: Event) => { setExtra(old => [old, String((e as CustomEvent).detail)].filter(Boolean).join('\n\n')); c.setExpanded(true); };
    window.addEventListener('vibec:composer-extra', append); return () => window.removeEventListener('vibec:composer-extra', append);
  }, [c.setExpanded]);
  const ready = !!state?.isRepo && !!state.mainHead;
  const disabledReason = !state ? '正在读取 Git 状态…' : !state.isRepo ? '初始化 Git 后即可生成提示词' : !state.mainHead ? '创建初始提交后即可生成提示词' : '';
  const suggestions = state ? defaultPromptIssues(state.issues, state.uats).filter(id => !c.items.some(i => i.kind === 'issue' && i.id === id)) : [];
  const options = promptOptions(c.items, extra, settings['prompt.extra']);
  async function generate(copy: boolean) {
    if (!ready || pending.current) return;
    pending.current = true; setBusy(true); setMessage('');
    try {
      const text = await api.loopPrompt(options);
      c.record(project?.root ?? "",text);
      if (copy) { await navigator.clipboard.writeText(text); setMessage('提示词已复制'); }
      else { setPreview(text); }
    } catch (e) { setMessage(`生成或复制失败：${String(e)}`); }
    finally { pending.current = false; setBusy(false); }
  }
  const action = useRef(generate); action.current = generate;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (active && (e.ctrlKey || e.metaKey) && e.key === 'Enter' && !e.isComposing && !document.querySelector('dialog[open]')) { e.preventDefault(); void action.current(true); }
    };
    window.addEventListener('keydown', key); return () => window.removeEventListener('keydown', key);
  }, [active]);
  useEffect(() => { if (!message) return; const timer = setTimeout(() => setMessage(''), 6000); return () => clearTimeout(timer); }, [message]);
  useEffect(() => { if (preview !== null) dialog.current?.showModal(); }, [preview]);
  const close = () => { dialog.current?.close(); setPreview(null); };
  useEffect(()=>{
    const show=(e:Event)=>setPreview(String((e as CustomEvent).detail));
    window.addEventListener('vibec:composer-preview',show);
    return ()=>window.removeEventListener('vibec:composer-preview',show);
  },[]);
  return <div className="ai-task-page">
    {message && <div className="composer-toast" role="status">{message}</div>}
    <section className="ai-task-content" aria-label="AI 任务">
      <div className="composer-bar">
        <div><h1>AI 任务</h1><p className="composer-hint">整理本轮任务与上下文，生成给 AI 的提示词。</p></div>
        <button className="btn-primary" disabled={!ready || busy} title={disabledReason || 'Ctrl+Enter 生成并复制'} onClick={() => void generate(true)}>{busy ? '正在生成…' : '生成并复制'}</button>
      </div>
      {<div className="composer-body" id="composer-body">
        <h2>已加入的任务 <Counter value={c.items.length}/></h2><div className="composer-items">{c.items.map(i => <span className="composer-chip" key={`${i.kind}:${i.id}`} title={i.label}><Icon name={i.kind === 'issue' ? 'loop' : i.kind === 'comment' ? 'prompt' : i.kind === 'function' ? 'canvas' : 'file'} /><span>{i.label}</span><button className="btn-ghost" aria-label={`移除 ${i.label}`} title={`移除 ${i.label}`} onClick={() => c.remove(i.kind, i.id)}>×</button></span>)}{!c.items.length && <span className="composer-hint">从 issue、评论或代码中加入上下文</span>}</div>
        <h2>建议加入</h2>{ready && suggestions.length > 0 && <div className="composer-suggestions"><span>待处理需求 <Counter value={suggestions.length} /></span><button className="btn-ghost" onClick={() => suggestions.forEach(id => { const issue = state!.issues.find(i => i.id === id)!; c.add({ kind: 'issue', id, label: `#${id} ${issue.title}`, payload: {} }); })}><Icon name="add" /> 加入待处理 issue</button></div>}
        <div className="composer-suggestions"><span>补写白话说明</span><button onClick={()=>c.add({kind:'annot',id:'all-missing',label:'整个工程缺说明的函数',payload:{allMissing:true}})}>整个工程缺说明的函数</button><button onClick={()=>c.add({kind:'annot',id:'stale',label:'过期的函数',payload:{stale:true}})}>过期的函数</button></div>
        <section className="ai-draft-summary"><h2>画布草稿与自由卡片</h2>{state?.drafts?.length ? <ul>{state.drafts.map(d=><li key={d.id}><strong>{d.name || d.fnId || ({modify:'修改步骤',add:'新增步骤',delete:'删除步骤',move:'调整顺序',new_fn:'新增函数',new_thread:'新增线程',new_var:'新增变量',del_var:'删除变量',add_call:'新增调用',free_card:'自由卡片',free_link:'自由连线'}[d.kind])}</strong><span>{d.text || d.after || d.before || (d.from&&d.to?`${d.from} → ${d.to}`:'')}</span></li>)}</ul> : <p className="composer-hint">暂无画布草稿</p>}{project?.layout.stickies?.map(d=><p key={d.id}>{d.text}</p>)}<p className="composer-hint">生成时自动读取当前工程的画布草稿。</p></section>
        <label className="composer-extra">附加要求<textarea ref={textarea} rows={2} value={extra} disabled={!ready} placeholder="这轮希望 AI 注意什么？" onChange={e => setExtra(e.target.value)} /></label>
        <div className="composer-actions"><button className="btn-primary" disabled={!ready || busy} onClick={() => void generate(true)}>{busy?'正在生成…':'生成并复制'}</button><span className="composer-hint">{disabledReason || 'Ctrl+Enter 生成并复制'}</span>{!ready && state && <button className="btn-ghost" onClick={() => window.dispatchEvent(new Event('vibec:open-loop'))}>前往 Git 初始化</button>}<button className="btn-ghost" disabled={!ready || busy} onClick={() => void generate(false)}>预览</button></div>
      </div>}

    </section>
    {preview !== null && <dialog ref={dialog} className="composer-preview" aria-labelledby="composer-preview-title" onCancel={e => { e.preventDefault(); close(); }} onClick={e => { if (e.target === e.currentTarget) close(); }}>
      <header><div><h2 id="composer-preview-title">提示词预览</h2><span className="composer-hint">{c.items.length} 项上下文 · 完整生成结果</span></div><button className="btn-ghost" onClick={close}>关闭</button></header>
      <div className="composer-preview-tabs" role="tablist" aria-label="预览格式">{(['visual', 'raw'] as const).map(v => <button key={v} role="tab" aria-selected={view === v} className={view === v ? 'btn-secondary' : 'btn-ghost'} onClick={() => setView(v)}>{v === 'visual' ? '可视化' : '原文'}</button>)}</div>
      <div className="composer-preview-content" role="tabpanel">{view === 'raw' ? <pre>{preview}</pre> : <ReactMarkdown remarkPlugins={[remarkGfm]}>{preview}</ReactMarkdown>}</div>
      <footer><button className="btn-primary" onClick={() => void navigator.clipboard.writeText(preview).then(() => setMessage('提示词已复制'), e => setMessage(`复制失败：${String(e)}`))}>复制提示词</button></footer>
    </dialog>}
  </div>;
}
