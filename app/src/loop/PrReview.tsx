import { useEffect, useMemo, useRef, useState } from 'react';
import { api, type Changes, type CommentAnchor, type LoopAction, type LoopState, type ProjectView, type SmallPr } from '../api';
import type { LoopRoute } from './route';
import { AiBlock, Empty, PrStatus, shortSha, timeText } from './PageParts';
import { diffLines, hunkLines, otherHunks, stackFor, type DiffLine } from './pageModel';
import './pages.css';

type Props = { state: LoopState; prId: string; project: ProjectView | null; act: (a: LoopAction) => Promise<LoopState | null>; navigate: (r: LoopRoute) => void; onLocateFunction?: (fnId: string) => void; onOpenFile?: (rel: string, line?: number) => void };
export default function PrReview(p: Props) {
  const pr = p.state.prs.find(x => x.id === p.prId);
  return pr ? <Review key={pr.id} {...p} pr={pr} /> : <div className="lp-page"><button onClick={() => p.navigate({ page: 'home' })}>返回循环</button><Empty>找不到 PR {p.prId}</Empty></div>;
}
function Review({ pr, ...p }: Props & { pr: SmallPr }) {
  const issue = p.state.issues.find(i => i.id === pr.issueId);
  const [loaded, setLoaded] = useState<{ head: string; changes: Changes } | null>(null);
  const [loadError, setLoadError] = useState('');
  const [retry, setRetry] = useState(0);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);
  const [compose, setCompose] = useState<{ mode: 'comment' | 'question' | 'return'; anchor: CommentAnchor } | null>(null);
  const [text, setText] = useState('');
  const [notice, setNotice] = useState('');
  const host = useRef<HTMLDivElement>(null);
  const readonly = pr.status === 'merged' || issue?.status === 'closed' || issue?.status === 'cancelled';
  const stack = stackFor(p.state.prs, pr.id), pending = stack.filter(x => x.status !== 'merged');
  const changes = loaded?.head === pr.head ? loaded.changes : null;
  useEffect(() => {
    let live = true; setLoadError('');
    api.loopChanges(pr.id).then(changes => { if (live) setLoaded({ head: pr.head, changes }); }, e => { if (live) setLoadError(String(e)); });
    return () => { live = false; };
  }, [pr.id, pr.head, retry]);
  const rows = useMemo(() => changes?.functions.map(f => ({ fn: f, rows: diffLines(f.old, f.new, f.oldLine ?? 1, f.line ?? 1) })) ?? [], [changes]);
  const startCompose = (mode: 'comment' | 'question' | 'return', anchor: CommentAnchor = {}) => {
    setCompose({ mode, anchor }); setText(''); setNotice('');
  };
  async function run(action: LoopAction) {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError('');
    try {
      const result = await p.act(action);
      if (!result) { setError(action.type === 'merge_pr' || action.type === 'merge_stack' ? '合并未完成；若 AI 更新了这个 PR，请刷新后重新审阅。' : '操作未完成，请查看错误提示后重试。'); return; }
      setCompose(null); setText(''); setNotice('已保存');
    } catch (e) {
      setError(/head|版本|更新|提交.*变化/i.test(String(e)) ? 'AI 更新了这个 PR，请刷新后重新审阅' : String(e));
    } finally { lock.current = false; setBusy(false); }
  }
  const jump = (file: string | null, line: number | null, fnName: string | null) => {
    const targets = Array.from(host.current?.querySelectorAll<HTMLElement>('[data-file]') ?? []);
    const target = targets.find(e => e.dataset.file === file && e.dataset.line === String(line)) || targets.find(e => e.dataset.file === file && (!fnName || e.dataset.fn === fnName));
    if (target) { target.scrollIntoView({ block: 'center', behavior: 'smooth' }); target.focus({ preventScroll: true }); }
    else if (file) p.onOpenFile?.(file, line ?? undefined);
  };
  const renderLines = (lines: DiffLine[], file: string, fnName?: string) => <div className="lp-diff-body">{lines.map((l, i) => <div key={i} tabIndex={-1} data-file={file} data-line={l.line ?? l.oldLine} data-fn={fnName} className={`lp-diff-line ${l.type === '+' ? 'is-add' : l.type === '-' ? 'is-del' : ''}`}>
    <span className="lp-line-no">{l.oldLine}</span><span className="lp-line-no">{l.line}</span>
    <button className="lp-line-add" disabled={readonly || busy} title={`${file}:${l.line ?? l.oldLine} 添加锚定评论${l.type === '-' ? '（旧版）' : ''}`} aria-label={`${file}:${l.line ?? l.oldLine} 添加评论`} onClick={() => startCompose('comment', { file, line: l.line ?? l.oldLine, fnName })}>+</button>
    <span className="lp-sign">{l.type}</span><code>{l.text || ' '}</code>
  </div>)}</div>;
  return <div className="lp-page lp-review" ref={host}>
    <header className="lp-page-head">
      <nav className="lp-breadcrumb"><button onClick={() => p.navigate({ page: 'home' })}>循环</button><span>/</span><button onClick={() => p.navigate({ page: 'final', issueId: pr.issueId })}>#{pr.issueId} {issue?.title}</button><span>/ PR {pr.id}</span></nav>
      <div className="lp-title-row"><h1>{pr.title}</h1><PrStatus status={pr.status} blocked={pr.blocked} /></div>
      <div className="lp-meta"><code>{pr.branch} → {issue?.branch}</code><span>{shortSha(pr.baseCommit)} → {shortSha(pr.head)}</span>{readonly && <span>只读审阅记录</span>}</div>
      <details className={`lp-evidence ${pr.checkFindings === 0 ? 'is-green' : pr.checkFindings === null ? '' : 'is-red'}`}><summary>{pr.checkFindings === null ? '检查未完成' : `检查 ${pr.checkFindings} 个问题`}<span className="lp-muted">登记时的自动证据 · 展开明细</span></summary><pre>{pr.checkDetails.join('\n') || (pr.checkFindings === 0 ? '确定性检查通过，0 个问题。' : '未提供检查明细。')}</pre></details>
      {pr.blocked && <div className="lp-notice is-red">叠栈下层被打回，请先处理下层 PR。</div>}
      {stack.length > 1 && <div className="lp-stack"><span>这一摞 {stack.length} 个，先审最下面</span>{stack.map((x, i) => <button key={x.id} className={x.id === pr.id ? 'is-selected' : ''} onClick={() => p.navigate({ page: 'pr', prId: x.id })}><span className="lp-muted">{i + 1}</span> PR {x.id} <PrStatus status={x.status} blocked={x.blocked} /></button>)}</div>}
      {error && <p className="lp-notice is-red" role="alert">{error}</p>}{notice && <p role="status" className="lp-muted">{notice}</p>}
    </header>
    <div className="lp-review-grid">
      <section className="lp-review-story"><AiBlock>{([['what', '① 改了什么'], ['why', '② 为什么这么改'], ['principle', '③ 用到的原理'], ['impact', '④ 影响哪儿'], ['verify', '⑤ 怎么验证的']] as const).map(([key, label], i) => <details key={key} open={i === 0 ? true : undefined} className="lp-explanation"><summary>{label}</summary><p>{pr.sections[key] || '暂无说明'}</p></details>)}</AiBlock>
        <div className="lp-section-head"><h2>评论线程</h2><span className="lp-muted">{pr.comments.filter(c => !c.resolved).length} 条未处理</span></div>
        {!pr.comments.length && <Empty>点击代码行号旁的 +，留下具体问题。</Empty>}
        {pr.comments.map(c => <article className="lp-comment" key={c.id}><div className="lp-meta"><span>{c.author}</span><time>{timeText(c.at)}</time><span className={c.resolved ? 'lp-muted' : 'is-red'}>{c.resolved ? '已处理' : '未处理'}</span></div>{c.file && <button className="lp-anchor" onClick={() => jump(c.file, c.line, c.fnName)}>{c.file}{c.line !== null ? `:${c.line}` : ''}{c.fnName ? ` · ${c.fnName}` : ''}</button>}<p>{c.text}</p>{c.replies.map((r, i) => <div className="lp-reply" key={i}><span className="lp-muted">AI 回复 · {timeText(r.at)}</span><p>{r.text}</p></div>)}</article>)}
        {compose && !readonly && <form className="lp-composer" onSubmit={e => { e.preventDefault(); void run({ type: compose.mode === 'return' ? 'request_changes' : 'add_comment', prId: pr.id, text: compose.mode === 'question' ? `追问：${text.trim()}` : text.trim(), ...compose.anchor }); }}><h2>{compose.mode === 'question' ? '追问' : compose.mode === 'return' ? '评论打回' : '锚定评论'}</h2><p className="lp-muted">{compose.anchor.file ? `${compose.anchor.file}:${compose.anchor.line ?? ''} · ${compose.anchor.fnName ?? ''}` : 'PR 总评'}</p><textarea autoFocus aria-label="评论内容" value={text} onChange={e => setText(e.target.value)} placeholder="写下你的问题或修改建议" /><div className="lp-actions"><button type="button" onClick={() => setCompose(null)} disabled={busy}>取消</button><button type="button" disabled={busy} onClick={() => setCompose({ ...compose, mode: 'question' })}>改为追问</button><button className="lp-primary" disabled={!text.trim() || busy}>{busy ? '提交中…' : compose.mode === 'return' ? '提交并打回' : '提交评论'}</button></div></form>}
      </section>
      <section className="lp-review-code"><div className="lp-section-head"><h2>代码对照</h2><span className="lp-muted">旧版 / 新版 · 按函数分组</span></div>
        {loadError ? <div role="alert" className="lp-notice is-red">{loadError}<button onClick={() => setRetry(x => x + 1)}>重新加载</button></div> : !changes ? <Empty>正在读取 PR 代码…</Empty> : <>
          {rows.map(({ fn, rows }) => <section className="lp-function" key={fn.id} data-file={fn.file} data-fn={fn.name} tabIndex={-1}><div className="lp-function-head"><strong>{fn.qual || fn.name}</strong><button className="lp-anchor" onClick={() => p.onOpenFile?.(fn.file, fn.line ?? fn.oldLine ?? undefined)}>{fn.file}:{fn.line ?? fn.oldLine}</button>{p.onLocateFunction && <button className="lp-link" disabled={!!p.project && !p.project.functions.some(f => f.id === fn.id)} onClick={() => p.onLocateFunction?.(fn.id)}>在画布上看</button>}</div>{renderLines(rows, fn.file, fn.name)}</section>)}
          {pr.diff.map(file => {
            const hunks = otherHunks(file.hunks, changes.functions.filter(f => f.file === file.path));
            return hunks.length || !file.hunks.length ? <section className="lp-function" key={file.path}><div className="lp-function-head"><strong>其他改动</strong><button className="lp-anchor" onClick={() => p.onOpenFile?.(file.path)}>{file.path}</button></div>{!file.hunks.length && <p className="lp-empty">文件元信息或二进制内容发生变化，无文本差异行。</p>}{hunks.map((h, i) => <div key={i}><div className="lp-hunk-header">{h.header}</div>{renderLines(hunkLines(h), file.path)}</div>)}</section> : null;
          })}
          {!changes.functions.length && !pr.diff.length && <Empty>没有可展示的代码差异。</Empty>}
        </>}
      </section>
    </div>
    <footer className="lp-footer"><button disabled={readonly || busy} onClick={() => startCompose('question', compose?.anchor ?? (rows[0] ? { file: rows[0].fn.file, line: rows[0].fn.line ?? rows[0].fn.oldLine ?? undefined, fnName: rows[0].fn.name } : {}))}>追问…</button><span className="lp-spacer"/>{readonly ? <span className="lp-muted">已归档，保留说明、代码与评论记录</span> : <><button className="lp-danger" disabled={busy} onClick={() => startCompose('return', compose?.anchor)}>评论打回</button>{pending.length > 1 && <button disabled={busy || pending.some(x => x.blocked || x.status === 'changes_requested')} onClick={() => void run({ type: 'merge_stack', prId: pending[pending.length - 1].id, expectedHeads: Object.fromEntries(pending.map(x => [x.id, x.head])) })}>整摞合并</button>}<button className="lp-primary" disabled={busy || pr.blocked || pr.status !== 'open'} onClick={() => void run({ type: 'merge_pr', prId: pr.id, expectedHead: pr.head })}>合并到 feat</button></>}</footer>
  </div>;
}
