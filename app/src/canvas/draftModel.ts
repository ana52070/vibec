import type {Draft, Need, Reconcile, ProjectView} from '../api';
import type {Step} from './frameworkModel';
import type {Side} from './edgeSides';
export function callDraft(project:Pick<ProjectView,'functions'|'edges'>,drafts:Draft[],from:string,to:string,fromSide?:Side,toSide?:Side,id=crypto.randomUUID()):Draft|null{
 if(from===to||![from,to].every(id=>project.functions.some(f=>f.id===id))||project.edges.some(e=>e.kind==='call'&&e.from===from&&e.to===to)||drafts.some(d=>d.kind==='add_call'&&d.fnId===from&&d.after===to))return null;
 return {id,kind:'add_call',fnId:from,after:to,meta:{fromFnId:from,toFnId:to,fromSide,toSide}};
}
export type DraftStep=Step & {draftKind?:Draft['kind'];before?:string;draftId?:string;intent?:string};
export const draftLabels:Record<Draft['kind'],string>={modify:'你改的',add:'你加的',delete:'你删的',move:'调顺序',new_fn:'你新建的',new_thread:'你新建的',new_var:'你新建的',del_var:'你删的',add_call:'你加的调用',free_card:'自由卡片',free_link:'自由连线'};
export function draftNeeds(drafts:Draft[],project?:Pick<ProjectView,'functions'>,positions:Record<string,[number,number]>={}):Need[]{return drafts.map(d=>{
 if(d.kind==='free_card'){
  const describe=(id:string)=>{const f=project?.functions.find(f=>id===f.id||id.startsWith(f.id+':'));if(!f)return drafts.find(c=>c.id===id)?.text??id;const offset=id===f.id?0:Number(id.slice(f.id.length+1));return `${f.name}（${f.file}:${f.line+(Number.isFinite(offset)?offset:0)}）`;};
  const links=drafts.filter(l=>l.kind==='free_link'&&(l.from===d.id||l.to===d.id)).map(l=>describe(l.from===d.id?l.to!:l.from!));
  const nearby=(project?.functions??[]).map(f=>{const point=positions[f.id]??Object.entries(positions).find(([id])=>id.startsWith(encodeURIComponent(f.id)+'@'))?.[1];return {f,distance:point?Math.hypot(point[0]-(d.x??0),point[1]-(d.y??0)):Infinity};}).filter(x=>x.distance<800).sort((a,b)=>a.distance-b.distance).slice(0,3).map(x=>describe(x.f.id));
  return {id:d.id,kind:d.kind,text:`${d.text?.trim()||'空白自由卡片'}\n连接：${links.join('、')||'无'}${nearby.length?'\n附近函数：'+nearby.join('、'):''}`,canvas:{...d}};
 }
 if(d.kind==='free_link')return {id:d.id,kind:d.kind,text:`自由卡片关联：${d.from} → ${d.to}`,canvas:{...d}};
 if(d.kind==='add_call')return {id:d.id,kind:d.kind,fnId:d.fnId,after:d.after,text:`让 ${d.fnId?.split('#').pop()} 调用 ${d.after?.split('#').pop()}`};
 const name=d.fnId?.split('#').pop()??d.name??'共享变量',position=typeof d.index==='number'?`第 ${d.index+1} 步`:'步骤';
 const detail=d.kind==='modify'?`「${d.before??''}」→「${d.after??''}」`:d.kind==='add'?`加入「${d.after??''}」`:d.kind==='delete'?`删除「${d.before??''}」`:d.kind==='move'?`将「${d.before??''}」移到${position}`:d.kind==='del_var'?`删除共享变量 ${d.name}`:`新建${d.kind==='new_var'?'共享变量':d.kind==='new_thread'?'线程 / 中断':'函数'} ${d.name??d.after??''}${d.kind==='new_var'&&Array.isArray(d.meta?.fnIds)&&d.meta.fnIds.length?`（${d.meta.fnIds.map(id=>String(id).split('#').pop()).join('、')} ${d.meta.access==='write'?'写':'读'}）`:''}`;
 return {id:d.id,kind:d.kind,fnId:d.kind==='new_fn'||d.kind==='new_thread'?String(d.meta?.targetId??d.fnId??''):d.fnId,stepKey:d.stepKey,before:d.kind==='del_var'?d.name:d.before,after:d.kind==='move'?String(d.index??0):d.kind==='new_var'?d.name:d.after,text:d.kind.startsWith('new_')||d.kind==='del_var'?detail:`${name} ${d.kind==='modify'?position+'：':''}${detail}`};
});}
export function applyStepDrafts(source:Step[],drafts:Draft[],root=true):DraftStep[]{
 const out:DraftStep[]=source.map(s=>({...s,children:applyStepDrafts(s.children,drafts,false)}));
 for(const d of drafts){let at=out.findIndex(s=>s.id===d.stepKey);if(at<0)continue;const s=out[at];
 if(d.kind==='modify')out[at]={...s,text:d.after??s.text,before:s.before??s.text,draftKind:d.kind,draftId:d.id};
 if(d.kind==='delete')out[at]={...s,draftKind:d.kind,draftId:d.id,before:s.text};
 if(d.kind==='move'){out.splice(at,1);out.splice(Math.min(d.index??at,out.length),0,{...s,draftKind:d.kind,draftId:d.id});}
 if(d.kind==='add')out.splice(at+1,0,{...s,id:d.id,text:d.after??'',children:[],calls:[],missing:false,draftKind:'add',draftId:d.id});
 }
 if(root)for(const d of drafts.filter(d=>d.kind==='add'&&!d.stepKey))out.push({id:d.id,fnId:d.fnId!,offset:-1,text:d.after??'',children:[],calls:[],missing:false,block:{kind:'stmt',line:0,endLine:0,code:''},draftKind:'add',draftId:d.id});
 return out;
}
export function draftLocations(drafts:Draft[],steps:Step[]):string[]{
 const keys=new Set<string>();const walk=(ss:Step[])=>ss.forEach(s=>{keys.add(s.id);walk(s.children);});walk(steps);
 return drafts.filter(d=>d.stepKey&&!keys.has(d.stepKey)).map(d=>d.id);
}
export type ReconcileColor='ok'|'missing'|'claimed_unverified'|'extra';
export function reconcileColors(needs:Need[],result:Reconcile|null|undefined):Record<string,ReconcileColor>{
 const colors:Record<string,ReconcileColor>={},rank={ok:0,claimed_unverified:1,missing:2,extra:3};
 for(const i of result?.items??[]){const id=needs.find(n=>n.id===i.needId)?.fnId;if(id&&(!colors[id]||rank[i.status]>rank[colors[id]]))colors[id]=i.status;}
 for(const id of result?.extra??[])colors[id]='extra';return colors;
}

