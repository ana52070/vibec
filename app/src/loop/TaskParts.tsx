import {AgentIdentity} from '../ui/AgentAvatar';
import Framework from '../canvas/Framework';
import { useEffect, useState } from 'react';
import { api } from '../api';
import type { LoopIssue, LoopState, ProjectView, SmallPr } from '../api';
import type { LoopRoute } from './route';
import { useComposer } from '../composer/ComposerContext';
export function TaskHeader({state,onCreate}:{state:LoopState;onCreate:()=>void}) {
 return <div className="v3-task-bar">
  <div className="v3-sub">
   <span>主干</span>
   <code className="ref">{state.graph.branches.find(b=>b.kind==='main')?.name ?? 'main'}</code>
   <span>· {state.graph.commits.length} 个提交 · {state.issues.filter(i=>i.status!=='closed' && i.status!=='cancelled').length} 个 issue 进行中</span>
  </div>
  <div className="v3-task-actions">
   <button type="button" onClick={()=>window.dispatchEvent(new Event('vibec:show-canvas'))}>从画布新建</button>
   <button type="button" className="btn-primary" disabled={!state.isRepo || !state.mainHead} onClick={onCreate}>+ 新建 issue</button>
  </div>
 </div>;
}
export function FunctionThumb({project, ids, onLocate}:{project:ProjectView|null; ids:string[]; onLocate?:(id:string)=>void}) {
 return project && ids.length ? <Framework project={project} focusIds={ids} readOnly thumbnail height={180} onOpenFull={onLocate}/> : <p className="loop-muted">尚未记录函数改动</p>;
}
export function IssueAside({issue,state,project,navigate,onLocate}:{issue:LoopIssue;state:LoopState;project:ProjectView|null;navigate:(r:LoopRoute)=>void;onLocate?:(id:string)=>void}) {
 const prs=state.prs.filter(p=>p.issueId===issue.id),uat=state.uats.find(u=>u.issueId===issue.id);
 const [derived,setDerived]=useState<string[]>([]),[loadError,setLoadError]=useState('');
 const revision=prs.map(p=>`${p.id}:${p.head}:${p.touchedFunctions.join(',')}`).join('|');
 useEffect(()=>{let cancelled=false;setDerived([]);setLoadError('');let next=0;const missing=prs.filter(p=>!p.touchedFunctions.length);const worker=async()=>{while(next<missing.length&&!cancelled){const pr=missing[next++];try{const changes=await api.loopChanges(pr.id);if(!cancelled)setDerived(old=>[...old,...changes.functions.map(f=>f.id)]);}catch(e){if(!cancelled)setLoadError(String(e));}}};void Promise.all(Array.from({length:Math.min(4,missing.length)},worker));return()=>{cancelled=true;};},[revision,project?.root]);
 const stage=issue.status==='closed'?5:issue.status==='awaiting_uat'?3:prs.length?2:1;
 return <aside className="v3-aside"><section><h4>进度</h4><ol className="v3-progress">{['写需求','AI 交 PR','你审阅、合进 feat','验收 UAT','合入主干'].map((x,n)=><li key={x} className={n<stage?'done':n===stage?'now':''}>{x}</li>)}</ol></section><section><h4>改到的函数</h4><FunctionThumb project={project} ids={[...prs.flatMap(p=>p.touchedFunctions),...derived]} onLocate={onLocate}/>{loadError && <p role="alert">关联函数读取失败：{loadError}</p>}</section><section><h4>PR · {prs.length}</h4>{prs.map(p=><button className="v3-aside-link" key={p.id} onClick={()=>navigate({page:'pr',prId:p.id})}><AgentIdentity agent={p.agent}/> PR {p.id} · {p.title}<small>{p.status==='merged'?'已合并':p.status==='changes_requested'?'已打回':'待审'}</small></button>)}</section><section><h4>UAT</h4><button className="v3-aside-link" onClick={()=>navigate({page:'final',issueId:issue.id})}>{uat?.tutorial.length ?? 0} 条验收步骤 · {uat?.report ? uat.valid ? uat.report.verdict==='pass'?'通过':'不通过':'报告已失效':'待验收'}</button></section><section><h4>分支</h4><code className="ref">{issue.branch}</code>{issue.featHead && <p><code>{issue.featHead.slice(0,7)}</code></p>}</section></aside>;
}
export function ReviewAside({pr,project,navigate,onLocate}:{pr:SmallPr;project:ProjectView|null;navigate:(r:LoopRoute)=>void;onLocate?:(id:string)=>void}) {
 return <aside className="v3-aside"><section><h4>审阅进度</h4><ol className="v3-progress"><li className="done">看说明</li><li className={pr.reconcile?.items.every(i=>i.status==='ok')&&!pr.reconcile.extra.length?'done':pr.reconcile?'now':''}>对账 · {pr.reconcile?`${pr.reconcile.items.filter(i=>i.status==='ok').length}/${pr.reconcile.items.length}`:'n/a'}</li><li className={pr.comments.some(c=>!c.resolved)?'now':'done'}>处理评论 · {pr.comments.filter(c=>!c.resolved).length}</li><li className={pr.status==='merged'?'done':''}>合并进 feat</li></ol></section><section><h4>改到的函数</h4><FunctionThumb project={project} ids={pr.touchedFunctions} onLocate={onLocate}/></section><section><h4>影响范围 · 事实</h4><p>{pr.touchedFunctions.length} 个函数 · {pr.diff.length} 个文件</p>{pr.diff.map(f=><p className="v3-path" key={f.path}>{f.path}</p>)}</section><section><h4>所属 issue</h4><button className="v3-aside-link" onClick={()=>navigate({page:'issue',issueId:pr.issueId})}>#{pr.issueId}</button></section></aside>;
}
export function IssuePrompt({issue}:{issue:LoopIssue}) {const c=useComposer(); return <button onClick={()=>c.add({kind:'issue',id:issue.id,label:`#${issue.id} ${issue.title}`,payload:{}})}>加入交给 AI</button>;}
