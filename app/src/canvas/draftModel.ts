import type {Draft, Need, Reconcile, ProjectView} from '../api';
import type {Step} from './frameworkModel';
export type DraftStep=Step & {draftKind?:Draft['kind'];before?:string;draftId?:string;intent?:string};
export const draftLabels:Record<Draft['kind'],string>={modify:'你改的',add:'你加的',delete:'你删的',move:'调顺序',new_fn:'你新建的',new_thread:'你新建的',new_var:'你新建的',del_var:'你删的'};
export function draftNeeds(drafts:Draft[]):Need[]{return drafts.map(d=>{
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

export function needsToDrafts(needs:Need[]):Draft[]{return needs.map(n=>({
 id:n.id,kind:n.kind,fnId:n.kind==='new_fn'&&n.stepKey?n.stepKey.slice(0,n.stepKey.lastIndexOf(':')):n.fnId,stepKey:n.stepKey,before:n.before,after:n.after,
 index:n.kind==='move'?Number(n.after??0):undefined,
 name:n.kind==='new_var'?n.after:n.kind==='del_var'?n.before:n.fnId?.split('#').pop(),
 meta:{targetId:n.fnId,fnIds:n.kind==='new_var'&&n.fnId?[n.fnId]:[],access:n.text.includes(' 写')?'write':'read'}
}));}
