import {useCallback,useEffect,useMemo,useRef,useState} from 'react';
import {api,type Draft,type Fn,type LoopState,type ProjectView} from '../api';
import Framework,{type FrameworkProps,type FrameworkSelection} from './Framework';
import {type Step} from './frameworkModel';
import {draftNeeds,projectWithDrafts,issueDrafts,issueIntents} from './draftModel';
import {suggestBranchSlugs} from '../aiModel';
import {useComposer} from '../composer/ComposerContext';
import './canvasEditor.css';
import {createCanvasHistory} from './canvasHistory';
const openIssues=(s:LoopState|null)=>s?.issues.filter(i=>i.status!=='closed'&&i.status!=='cancelled')??[];
export interface CanvasDraftBridge{drafts:Draft[];draftIssueIds:Record<string,number>;addDraft:(d:Draft)=>void;newFunction:(fn:Fn,step:Step)=>void;editing:boolean}
export default function CanvasEditor(p:FrameworkProps&{onProjectChange?:(project:ProjectView)=>void;onDraftBridge?:(bridge:CanvasDraftBridge)=>void}){
 const [editSelection,setEditSelection]=useState<FrameworkSelection|null>(null);
 const c=useComposer(),[state,setState]=useState(p.loopState??null),[drafts,setDrafts]=useState<Draft[]>(p.loopState?.drafts??[]),[ready,setReady]=useState(!!p.loopState),[error,setError]=useState(''),[saving,setSaving]=useState(false),[dialog,setDialog]=useState(false),[busy,setBusy]=useState(false),[aiBusy,setAiBusy]=useState(false),[title,setTitle]=useState(''),[body,setBody]=useState(''),[destination,setDestination]=useState('new'),[slug,setSlug]=useState(''),[candidates,setCandidates]=useState<string[]>([]),[slugSource,setSlugSource]=useState<'ai'|'local'|null>(null),[slugNotice,setSlugNotice]=useState(''),[creating,setCreating]=useState<{kind:Draft['kind'];fn?:Fn;step?:Step}|null>(null),[newName,setNewName]=useState('');
 const canvasPositions=useRef<Record<string,[number,number]>>({});
 const positionChanged=useCallback((positions:Record<string,[number,number]>)=>{canvasPositions.current=positions;},[]);
 const history=useRef(createCanvasHistory()).current;
 const current=useRef<Draft[]>(p.loopState?.drafts??[]),chain=useRef<Promise<unknown>>(Promise.resolve()),dialogRef=useRef<HTMLDialogElement>(null),newRef=useRef<HTMLDialogElement>(null),revision=useRef(0),aiRev=useRef(0);
 useEffect(()=>{if(p.loopState)return;let live=true;api.loopState().then(s=>{if(live){setState(s);if(!revision.current){setDrafts(s.drafts??[]);current.current=s.drafts??[];}setReady(true);}},e=>{if(live)setError(String(e));});return()=>{live=false;};},[p.project.root]);
 useEffect(()=>{if(p.loopState){setState(p.loopState);if(!ready&&!revision.current){setDrafts(p.loopState.drafts??[]);current.current=p.loopState.drafts??[];setReady(true);}}},[p.loopState,ready]);
 const write=useCallback((next:Draft[])=>{current.current=next;setDrafts(next);setSaving(true);const rev=++revision.current;chain.current=chain.current.catch(()=>{}).then(()=>api.loopAct({type:'save_drafts',drafts:next})).then(()=>{if(rev===revision.current){setSaving(false);setError('');}},e=>{if(rev===revision.current){setSaving(false);setError(`草稿保存失败：${String(e)}`);}throw e;});void chain.current.catch(()=>{});},[]);
 const persist=useCallback((next:Draft[])=>{const before=current.current;if(JSON.stringify(before)===JSON.stringify(next))return;write(next);history.push({undo:()=>write(before),redo:()=>write(next)});},[write,history]);
 const remove=useCallback((ids:string[])=>persist(current.current.filter(d=>!ids.includes(d.id)&&!(d.kind==='free_link'&&(ids.includes(d.from??'')||ids.includes(d.to??''))))),[persist]);
 const add=useCallback((d:Draft)=>{if(d.kind==='add_call'&&current.current.some(x=>x.kind==='add_call'&&x.fnId===d.fnId&&x.after===d.after))return;const same=current.current.find(x=>x.id===d.id);if(same){persist(current.current.map(x=>x.id===d.id?d:x));return;}const old=current.current.find(x=>x.kind===d.kind&&x.stepKey&&x.stepKey===d.stepKey&&d.kind!=='add'&&d.kind!=='new_fn');persist(old?current.current.map(x=>x===old?{...d,id:old.id,before:old.before}:x):[...current.current,d]);},[persist]);
 const issues=openIssues(state),needs=draftNeeds(drafts,p.project,canvasPositions.current);
 const intents=useMemo(()=>issueIntents(state?.issues??[],state?.prs??[]),[state]);
 const {pending:pendingDrafts,archived:archivedDrafts,draftIssueIds}=useMemo(()=>issueDrafts(state?.issues??[],state?.prs??[]),[state]);
 const visibleDrafts=useMemo(()=>[...pendingDrafts,...drafts],[pendingDrafts,drafts]);
 const editableDraftIds=useMemo(()=>drafts.map(d=>d.id),[drafts]);
 const project=useMemo(()=>projectWithDrafts(p.project,visibleDrafts),[p.project,visibleDrafts]);
 useEffect(()=>{p.onProjectChange?.(project);},[project,p.onProjectChange]);
 const newFunction=useCallback((fn:Fn,step:Step)=>{setCreating({kind:'new_fn',fn,step});setNewName('');},[]);
 useEffect(()=>{p.onDraftBridge?.({drafts:visibleDrafts,draftIssueIds,addDraft:add,newFunction,editing:ready});},[visibleDrafts,draftIssueIds,add,newFunction,ready,p.onDraftBridge]);
 const annotate=useCallback((id:string)=>c.add({kind:'annot',id,label:`补写说明 · ${id.split('#').pop()}`,payload:{fnIds:[id]}}),[c.add]);
 useEffect(()=>{if(dialog)dialogRef.current?.showModal();},[dialog]);useEffect(()=>{if(creating)newRef.current?.showModal();},[creating]);
 const close=()=>{dialogRef.current?.close();setDialog(false);};
 const resetDialogForm=()=>{setDestination('new');setTitle('');setBody('');setSlug('');setCandidates([]);setSlugSource(null);setSlugNotice('');aiRev.current++;};
 async function suggestSlugs(){
  if(aiBusy||busy||!title.trim())return;
  const rev=++aiRev.current;
  setAiBusy(true);setSlugNotice('');setSlugSource(null);setCandidates([]);
  try{
   const cfg=await api.aiConfig().catch(()=>({baseUrl:'',model:'',hasKey:false}));
   const configured=Boolean(cfg.model?.trim()&&cfg.baseUrl?.trim());
   const res=await suggestBranchSlugs({
    title:title.trim(),
    body:body.trim()||needs.map(n=>n.text).join('\n'),
    configured,
    requestSlugs:(t,b)=>api.aiSlugs(t,b),
   });
   if(rev===aiRev.current){
    setCandidates(res.candidates);
    setSlugSource(res.source);
    setSlugNotice(res.notice);
    if(res.candidates[0])setSlug(res.candidates[0]);
   }
  }finally{
   setAiBusy(false);
  }
 }
 async function submit(){if(busy)return;setBusy(true);setError('');try{await chain.current;const result=await api.loopAct(destination==='new'?{type:'create_issue',title:title.trim(),body,slug:slug||undefined,needs}:{type:'append_needs',issueId:Number(destination),body,needs});const issue=destination==='new'?result.issues.at(-1):result.issues.find(i=>i.id===Number(destination));current.current=result.drafts??[];setDrafts(current.current);setState(result);history.clear();close();resetDialogForm();window.dispatchEvent(new Event('vibec:git-initialized'));if(issue)c.add({kind:'issue',id:issue.id,label:`#${issue.id} ${issue.title}`,payload:{}},false);}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <div className="canvas-editor">
 {error&&<div className="ce-error" role="alert">{error}<button onClick={()=>persist(current.current)}>重试保存</button></div>}
 <div className="ce-main"><Framework {...p} project={project} drafts={visibleDrafts} selection={p.selection!==undefined?p.selection:editSelection} onSelect={s=>{setEditSelection(s);p.onSelect?.(s);}} editing={ready} onPositionsChange={positionChanged} editableDraftIds={editableDraftIds} draftIssueIds={draftIssueIds} history={history} onRemoveDrafts={remove} archivedDrafts={archivedDrafts} intents={intents} onDraft={ready?add:undefined} onNewFunction={newFunction} onAnnotate={annotate}/></div>
 {!!drafts.length&&<footer className="ce-tray"><strong>{drafts.length} 处改动</strong><span role="status">{saving?'正在保存…':'草稿已保存'}</span><button disabled={saving||busy} onClick={()=>{window.dispatchEvent(new CustomEvent('vibec:composer-extra',{detail:'## 用户在画布上的自由卡片与草稿需求\n以下是语义需求，请结合函数、步骤及源码位置实现。\n'+needs.map(n=>`- [${n.id}] ${n.text}`).join('\n')}));}}>加入交给 AI</button><button className="ce-primary" disabled={saving||busy} onClick={()=>setDialog(true)}>提交为 issue…</button></footer>}
 {dialog&&<dialog ref={dialogRef} className="ce-dialog" onCancel={e=>{e.preventDefault();if(!busy)close();}}><form onSubmit={e=>{e.preventDefault();void submit();}}><h2>把草稿提交为 issue</h2><p>AI 按需求清单实现，审 PR 时逐条对账。</p><label>提交到<select value={destination} onChange={e=>setDestination(e.target.value)}><option value="new">新建 issue</option>{issues.map(i=><option key={i.id} value={i.id}>#{i.id} {i.title}</option>)}</select></label>{destination==='new'&&<><label>标题<input aria-label="草稿 issue 标题" required value={title} onChange={e=>{setTitle(e.target.value);aiRev.current++;setCandidates([]);setSlugSource(null);setSlugNotice('');}}/></label><div className="ce-candidates"><button type="button" disabled={aiBusy||busy||!title.trim()} onClick={()=>void suggestSlugs()}>{aiBusy?'起名中…':'AI 起名候选'}</button>{slugSource&&<span className={`ce-slug-badge is-${slugSource}`}>{slugSource==='ai'?'AI 建议':'本地建议'}</span>}{candidates.map(x=><button type="button" key={x} className={slug===x?'is-selected':''} onClick={()=>setSlug(x)}>{x}</button>)}<input aria-label="分支短述" value={slug} onChange={e=>setSlug(e.target.value.toLowerCase().replace(/[^a-z0-9-]/g,''))} placeholder="分支短述（可留空，或手动输入）"/></div>{slugNotice&&<p className="ce-slug-notice" role="status">{slugNotice}</p>}</>}<label>自动生成的需求清单</label><ol className="ce-needs">{needs.map(n=><li key={n.id}>{n.text}</li>)}</ol><label>补充说明<textarea value={body} onChange={e=>setBody(e.target.value)}/></label><footer><button type="button" disabled={busy} onClick={close}>取消</button><button type="submit" className="ce-primary" disabled={busy||(destination==='new'&&!title.trim())}>{busy?'提交中…':'提交'}</button></footer></form></dialog>}
 {creating&&<dialog ref={newRef} className="ce-dialog" onCancel={()=>setCreating(null)}><form onSubmit={e=>{e.preventDefault();const name=newName.trim();if(!name)return;const file=creating.fn?.file??p.project.functions.find(f=>!f.library)?.file??'src/main.c';const id=`${file}#${name}`;add({id:crypto.randomUUID(),kind:creating.kind,fnId:creating.fn?.id,stepKey:creating.step?.id,name,after:name,meta:{targetId:id,file}});newRef.current?.close();setCreating(null);}}><h2>从这一步调用新函数</h2><label>名称<input autoFocus required value={newName} onChange={e=>setNewName(e.target.value)}/></label><footer><button type="button" onClick={()=>{newRef.current?.close();setCreating(null);}}>取消</button><button className="ce-primary">保存草稿</button></footer></form></dialog>}
 </div>;
}
