import { useEffect, useRef, useState } from 'react';
import { api, type LoopState } from '../api';
import { defaultPromptIssues } from './pageModel';
import { Empty } from './PageParts';
import './pages.css';

type Props = { state: LoopState; open: boolean; onClose: () => void; preselectIssueIds?: number[] };
export default function PromptDrawer(p: Props) { return p.open ? <Drawer {...p} /> : null; }
function Drawer({ state, onClose, preselectIssueIds }: Props) {
  // 默认勾选“需要 AI 动手”的 issue，再加上用户当前选中且仍未关闭的 issue
  const [issues, setIssues] = useState(() => { const open = new Set(state.issues.filter(i => i.status !== 'closed' && i.status !== 'cancelled').map(i => i.id)); return [...new Set([...defaultPromptIssues(state.issues, state.uats), ...(preselectIssueIds ?? []).filter(id => open.has(id))])]; });
  const [comments, setComments] = useState(() => state.prs.filter(pr => pr.comments.some(c => !c.resolved)).map(pr => pr.id));
  const [extra, setExtra] = useState(''), [view, setView] = useState<'visual' | 'raw'>('visual');
  const [preview, setPreview] = useState<{ key: string; text: string } | null>(null);
  const [error, setError] = useState(''), [copied, setCopied] = useState(false), [copying, setCopying] = useState(false), [retry, setRetry] = useState(0);
  const dialog = useRef<HTMLDialogElement>(null);
  const openIssues = state.issues.filter(i => i.status !== 'closed' && i.status !== 'cancelled');
  const commentPrs = state.prs.filter(pr => pr.comments.some(c => !c.resolved));
  const chosenIssues = issues.filter(id => openIssues.some(i => i.id === id));
  const chosenComments = comments.filter(id => commentPrs.some(pr => pr.id === id));
  const options = { issues: chosenIssues, comments: chosenComments, extra };
  // 服务端内容变化也触发重新生成；请求响应必须与当前选择及状态同时一致。
  const requestKey = JSON.stringify({ options, data: [state.issues, state.prs, state.uats, state.userSteps] });
  const currentKey = useRef(requestKey); currentKey.current = requestKey;
  useEffect(() => { const d = dialog.current; d?.showModal(); return () => d?.close(); }, []);
  useEffect(() => {
    let live = true; setCopied(false); setError('');
    const timer = window.setTimeout(() => {
      api.loopPrompt(options).then(text => { if (live) setPreview({ key: requestKey, text }); }, e => { if (live) setError(String(e)); });
    }, 250);
    return () => { live = false; window.clearTimeout(timer); };
  }, [requestKey, retry]);
  const ready = preview?.key === requestKey && !error;
  const toggleIssue = (id: number) => setIssues(ids => ids.includes(id) ? ids.filter(x => x !== id) : [...ids, id]);
  const toggleComment = (id: string) => setComments(ids => ids.includes(id) ? ids.filter(x => x !== id) : [...ids, id]);
  const failures = state.uats.filter(u => chosenIssues.includes(u.issueId) && u.report?.verdict === 'fail');
  async function copy() {
    if (!ready || !preview || copying) return;
    const key = requestKey; setCopying(true); setError('');
    try { await navigator.clipboard.writeText(preview.text); if (currentKey.current === key) setCopied(true); }
    catch { setError('无法访问剪贴板，请切换原文并手动复制。'); }
    finally { setCopying(false); }
  }
  return <dialog ref={dialog} className="lp-prompt" aria-label="提示词生成器" onCancel={e => { e.preventDefault(); onClose(); }}>
    <header className="lp-drawer-head"><div className="lp-section-head"><h1>提示词生成器</h1><button onClick={onClose}>关闭</button></div><p className="lp-muted">把这轮要做的事一起交给 AI</p></header>
    <div className="lp-drawer-body"><section className="lp-prompt-section"><h2><span className="lp-index">01</span> 未解决的 issue</h2>{!openIssues.length && <Empty>没有未解决的 issue</Empty>}{openIssues.map(i => <label className="lp-check-row" key={i.id}><input type="checkbox" checked={chosenIssues.includes(i.id)} onChange={() => toggleIssue(i.id)}/><span>#{i.id} {i.title}<small>{i.status === 'awaiting_sync' ? '待同步主干' : i.status === 'awaiting_uat' ? (i.needsTutorial ? '待写教程' : '待验收') : '等 AI 交活 / 有打回'}</small></span></label>)}</section>
      <section className="lp-prompt-section"><h2><span className="lp-index">02</span> 未处理评论</h2>{!commentPrs.length && <Empty>没有未处理评论</Empty>}{commentPrs.map(pr => <div key={pr.id}><label className="lp-check-row"><input type="checkbox" checked={chosenComments.includes(pr.id)} onChange={() => toggleComment(pr.id)}/><span>PR {pr.id} · {pr.title}<small>{pr.comments.filter(c => !c.resolved).length} 条未处理</small></span></label></div>)}</section>
      <section className="lp-prompt-section"><h2><span className="lp-index">03</span> UAT 不过的报告</h2><p className="lp-muted">随所选 issue 自动带入</p>{!failures.length ? <Empty>所选 issue 没有验收不过的报告</Empty> : failures.map(u => <label className="lp-check-row" key={u.issueId}><input type="checkbox" checked disabled/><span>#{u.issueId} 验收不过<small>{u.report?.steps.filter(s => s.ok === false).length} 步不对 · 含实际现象与图片</small></span></label>)}</section>
      <label className="lp-extra">附加话<textarea value={extra} onChange={e => setExtra(e.target.value)} placeholder="这轮还想让 AI 注意什么…"/></label>
      <section className="lp-prompt-section"><div className="lp-section-head"><h2>预览</h2><div className="lp-segments" role="tablist" aria-label="提示词预览"><button role="tab" aria-selected={view === 'visual'} className={view === 'visual' ? 'is-selected' : ''} onClick={() => setView('visual')}>可视化</button><button role="tab" aria-selected={view === 'raw'} className={view === 'raw' ? 'is-selected' : ''} onClick={() => setView('raw')}>原文</button></div></div>
        {error && <div role="alert" className="lp-notice is-red">{error}<button onClick={() => setRetry(x => x + 1)}>重试</button></div>}
        {view === 'raw' ? <pre className="lp-prompt-raw" role="tabpanel">{ready ? preview?.text : error ? '生成失败，请重试' : '正在生成提示词…'}</pre> : <div className="lp-visual-preview" role="tabpanel"><div><h3>处理 issue</h3>{openIssues.filter(i => chosenIssues.includes(i.id)).map(i => <p key={i.id}>#{i.id} {i.title}{i.needsSync && <small>先同步 main，解决冲突并验证</small>}{i.needsTutorial && <small>编写可照做的 UAT 教程</small>}</p>)}{!chosenIssues.length && <p className="lp-muted">未选择 issue</p>}</div><div><h3>先回应评论</h3>{commentPrs.filter(pr => chosenComments.includes(pr.id)).map(pr => <div key={pr.id}><p>PR {pr.id}</p>{pr.comments.filter(c => !c.resolved).map(c => <blockquote key={c.id}>{c.file && <small>{c.file}:{c.line} · {c.fnName}</small>}{c.text}</blockquote>)}</div>)}{!chosenComments.length && <p className="lp-muted">未选择评论</p>}</div>{failures.length > 0 && <div><h3>修复验收问题</h3>{failures.map(u => <p key={u.issueId}>#{u.issueId} · 根据失败步骤、实际现象与图片定位修复</p>)}</div>}{extra.trim() && <div><h3>附加话</h3><p>{extra}</p></div>}<div className="lp-muted"><h3>协作规则</h3><p>在 feat 的独立 PR 分支工作，按五段说明交小 PR；先回应评论，再交新活。</p></div></div>}
      </section></div>
    <footer className="lp-drawer-footer"><span className="lp-muted" role="status">{copied ? '已复制 ✓' : !ready && !error ? '正在生成…' : `${chosenIssues.length} 个 issue · ${chosenComments.length} 组评论`}</span><button className="lp-primary" disabled={!ready || copying} onClick={() => void copy()}>{copied ? '已复制 ✓' : '复制提示词'}</button></footer>
  </dialog>;
}
