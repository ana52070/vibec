import { useEffect, useState } from 'react';
import type { LoopIssue, LoopState, ProjectView, SmallPr } from '../api';
import { useLoop } from './useLoop';
import type { LoopRoute } from './route';
import type { TreeSelection } from './treeModel';
import { AiSaying, BranchTag, Empty, issueStatus, prStatus, StatusPill } from './ui';
import GitTree from './GitTree';
import InitGit from './InitGit';
import NewIssue from './NewIssue';
import PrReview from './PrReview';
import FinalPr from './FinalPr';
import PromptDrawer from './PromptDrawer';
import './loop.css';

export default function LoopHome({ project, onLocateFunction, onOpenFile }: { project: ProjectView | null; onLocateFunction?: (fnId: string) => void; onOpenFile?: (rel: string, line?: number) => void }) {
  const { state, error, refresh, act, initialize } = useLoop();
  const [route, navigate] = useState<LoopRoute>({ page: 'home' }), [selected, select] = useState<TreeSelection | null>(null);
  const [create, setCreate] = useState<{ title?: string; body?: string } | null>(null), [prompt, setPrompt] = useState(false), [notice, setNotice] = useState('');
  useEffect(() => {
    const open = (e: Event) => { setCreate((e as CustomEvent<{ title?: string; body?: string }>).detail ?? {}); navigate({ page: 'home' }); };
    const notify = (e: Event) => setNotice(String((e as CustomEvent).detail));
    window.addEventListener('vibec:new-issue', open); window.addEventListener('vibec:loop-notice', notify);
    return () => { window.removeEventListener('vibec:new-issue', open); window.removeEventListener('vibec:loop-notice', notify); };
  }, []);
  useEffect(() => { if (!notice) return; const timer = setTimeout(() => setNotice(''), 6000); return () => clearTimeout(timer); }, [notice]);
  const promptForIssue = (id: number) => { select({ kind: 'issue', issueId: id }); setPrompt(true); };
  const current = selected ?? (state?.issues.find(i => i.status !== 'closed' && i.status !== 'cancelled') ? { kind: 'issue' as const, issueId: state.issues.find(i => i.status !== 'closed' && i.status !== 'cancelled')!.id } : null);
  const listPrs = (issue: LoopIssue, data: LoopState) => [...data.prs.filter(p => p.issueId === issue.id)].sort((a, b) => Number(b.status === 'changes_requested') - Number(a.status === 'changes_requested') || a.created - b.created);
  const prRow = (pr: SmallPr) => { const status = prStatus(pr); return <button key={pr.id} className={`loop-pr-row ${current?.kind === 'pr' && current.prId === pr.id ? 'is-selected' : ''}`} onClick={() => select({ kind: 'pr', prId: pr.id })}><span className={`loop-dot loop-${status.tone}`} /><span>{pr.title}</span><small className={`loop-${status.tone}`}>{status.text}</small></button>; };
  const issueRow = (issue: LoopIssue) => { const status = issueStatus(issue, state!), prs = listPrs(issue, state!); return <div className="loop-inbox-issue" key={issue.id}><button className={`loop-issue-row ${current?.kind === 'issue' && current.issueId === issue.id ? 'is-selected' : ''}`} onClick={() => select({ kind: 'issue', issueId: issue.id })}><div><span className="loop-number">#{issue.id}</span> {issue.title}</div><small><StatusPill tone={status.tone}>{status.text}</StatusPill> · 已合并 {prs.filter(p => p.status === 'merged').length}</small></button>{prs.map(prRow)}</div>; };
  const details = () => {
    if (!state || !current) return <Empty>选择 issue、PR 或合并点，查看详情和下一步。</Empty>;
    if (current.kind === 'pr') {
      const pr = state.prs.find(p => p.id === current.prId); if (!pr) return <Empty>该 PR 已不存在。</Empty>; const status = prStatus(pr);
      return <><div className="loop-detail-kicker">PR {pr.id} · #{pr.issueId}</div><h2>{pr.title}</h2><StatusPill tone={status.tone}>{status.text}</StatusPill><AiSaying>{pr.sections.what}</AiSaying><section className="loop-detail-section"><h3>自动证据</h3><StatusPill tone={pr.checkFindings === null ? 'muted' : pr.checkFindings ? 'bad' : 'good'}>{pr.checkFindings === null ? '检查结果不可用' : `检查 ${pr.checkFindings} 个问题`}</StatusPill>{pr.checkDetails.length > 0 && <details><summary>检查明细</summary>{pr.checkDetails.map((d, i) => <p key={i}>{d}</p>)}</details>}</section><BranchTag>{pr.branch}</BranchTag><section className="loop-next"><h3>下一步</h3><p>{pr.blocked ? '先处理叠栈中被打回的下层 PR。' : pr.status === 'changes_requested' ? '把评论带给 AI，修改后重新交活。' : pr.status === 'merged' ? '查看这笔改动的审阅记录。' : '阅读说明与代码对照，决定是否合并。'}</p><button className="loop-primary" onClick={() => navigate({ page: 'pr', prId: pr.id })}>去审阅</button></section></>;
    }
    const issue = state.issues.find(i => i.id === current.issueId); if (!issue) return <Empty>该 issue 已不存在。</Empty>;
    const status = issueStatus(issue, state), prs = listPrs(issue, state), uat = state.uats.find(u => u.issueId === issue.id), final = current.kind === 'final';
    const pending = prs.filter(p => p.status !== 'merged'), done = issue.status === 'closed' || issue.status === 'cancelled';
    const openFinal = final || (!pending.length && prs.length > 0 && !issue.needsSync && !issue.needsTutorial);
    const nextText = done ? (issue.status === 'closed' ? '功能已验收并合入主干。' : '这个 issue 已取消。') : pending.some(p => p.status === 'changes_requested') ? '有打回，生成提示词把评论交给 AI。' : pending.length ? `待审 ${pending.length} 个小 PR，先看说明与自动证据。` : issue.needsSync ? '主干有新提交，生成提示词会自动要求 AI 同步。' : issue.needsTutorial && prs.length ? '生成提示词，让 AI 补上人工验收教程。' : openFinal ? '打开最终 PR，按教程完成验收。' : '等 AI 交活，生成提示词带上这次需求。';
    return <><div className="loop-detail-kicker">#{issue.id}{final ? ' · 最终 PR' : ' · issue'}</div><h2>{issue.title}</h2><StatusPill tone={status.tone}>{status.text}</StatusPill>{final ? <AiSaying>{issue.finalSummary || '等 AI 写汇总'}</AiSaying> : <p className="loop-body-text">{issue.body || '尚未填写说明。'}</p>}<BranchTag>{issue.branch}</BranchTag><section className="loop-detail-section"><h3>{final ? 'UAT 状态' : '状态时间线'}</h3>{final ? <p><StatusPill tone={uat?.report && !uat.valid ? 'bad' : uat?.report?.verdict === 'pass' ? 'good' : uat?.report?.verdict === 'fail' ? 'bad' : 'muted'}>{uat?.report ? !uat.valid ? '已失效需复测' : uat.report.verdict === 'pass' ? `通过（绑定 ${uat.report.commit.slice(0, 7)}）` : '不过' : '未开始'}</StatusPill></p> : <ol className="loop-timeline"><li>创建 issue <time>{new Date(issue.created * 1000).toLocaleDateString()}</time></li><li>小 PR：已合并 {prs.filter(p => p.status === 'merged').length} / {prs.length}</li><li>{status.text}</li></ol>}{issue.mergedSha && <small className="loop-branch">合入主干 {issue.mergedSha.slice(0, 7)}</small>}</section><section className="loop-detail-section"><h3>小 PR <span className="loop-muted">{prs.length}</span></h3>{prs.length ? prs.map(prRow) : <p className="loop-muted">AI 交活后会显示在这里。</p>}</section><section className="loop-next"><h3>下一步</h3><p>{nextText}</p>{(openFinal || issue.status === 'closed') ? <button className="loop-primary" onClick={() => navigate({ page: 'final', issueId: issue.id })}>打开最终 PR</button> : !done && <button className="loop-primary" onClick={() => pending.length && !pending.some(p => p.status === 'changes_requested') ? navigate({ page: 'pr', prId: pending[0].id }) : promptForIssue(issue.id)}>{pending.length && !pending.some(p => p.status === 'changes_requested') ? '去审阅' : '生成提示词'}</button>}</section></>;
  };
  return <div className="loop-root">{error && <div className="loop-error" role="alert">{error}<button onClick={() => void refresh()}>重试</button></div>}{notice && <div className="loop-notice" role="status">{notice}<button onClick={() => setNotice('')}>关闭</button></div>}
    {!state ? <Empty>{error ? '循环数据加载失败，请重试。' : '正在读取循环…'}</Empty> : route.page === 'pr' ? <PrReview state={state} prId={route.prId} project={project} act={act} navigate={navigate} onLocateFunction={onLocateFunction} onOpenFile={onOpenFile} /> : route.page === 'final' ? <FinalPr state={state} issueId={route.issueId} act={act} navigate={navigate} onOpenPrompt={() => setPrompt(true)} /> : <div className="loop-columns">
      <aside className="loop-inbox"><header><h1>循环</h1><button className="loop-primary" disabled={!state.isRepo || !state.mainHead} title={!state.isRepo || !state.mainHead ? '请先创建初始提交，再新建 issue' : undefined} onClick={() => setCreate({})}>+ 新建 issue</button></header><div className="loop-inbox-scroll"><div className="loop-inbox-caption">收件箱</div>{state.issues.filter(i => i.status !== 'closed' && i.status !== 'cancelled').map(issueRow)}{!state.issues.some(i => i.status !== 'closed' && i.status !== 'cancelled') && <Empty>还没有待处理的 issue。</Empty>}<details className="loop-archive"><summary>归档 <span>{state.issues.filter(i => i.status === 'closed' || i.status === 'cancelled').length}</span></summary>{state.issues.filter(i => i.status === 'closed' || i.status === 'cancelled').map(issueRow)}</details></div><footer><p>{state.prs.reduce((n, p) => n + p.comments.filter(c => !c.resolved).length, 0)} 条评论未处理 · {state.issues.filter(i => i.status === 'awaiting_uat').length} 个待验收</p><button className="loop-primary" disabled={!state.isRepo} title={!state.isRepo ? '请先一键初始化 Git，再生成提示词' : undefined} onClick={() => setPrompt(true)}>生成提示词</button></footer></aside>
      {!state.isRepo || !state.mainHead ? <InitGit isRepo={state.isRepo} hasCommits={state.graph.commits.length > 0} initialize={initialize} /> : <><GitTree state={state} selected={current} onSelect={select} /><aside className="loop-detail"><header>详情</header><div className="loop-detail-scroll">{details()}</div></aside></>}
    </div>}
    {state && <PromptDrawer state={state} open={prompt} onClose={() => setPrompt(false)} preselectIssueIds={current && current.kind !== 'pr' ? [current.issueId] : undefined} />}{state && create && <NewIssue error={error} initial={create} nextId={Math.max(0, ...state.issues.map(i => i.id)) + 1} act={act} onClose={() => setCreate(null)} onCreated={id => select({ kind: 'issue', issueId: id })} />}
  </div>;
}