export function projectWithDrafts(project:ProjectView,drafts:Draft[]):ProjectView{
  const next:ProjectView={...project,functions:[...project.functions],globals:[...project.globals],edges:[...project.edges],threadMap:{...project.threadMap,roots:[...project.threadMap.roots],groups:{...project.threadMap.groups}}};
  for(const d of drafts){if(d.kind==='new_fn'||d.kind==='new_thread'){
   const id=String(d.meta?.targetId??d.fnId),name=d.name??'新函数',base=project.functions.find(f=>!f.library);if(!base)continue;
   if(next.functions.some(f=>f.id===id))continue;
   next.functions.push({...base,library:false,line:0,endLine:0,id,name,qual:name,hash:'draft',file:String(d.meta?.file??id.split('#')[0]??base.file),globals:[],writes:[],fields:[],annotation:null,status:'missing',threadEntry:d.kind==='new_thread',isLoop:false});
   if(d.kind==='new_thread'){next.threadMap.roots.push(id);next.threadMap.groups[id]=[id];}
   else if(d.fnId){const root=next.threadMap.roots.find(r=>r===d.fnId||next.threadMap.groups[r]?.includes(d.fnId!));if(root)next.threadMap.groups[root]=[...(next.threadMap.groups[root]??[]),id];next.edges.push({from:d.fnId,to:id,kind:'call',inferred:false});}
  }if(d.kind==='new_var'&&d.name){if(!next.globals.some(g=>g.name===d.name))next.globals.push({name:d.name,ty:'草稿',file:'',line:0,isConst:false});const ids=Array.isArray(d.meta?.fnIds)?d.meta.fnIds:[];next.functions=next.functions.map(f=>ids.includes(f.id)?{...f,globals:[...f.globals,d.name!],writes:d.meta?.access==='write'?[...f.writes,d.name!]:f.writes}:f);}}
  return next;
}

export function needsToDrafts(needs:Need[]):Draft[]{return needs.map(n=>{
 if(n.canvas)return {...n.canvas};
 if(n.kind==='free_card')return {id:n.id,kind:'free_card',text:n.text??'',x:0,y:0,w:280,h:160};
 return {
  id:n.id,kind:n.kind,fnId:n.kind==='new_fn'&&n.stepKey?n.stepKey.slice(0,n.stepKey.lastIndexOf(':')):n.fnId,stepKey:n.stepKey,before:n.before,after:n.after,
  index:n.kind==='move'?Number(n.after??0):undefined,
  name:n.kind==='new_var'?n.after:n.kind==='del_var'?n.before:n.fnId?.split('#').pop(),
  meta:{targetId:n.fnId,fnIds:n.kind==='new_var'&&n.fnId?[n.fnId]:[],access:n.text.includes(' 写')?'write':'read'}
 };
});}

function isIssueArchived(issue:{id?:number;status:string},prIssueIds:Set<number>):boolean{
 return issue.status==='closed'||issue.status==='cancelled'||(typeof issue.id==='number'&&prIssueIds.has(issue.id));
}

export function issueDrafts(
 issues:{id?:number;status:string;needs?:Need[]}[],
 prs:{issueId:number}[]=[],
):{pending:Draft[];archived:Draft[];draftIssueIds:Record<string,number>}{
 const pending:Draft[]=[],archived:Draft[]=[],draftIssueIds:Record<string,number>={};
 const prIssueIds=new Set(prs.map(pr=>pr.issueId));
 for(const issue of issues){
  const ds=needsToDrafts(issue.needs??[]);
  if(isIssueArchived(issue,prIssueIds)){
   archived.push(...ds.filter(d=>d.kind==='free_card'||d.kind==='free_link'));
  }else{
   pending.push(...ds);
   if(typeof issue.id==='number')for(const d of ds)draftIssueIds[d.id]=issue.id;
  }
 }
 return {pending,archived,draftIssueIds};
}

export function issueIntents(
 issues:{id:number;status:string;needs?:Need[]}[],
 prs:{issueId:number}[]=[],
):Record<string,string>{
 const prIssueIds=new Set(prs.map(pr=>pr.issueId));
 const fnIssues=new Map<string,number[]>();
 for(const issue of issues){
  if(isIssueArchived(issue,prIssueIds))continue;
  for(const n of issue.needs??[]){
   if(!n.fnId)continue;
   const list=fnIssues.get(n.fnId)??[];
   if(!list.includes(issue.id))list.push(issue.id);
   fnIssues.set(n.fnId,list);
  }
 }
 const out:Record<string,string>={};
 for(const [fnId,ids] of fnIssues)out[fnId]=`${ids.map(id=>`#${id}`).join(' · ')} · 待 PR`;
 return out;
}
