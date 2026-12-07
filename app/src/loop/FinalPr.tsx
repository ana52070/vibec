import { useEffect, useRef, useState } from 'react';
import { api, type LoopAction, type LoopState, type UatEntry, type UatStep, type UatStepResult } from '../api';
import type { LoopRoute } from './route';
import { AiBlock, Empty, Modal, PrStatus, shortSha, timeText } from './PageParts';
import { finalMergeReason } from './pageModel';
import './pages.css';

type Props = { state: LoopState; issueId: number; act: (a: LoopAction) => Promise<LoopState | null>; navigate: (r: LoopRoute) => void; onOpenPrompt: () => void };
const blankResult = (): UatStepResult => ({ ok: null, note: '', images: [] });
function ImageThumb({ issueId, name, onOpen, onRemove }: { issueId: number; name: string; onOpen: (src: string) => void; onRemove?: () => void }) {
  const [src, setSrc] = useState(''), [error, setError] = useState('');
  useEffect(() => { let live = true; api.loopImage(issueId, name).then(s => { if (live) setSrc(s); }, e => { if (live) setError(String(e)); }); return () => { live = false; }; }, [issueId, name]);
  return <div className="lp-thumb">{src ? <button type="button" onClick={() => onOpen(src)} title="放大图片"><img src={src} alt={name} /></button> : <span title={error}>{error ? '图片加载失败' : '读取图片…'}</span>}{onRemove && <button type="button" className="lp-link" onClick={onRemove} aria-label={`移除图片 ${name}`}>移除</button>}</div>;
}
export default function FinalPr(p: Props) {
  const issue = p.state.issues.find(i => i.id === p.issueId);
  return issue ? <FinalPage key={issue.id} {...p} /> : <div className="lp-page"><button onClick={() => p.navigate({ page: 'home' })}>返回循环</button><Empty>找不到 issue #{p.issueId}</Empty></div>;
}
function FinalPage(p: Props) {
  const issue = p.state.issues.find(i => i.id === p.issueId)!;
  const uat = p.state.uats.find(u => u.issueId === issue.id);
  const prs = p.state.prs.filter(x => x.issueId === issue.id);
  const readonly = issue.status === 'closed' || issue.status === 'cancelled';
  const [tutorial, setTutorial] = useState<UatStep[]>(() => structuredClone(uat?.tutorial ?? []));
  const [results, setResults] = useState<UatStepResult[]>(() => (uat?.tutorial ?? []).map((_, i) => structuredClone(uat?.report?.steps[i] ?? blankResult())));
  const [binding, setBinding] = useState({ commit: issue.featHead ?? '', hash: uat?.tutorialHash ?? '' });
  const [verdict, setVerdict] = useState<'pass' | 'fail'>(uat?.report?.verdict ?? 'pass');
  const [editing, setEditing] = useState(false), [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false), [error, setError] = useState(''), [notice, setNotice] = useState('');
  const [cancel, setCancel] = useState(false), [image, setImage] = useState('');
  const lock = useRef(false);
  const changed = binding.commit !== (issue.featHead ?? '') || binding.hash !== (uat?.tutorialHash ?? '');
  const reason = finalMergeReason(issue, prs, uat);
  const incomplete = results.length !== tutorial.length || results.some(r => r.ok === null);
  const invalidTutorial = !tutorial.length || tutorial.some(s => !s.do.trim() || !s.expect.trim() || !s.fail.trim());
  const passMismatch = verdict === 'pass' && results.some(r => r.ok !== true);

  function reload(nextUat: UatEntry | undefined = uat, commit = issue.featHead ?? '') {
    setTutorial(structuredClone(nextUat?.tutorial ?? []));
    setResults((nextUat?.tutorial ?? []).map((_, i) => structuredClone(nextUat?.report?.steps[i] ?? blankResult())));
    setBinding({ commit, hash: nextUat?.tutorialHash ?? '' });
    setVerdict(nextUat?.report?.verdict ?? 'pass'); setEditing(false); setDirty(false);
  }
  // 轮询可刷新服务端状态；草稿始终保留，版本改变需主动重新载入。
  async function run(action: LoopAction) {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError(''); setNotice('');
    try {
      const next = await p.act(action);
      if (!next) { setError('操作未完成，请查看错误提示后重试；填写内容已保留。'); return; }
      if (action.type === 'set_tutorial' || action.type === 'submit_uat') reload(next.uats.find(u => u.issueId === issue.id), next.issues.find(i => i.id === issue.id)?.featHead ?? '');
      setNotice(action.type === 'submit_uat' ? '验收报告已提交' : action.type === 'set_tutorial' ? '教程已保存，请按当前教程验收' : action.type === 'merge_final' ? '已合并到 main' : 'issue 已取消');
      setCancel(false);
    } catch (e) { setError(String(e)); }
    finally { lock.current = false; setBusy(false); }
  }
  const editStep = (i: number, key: 'do' | 'expect' | 'fail', value: string) => { setTutorial(steps => steps.map((s, j) => j === i ? { ...s, [key]: value, source: 'user' } : s)); };
  const updateResult = (i: number, patch: Partial<UatStepResult>) => { setResults(rows => rows.map((r, j) => j === i ? { ...r, ...patch } : r)); setDirty(true); };
  async function upload(files: File[], i: number) {
    if (lock.current || readonly || changed || editing) return;
    lock.current = true; setBusy(true); setError('');
    try {
      for (const file of files) {
        if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) throw new Error('请选择 PNG、JPEG、WebP 或 GIF 图片');
        if (file.size > 12 * 1024 * 1024) throw new Error('每张图片不能超过 12 MiB');
        const data = await new Promise<string>((resolve, reject) => { const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = () => reject(new Error('无法读取图片')); reader.readAsDataURL(file); });
        const name = await api.loopSaveImage(issue.id, file.name || `粘贴图片.${file.type.split('/')[1]}`, data);
        setResults(rows => rows.map((r, j) => j === i ? { ...r, images: [...r.images, name] } : r)); setDirty(true);
      }
    } catch (e) { setError(String(e)); }
    finally { lock.current = false; setBusy(false); }
  }
  return <div className="lp-page lp-final">
    <header className="lp-page-head"><nav className="lp-breadcrumb"><button onClick={() => p.navigate({ page: 'home' })}>循环</button><span>/ #{issue.id} / 最终 PR</span></nav><div className="lp-title-row"><h1>{issue.title}</h1><span className={`lp-status ${issue.status === 'closed' ? 'is-green' : issue.status === 'cancelled' ? '' : 'is-accent'}`}>{issue.status === 'closed' ? '已完成' : issue.status === 'cancelled' ? '已取消' : issue.needsSync ? '待同步主干' : issue.needsTutorial ? '待写教程' : uat?.report?.verdict === 'fail' ? '验收不过' : '待验收'}</span><span className="lp-spacer"/>{!readonly && <details className="lp-more"><summary aria-label="更多操作">更多操作</summary><button className="lp-danger" onClick={() => setCancel(true)}>取消 issue…</button></details>}</div><div className="lp-meta"><code>{issue.branch} → main</code>{readonly && <span>历史验收记录 · 只读</span>}</div>
      {issue.needsSync && !readonly && <div className="lp-notice is-accent">主干有新提交，生成最终 PR 前需先让 AI 同步 <button onClick={p.onOpenPrompt}>生成提示词</button></div>}
      {error && <p role="alert" className="lp-notice is-red">{error}</p>}{notice && <p role="status" className="lp-muted">{notice}</p>}
    </header>
    <div className="lp-final-content"><section className="lp-final-section"><h2><span className="lp-index">01</span> 功能汇总</h2><AiBlock><p>{issue.finalSummary || '等 AI 写汇总'}</p></AiBlock></section>
      <section className="lp-final-section"><h2><span className="lp-index">02</span> 小 PR 清单 <span className="lp-muted">{prs.length}</span></h2>{!prs.length && <Empty>等 AI 交小 PR</Empty>}{prs.map(pr => <button className="lp-pr-row" key={pr.id} onClick={() => p.navigate({ page: 'pr', prId: pr.id })}><code>PR {pr.id}</code><span>{pr.title}</span><PrStatus status={pr.status} blocked={pr.blocked}/><time className="lp-muted">{pr.mergedSha ? timeText(p.state.graph.commits.find(c => c.sha === pr.mergedSha)?.time) : '尚未合并'}</time></button>)}</section>
      <section className="lp-final-section"><div className="lp-section-head"><h2><span className="lp-index">03</span> UAT 人工验收</h2>{!readonly && !editing && <button disabled={busy || changed} onClick={() => setEditing(true)}>编辑教程</button>}</div>
        <div className={`lp-version ${uat?.report && !uat.valid ? 'is-red' : ''}`}><div>本报告对应代码：<code>{issue.branch} @ {shortSha(readonly ? uat?.report?.commit : binding.commit)}</code></div>{uat?.report && !uat.valid && <strong>代码或教程已更新，本报告已失效，需复测 <span className="lp-muted">上次报告：{shortSha(uat.report.commit)}</span></strong>}{uat?.report && <span className="lp-muted">上次提交 {timeText(uat.report.submittedAt)} · {uat.valid && uat.report.verdict === 'pass' ? `通过（绑定 ${shortSha(uat.report.commit)}）` : uat.report.verdict === 'fail' ? '不过' : '已失效需复测'}</span>}</div>
        {changed && !readonly && <div className="lp-notice is-red">代码或教程已更新，当前填写仍绑定 {shortSha(binding.commit)}。请重新载入后复测。<button disabled={busy} onClick={() => reload()}>载入当前版本并重新验收</button></div>}
        {issue.needsTutorial && !readonly && <Empty>等 AI 写测试教程（会自动写进下一轮提示词）</Empty>}
        {editing && <p className="lp-notice">保存教程会使已有报告失效，请按新教程重新验收。</p>}
        {tutorial.map((s, i) => <article className="lp-uat-step" key={i} onPaste={e => { const files = Array.from(e.clipboardData.files).filter(f => f.type.startsWith('image/')); if (files.length && !readonly && !busy && !editing && !changed) { e.preventDefault(); void upload(files, i); } }}>
          <div className="lp-step-description"><div className="lp-section-head"><h3>第 {i + 1} 步</h3>{s.source === 'user' ? <span className="lp-muted">你加的 / 你修改的</span> : <span className="lp-ai-label">AI 教程</span>}{editing && <button disabled={busy} className="lp-danger" onClick={() => { setTutorial(t => t.filter((_, j) => j !== i)); setResults(r => r.filter((_, j) => j !== i)); }}>删除步骤</button>}</div>{(['do','expect','fail'] as const).map((key, k) => <label className="lp-step-field" key={key}><span>{['做什么','应该看到','算失败'][k]}</span>{editing ? <textarea aria-label={`第 ${i + 1} 步 ${['做什么','应该看到','算失败'][k]}`} disabled={busy} value={s[key]} onChange={e => editStep(i, key, e.target.value)} /> : <p>{s[key]}</p>}</label>)}</div>
          <fieldset className="lp-step-result" disabled={readonly || busy || editing || changed}><legend>实际结果</legend><div className="lp-segments">{[true,false].map(ok => <button type="button" key={String(ok)} className={results[i]?.ok === ok ? ok ? 'is-green is-selected' : 'is-red is-selected' : ''} aria-pressed={results[i]?.ok === ok} onClick={() => { updateResult(i, { ok }); if (!ok) setVerdict('fail'); }}>{ok ? '对' : '不对'}</button>)}</div><textarea aria-label={`第 ${i + 1} 步实际现象`} placeholder="实际看到的现象；可在这里粘贴图片" value={results[i]?.note ?? ''} onChange={e => updateResult(i, { note: e.target.value })}/><label className="lp-upload">选择图片<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" multiple onChange={e => { void upload(Array.from(e.target.files ?? []), i); e.target.value = ''; }}/></label></fieldset>
          <div className="lp-images">{results[i]?.images.map(name => <ImageThumb key={name} issueId={issue.id} name={name} onOpen={setImage} onRemove={readonly || busy || editing || changed ? undefined : () => updateResult(i, { images: results[i].images.filter(n => n !== name) })}/>)}</div>
        </article>)}
        {editing && <div className="lp-actions"><button disabled={busy} onClick={() => { setTutorial(t => [...t, { do: '', expect: '', fail: '', source: 'user' }]); setResults(r => [...r, blankResult()]); }}>+ 添加步骤</button><span className="lp-spacer"/><button disabled={busy} onClick={() => reload()}>取消编辑</button><button className="lp-primary" disabled={busy || changed || invalidTutorial} onClick={() => void run({ type: 'set_tutorial', issueId: issue.id, steps: tutorial })}>保存教程</button></div>}
        {!readonly && !editing && <div className="lp-report-submit"><label>结论 <select aria-label="验收结论" value={verdict} disabled={busy || changed} onChange={e => { setVerdict(e.target.value as 'pass' | 'fail'); setDirty(true); }}><option value="pass">通过</option><option value="fail">不过</option></select></label><span className="lp-muted">{changed ? '请载入当前版本后复测' : incomplete ? '请逐步选择对 / 不对' : passMismatch ? '有步骤不对，结论应选不过' : dirty ? '报告尚未提交' : ''}</span><button className="lp-primary" disabled={busy || changed || incomplete || invalidTutorial || passMismatch || !binding.commit || !binding.hash} onClick={() => void run({ type: 'submit_uat', issueId: issue.id, commit: binding.commit, tutorialHash: binding.hash, verdict, steps: results })}>{busy ? '处理中…' : '提交报告'}</button></div>}
      </section></div>
    <footer className="lp-footer"><span className="lp-muted">{readonly ? `历史验收 · ${shortSha(issue.acceptedCommit)} → ${shortSha(issue.mergedSha)}` : editing ? '请先保存教程并重新验收' : dirty ? '请先提交当前报告' : reason || `通过（绑定 ${shortSha(uat?.report?.commit)}）`}</span><span className="lp-spacer"/>{!readonly && <button className="lp-primary" disabled={busy || editing || dirty || changed || !!reason} onClick={() => void run({ type: 'merge_final', issueId: issue.id })}>合并到 main</button>}</footer>
    {cancel && <Modal title="取消这个 issue？" onClose={() => { if (!busy) setCancel(false); }}><p>取消「#{issue.id} {issue.title}」后，将关闭 issue 并清理功能分支。</p><div className="lp-actions"><button disabled={busy} onClick={() => setCancel(false)}>继续保留</button><button className="lp-danger" disabled={busy} onClick={() => void run({ type: 'cancel_issue', issueId: issue.id })}>确认取消 issue</button></div></Modal>}
    {image && <Modal title="验收图片" wide onClose={() => setImage('')}><img className="lp-image-full" src={image} alt="验收证据大图"/></Modal>}
  </div>;
}
