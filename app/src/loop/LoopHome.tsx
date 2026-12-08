import { UserNameContext } from '../ui/UserAvatar';
import { useEffect, useState, useRef, type ReactNode } from 'react';
import { setPendingRoute, takePendingRoute } from './pendingRoute';
import type { ProjectView } from '../api';
import { useLoop } from './useLoop';
import type { LoopRoute } from './route';
import type { TreeSelection } from './treeModel';
import GitTree from './GitTree';
import { inboxGroups } from './pageModel';
import InitGit from './InitGit';
import NewIssue from './NewIssue';
import PrReview from './PrReview';
import FinalPr from './FinalPr';
import IssueDetail from './IssueDetail';
import { TaskHeader } from './TaskParts';
import StatusBadge, {issueBadge} from '../ui/StatusBadge';
import { useComposer } from '../composer/ComposerContext';
import './loop.css';
import './phase1.css';
export default function LoopHome({project,onLocateFunction,onOpenFile,worktree,authors}:{project:ProjectView|null;onLocateFunction?:(id:string)=>void;onOpenFile?:(file:string,line?:number)=>void;worktree?:ReactNode;authors?:Record<string,string>}) {
 const {state,error,refresh,act,initialize}=useLoop(),c=useComposer();
 const [route,setRoute]=useState<LoopRoute>({page:'home'}),[selected,select]=useState<TreeSelection|null>(null),[create,setCreate]=useState<{title?:string;body?:string}|null>(null),[notice,setNotice]=useState('');
 const root=useRef<HTMLDivElement>(null);
 const navigate=(r:LoopRoute)=>{setRoute(r);requestAnimationFrame(()=>{if(root.current)root.current.scrollTop=0;});window.dispatchEvent(new CustomEvent('vibec:task-location',{detail:r}));};
 useEffect(()=>{
  const route=()=>{const r=takePendingRoute();if(r)navigate(r);};route();
  const open=(e:Event)=>{setCreate((e as CustomEvent).detail ?? {});navigate({page:'home'});};
  const issue=(e:Event)=>navigate({page:'issue',issueId:Number((e as CustomEvent).detail)});
  const notify=(e:Event)=>setNotice(String((e as CustomEvent).detail));
  window.addEventListener('vibec:loop-route',route);window.addEventListener('vibec:new-issue',open);window.addEventListener('vibec:select-issue',issue);window.addEventListener('vibec:loop-notice',notify);
  return()=>{window.removeEventListener('vibec:loop-route',route);window.removeEventListener('vibec:new-issue',open);window.removeEventListener('vibec:select-issue',issue);window.removeEventListener('vibec:loop-notice',notify);};
 },[]);
 const choose=(s:TreeSelection)=>navigate(s.kind==='pr'?{page:'pr',prId:s.prId}:{page:'issue',issueId:s.issueId});
 const weekStart=new Date();weekStart.setHours(0,0,0,0);weekStart.setDate(weekStart.getDate()-(weekStart.getDay()+6)%7);
 const weekSince=weekStart.getTime()/1000;
 const tab=route.page==='home'?route.tab ?? 'graph':'graph';
 const issue=state && 'issueId' in route ? state.issues.find(i=>i.id===route.issueId):null;
 return <UserNameContext value={state?.userName ?? ''}><div className="loop-root v3-root" ref={root}>{error && <div className="loop-error" role="alert">{error}<button onClick={()=>void refresh()}>重试</button></div>}{notice && <div className="loop-notice">{notice}<button onClick={()=>setNotice('')}>关闭</button></div>}{!state?<div className="ui-empty">正在读取任务…</div>:route.page==='pr'?<PrReview state={state} prId={route.prId} project={project} act={act} navigate={navigate} onLocateFunction={onLocateFunction} onOpenFile={onOpenFile}/>:route.page==='final'?<FinalPr state={state} issueId={route.issueId} act={act} navigate={navigate} project={project} onLocateFunction={onLocateFunction} onOpenPrompt={()=>{if(issue)c.add({kind:'issue',id:issue.id,label:`#${issue.id} ${issue.title}`,payload:{}});}}/>:route.page==='issue' && issue?<IssueDetail key={issue.id} issue={issue} state={state} project={project} navigate={navigate} onLocate={onLocateFunction}/>:<div className="v3-page"><header className="v3-page-head"><TaskHeader state={state} onCreate={()=>setCreate({})}/><nav className="v3-tabs">{([['graph','提交图'],['all','全部 issue'],['worktree','工作区改动']] as const).map(([id,label])=><button key={id} className={tab===id?'on':''} onClick={()=>navigate({page:'home',tab:id})}>{label}{id==='all' && <b>{state.issues.length}</b>}</button>)}</nav></header><div className="v3-cols"><main className="v3-main">{!state.isRepo || !state.mainHead?<InitGit isRepo={state.isRepo} hasCommits={state.graph.commits.length>0} initialize={initialize}/>:tab==='graph'?<GitTree authors={authors} state={state} selected={selected} onSelect={choose}/>:tab==='worktree'?worktree:<div className="v3-card"><header>全部 issue · {state.issues.length}</header>{state.issues.map(i=><button key={i.id} className="v3-list-row" onClick={()=>navigate({page:'issue',issueId:i.id})}><strong>#{i.id} {i.title}</strong><StatusBadge status={issueBadge(i,state)}/><small>{i.branch}</small></button>)}{!state.issues.length && <p className="ui-empty">从一个 issue 开始</p>}</div>}</main><aside className="v3-aside"><section className="v3-focus"><h4>需要你处理</h4>{inboxGroups(state).filter(g=>g.items.length).map(g=><div className="v3-todo-group" key={g.label}><h3>{g.label} <small>{g.items.length}</small></h3>{g.items.map((item,n)=>{const pr=item.kind==='pr'?state.prs.find(p=>p.id===item.prId):null;const i=state.issues.find(i=>i.id===(item.kind==='pr'?pr?.issueId:item.issueId));return <div className="v3-todo" key={n}><button onClick={()=>{select(item);setRoute({page:'home',tab:'graph'});}}><strong>{pr?`PR ${pr.id}`:`#${i?.id}`} · {pr?.title ?? i?.title}</strong></button><button className="v3-direct" onClick={()=>item.kind==='final'?navigate({page:'final',issueId:item.issueId}):choose(item)}>{item.kind==='pr'?'审阅':item.kind==='final'?'验收':'查看'} →</button></div>;})}</div>)}{!inboxGroups(state).some(g=>g.items.length)&&<div className="v3-todo-empty"><span>✓</span><p><strong>当前没有待办</strong>新建 issue，或从画布整理下一轮改动。</p></div>}</section><section><h4>本周概览</h4><div className="v3-stats"><p><b>{state.issues.filter(i=>i.created>=weekSince).length}</b>新建 issue</p><p><b>{state.prs.filter(p=>p.created>=weekSince).length}</b>AI 提交 PR</p><p><b>{state.graph.commits.filter(c=>c.time>=weekSince).length}</b>次提交</p></div></section></aside></div></div>}{state && create && <NewIssue initial={create} error={error} nextId={Math.max(0,...state.issues.map(i=>i.id))+1} act={act} onClose={()=>setCreate(null)} onCreated={id=>{setCreate(null);setPendingRoute({page:'issue',issueId:id});}}/>}</div></UserNameContext>;
}
