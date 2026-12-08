import { memo, useLayoutEffect, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Background, BaseEdge, Controls, ControlButton, Handle, MarkerType, Panel, Position, ReactFlow, ReactFlowProvider, useReactFlow, useUpdateNodeInternals, useNodesState, type Edge, type EdgeProps, type Node, type NodeProps } from '@xyflow/react';
import { api, type Block, type Draft, type Fn, type LoopState, type ProjectView } from '../api';
import PrBadges from './PrBadges';
import { functionProgress, type FunctionPr } from './progress';
import { blockSteps, BOX_WIDTH, flattenSteps, frameworkModel, functionSummary, hoverHighlights, placeFramework, routeCall, callOwners, FRAMEWORK_VIEW, entryLabel, variableAccess, type FrameworkFilter, type Step } from './frameworkModel';
import { createBlockLoader } from './blockLoader';
import type { RouteBox } from './routing';
import './framework.css';
import { applyStepDrafts, draftLabels, type DraftStep, type ReconcileColor } from './draftModel';

const blockKey=(fn:Fn)=>`${fn.id}:${fn.hash}`;
const loadBlocks=createBlockLoader(id=>api.blocks(id));
export const loadFunctionBlocks=(root:string,fn:Fn)=>loadBlocks(`${root}:${fn.id}:${fn.hash}`,fn.id);
export type FrameworkSelection = {kind:'function';fnId:string} | {kind:'step';fnId:string;step:Step} | {kind:'variable';name:string};
export interface FrameworkProps {
  drafts?:Draft[]; editing?:boolean; colors?:Record<string,ReconcileColor>; intents?:Record<string,string>; onDraft?:(d:Draft)=>void; onNewFunction?:(fn:Fn,step:Step)=>void; onAnnotate?:(id:string)=>void;
  project:ProjectView; focusIds?:string[]; readOnly?:boolean; thumbnail?:boolean; height?:number|string;
  filter?:FrameworkFilter; loopState?:LoopState|null; selected?:string|null; selection?:FrameworkSelection|null;
  onCreate?:(kind:'new_thread'|'new_var')=>void;
  onSelect?:(selection:FrameworkSelection|null)=>void; onOpenFull?:(id:string)=>void;
}
type FunctionData={editing?:boolean;colorState?:ReconcileColor;intent?:string;onDraft?:(d:Draft)=>void;onNewFunction?:(fn:Fn,step:Step)=>void;onAnnotate?:(id:string)=>void;fn:Fn;root:string;storageScope:string;color:string[];creator?:string;previewScale:number;previewFlip:boolean;previewOffset:number;hovered:boolean;expanded:boolean;steps?:Step[];error?:string;prs?:FunctionPr[];focus:boolean;thumbnail:boolean;active:string|null;
  load:()=>void;toggle:()=>void;pick:(step?:Step)=>void;hover:(step?:Step|null)=>void;onRows:(ids:string[],offsets:Record<string,number>)=>void};
type FunctionNode=Node<FunctionData,'function'>;
type VariableData={draftKind?:Draft['kind'];name:string;users:string;pick:()=>void;hover:(on:boolean)=>void;active:boolean};
type AnyNode=FunctionNode|Node<VariableData,'variable'>;
const FunctionBox=memo(({id,data:d,selected}:NodeProps<FunctionNode>)=>{
  const [editor,setEditor]=useState<{step?:Step;add:boolean;text:string}|null>(null);
  const emit=(kind:Draft['kind'],step?:Step,after?:string,index?:number)=>d.onDraft?.({id:crypto.randomUUID(),kind,fnId:id,stepKey:step?.id,before:step?.text,after,index});
  const save=()=>{if(!editor)return;const t=editor.text.trim();if(t&&(editor.add||t!==editor.step?.text))emit(editor.add?'add':'modify',editor.step,t,editor.step?Math.max(0,flattenSteps(d.steps??[]).findIndex(s=>s.id===editor.step!.id)):undefined);setEditor(null);};
  const input=()=><input autoFocus className="fw-inline nodrag nopan" aria-label={editor?.add?'新增步骤白话':'改写步骤白话'} placeholder="随便写一句：这一步要做什么" value={editor?.text??''} onChange={e=>setEditor(v=>v?{...v,text:e.target.value}:v)} onClick={e=>e.stopPropagation()} onBlur={save} onKeyDown={e=>{e.stopPropagation();if(e.key==='Enter')save();if(e.key==='Escape')setEditor(null);}}/>;
  useEffect(()=>{if((d.expanded||d.hovered)&&!d.steps&&!d.error)d.load();},[d.expanded,d.hovered,d.steps,d.error]);
  const visible=useMemo(()=>flattenSteps(d.steps??[]),[d.steps]);
  const boxRef=useRef<HTMLDivElement>(null);
  const rowIds=visible.map(s=>s.id).join('|');
  useLayoutEffect(()=>{const box=boxRef.current;if(!box)return;const report=()=>{const rect=box.getBoundingClientRect(),scale=rect.height/box.offsetHeight||1;const offsets=Object.fromEntries([...box.querySelectorAll<HTMLElement>('[data-step-id]')].map(row=>[row.dataset.stepId!,Math.round((row.getBoundingClientRect().top-rect.top+row.getBoundingClientRect().height/2)/scale-20)]));d.onRows(d.expanded?visible.map(s=>s.id):[],offsets);};report();const observer=new ResizeObserver(report);observer.observe(box);return()=>observer.disconnect();},[id,rowIds,d.expanded]);
  const rows=(steps:Step[],depth=0)=>steps.map((raw,index)=>{const s=raw as DraftStep;return <div key={s.id}>
    <div data-step-id={s.id} className={`fw-step nodrag nopan ${s.block.kind==='if'||s.block.kind==='switch'?'decision':''} ${s.missing?'missing':''} ${d.active===s.id?'selected':''} ${s.draftKind?'draft-'+s.draftKind:''} ${d.colorState?'reconcile-'+d.colorState:''}`} style={{marginLeft:depth*10}} role="button" tabIndex={0} aria-label={`${s.text} · 第 ${s.block.line} 行`} onKeyDown={e=>{if(e.key==='Enter')d.pick(s);}} onClick={e=>{e.stopPropagation();d.pick(s);}} onMouseEnter={()=>d.hover(s)} onMouseLeave={()=>d.hover()}>
      <Handle id={`step:${s.id}`} type="source" position={Position.Right}/>
      {s.draftKind&&<small className="fw-draft-label">{draftLabels[s.draftKind]}</small>}{s.before&&s.before!==s.text&&<del className="fw-before">{s.before}</del>}{editor?.step?.id===s.id&&!editor.add?input():<span className="fw-step-text">{s.block.kind==='loop'&&<span className="fw-loop">↻ </span>}{s.branch&&<small>{s.branch} → </small>}{s.text}</span>}
      {s.missing&&<button className="fw-missing" title="交给 AI 补写" onClick={e=>{e.stopPropagation();d.onAnnotate?.(id);}}>缺说明 · 补写</button>}
      {!!s.calls.length&&<small className="fw-call" title={s.calls.join('、')}>↗ {s.calls.join(' · ')}</small>}
      {d.editing&&<div className="fw-edit-tools" onClick={e=>e.stopPropagation()}>{([['✎','改写这一步'],['↑','上移'],['↓','下移'],['＋','在下面加一步'],['↗','从这一步调用新函数'],['✕','删掉这一步']] as const).map(([symbol,label],i)=><button key={label} title={label} aria-label={label} onClick={()=>{if(i===0)setEditor({step:s,add:false,text:s.text});else if(i===3)setEditor({step:s,add:true,text:''});else if(i===4)d.onNewFunction?.(d.fn,s);else emit(i===5?'delete':'move',s,undefined,Math.max(0,Math.min(steps.length-1,index+(i===1?-1:1))));}}>{symbol}</button>)}</div>}
    </div>{editor?.step?.id===s.id&&editor.add&&<div className="fw-step draft-add">{input()}</div>}{rows(s.children,depth+1)}
  </div>;});
  const toggle=()=>{d.toggle();d.pick();};
  const summary=d.fn.annotation?.summary;
  return <div ref={boxRef} className={`fw-box ${d.expanded?'is-expanded':''} ${selected?'selected':''} ${d.focus?'focus':''} ${d.fn.hash==='draft'?'draft-new':''} ${d.colorState?'reconcile-'+d.colorState:''}`} style={{'--thread-bg':d.color[0],'--thread-border':d.color[1]} as CSSProperties} onClick={e=>{e.stopPropagation();if(!d.expanded)toggle();}} onMouseEnter={()=>d.hover()} onMouseLeave={()=>d.hover(null)}>
    <Handle id="head" type="target" position={Position.Left} style={{top:20}}/><Handle id="access" type="source" position={Position.Right} style={{top:20}}/>
    <div className="fw-header" role="button" tabIndex={0} aria-expanded={d.expanded} onKeyDown={e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();toggle();}}} onClick={e=>{e.stopPropagation();toggle();}}><strong title={d.fn.name}>{d.fn.name}{!d.fn.name.endsWith(')')&&'()'}</strong><small className="fw-entry" title={d.root}>{d.root}</small><div className="fw-badges nodrag nopan" onClick={e=>e.stopPropagation()}><PrBadges prs={d.prs}/>{d.fn.status!=='fresh'&&<i className={`fw-dot ${d.fn.status}`} title={d.fn.status==='stale'?'说明过期':'缺说明'}/>}</div></div>
    <p className={`fw-summary ${summary?.trim()?'':'missing'}`} title={summary||'缺说明'}>{functionSummary(summary)}</p>
    {d.expanded&&<><div className="fw-steps">{d.steps ? d.steps.length?rows(d.steps):<p className="fw-status">没有可展示的逻辑块</p> : d.error?<button className="nodrag" onClick={d.load}>加载失败 · 重试</button>:<p className="fw-status">正在读取逻辑块…</p>}</div>
    {d.editing&&<div className="nodrag nopan">{editor?.add&&!editor.step?input():<button className="fw-add-step" onClick={()=>setEditor({add:true,text:''})}>＋ 加一步</button>}</div>}</>}
    {d.hovered&&!d.expanded&&!d.thumbnail&&<div className={`fw-preview-wrap nodrag nopan nowheel ${d.previewFlip?'flip':''}`} style={{transform:`scale(${d.previewScale})`,top:d.previewOffset}} onClick={e=>e.stopPropagation()}><div className="fw-preview" role="dialog" aria-label={`${d.fn.name} 白话步骤`}><strong>{d.fn.name} · 白话步骤</strong><div className="fw-preview-list">{d.steps?visible.length?visible.map(step=><button key={step.id} className="fw-preview-step" onClick={()=>{d.toggle();d.pick(step);}}><span>{step.block.kind==='if'||step.block.kind==='switch'?'◇':step.block.kind==='loop'?'↻':step.calls.length?'↗':'·'}</span><span>{step.branch&&`${step.branch} → `}{step.text}</span></button>):<p>没有可展示的逻辑块</p>:d.error?<button onClick={d.load}>加载失败 · 重试</button>:<p>正在读取逻辑块…</p>}</div></div></div>}
  </div>;
});
const VariableBox=memo(({data:d}:NodeProps<Node<VariableData,'variable'>>)=><div className={`fw-variable ${d.active?'selected':''} ${d.draftKind?'draft-'+d.draftKind:''}`} role="button" tabIndex={0} onKeyDown={e=>{if(e.key==='Enter')d.pick();}} onClick={d.pick} onMouseEnter={()=>d.hover(true)} onMouseLeave={()=>d.hover(false)}><Handle type="target" position={Position.Left}/>{d.draftKind&&<span className="fw-draft-label">{draftLabels[d.draftKind]}</span>}<strong>{d.name}</strong><small>{d.users}</small></div>);
type RouteData={boxes:RouteBox[];mode?:'read'|'write';offset:number;highlight?:boolean;dim?:boolean;shared?:boolean};
function CallEdge(p:EdgeProps<Edge<RouteData>>) {
  const d=p.data!;
  const local=d.boxes;
  const points=useMemo(()=>routeCall({x:p.sourceX,y:p.sourceY},{x:p.targetX,y:p.targetY},local,(p.sourceX+p.targetX)/2,1,-1,d.offset),[p.sourceX,p.sourceY,p.targetX,p.targetY,local,d.offset]);
  return <BaseEdge id={p.id} path={points.map((a,i)=>`${i?'L':'M'}${a.x},${a.y}`).join(' ')} markerEnd={p.markerEnd} style={{stroke:d.mode==='write'?'#4b739d':d.mode==='read'?'#87709e':d.highlight?'#526b86':'#8291a3',opacity:d.mode?.8:d.highlight?.95:d.dim?.08:d.shared?.10:.28,strokeWidth:d.mode?1.5:d.highlight?2:1,strokeDasharray:d.mode==='read'?'3 5':d.mode==='write'?'8 4':undefined}}/>;
}
const nodeTypes={function:FunctionBox,variable:VariableBox},edgeTypes={call:CallEdge};
function Inner(p:FrameworkProps){
  const {project,readOnly=false}=p,thumbnail=p.thumbnail??(readOnly&&!!p.focusIds),rf=useReactFlow<AnyNode>();
  const [context,setContext]=useState<{x:number;y:number}|null>(null);
  const frameRef=useRef<HTMLDivElement>(null);
  const progress=useMemo(()=>functionProgress(p.loopState??null),[p.loopState]);
  const model=useMemo(()=>frameworkModel(project,{...p.filter,focusIds:p.focusIds,touched:new Set(progress.keys())}),[project,p.filter,p.focusIds,progress]);
  const [expanded,setExpanded]=useState<Map<string,boolean>>(new Map()),[blocks,setBlocks]=useState<Record<string,Block[]>>({}),[errors,setErrors]=useState<Record<string,string>>({});
  const steps=useMemo(()=>Object.fromEntries(project.functions.filter(f=>blocks[blockKey(f)]||f.hash==='draft').map(f=>{
    const drafts=(p.drafts??[]).filter(d=>d.fnId===f.id);
    const link=(ss:Step[]):Step[]=>ss.map(s=>({...s,children:link(s.children),calls:[...s.calls,...drafts.filter(d=>d.kind==='new_fn'&&d.stepKey===s.id).map(d=>String(d.meta?.targetId))]}));
    return [f.id,link(applyStepDrafts(blockSteps(f,blocks[blockKey(f)]??[]),drafts))];
  })),[project,blocks,p.drafts]);
  const [rowOffsets,setRowOffsets]=useState<Record<string,Record<string,number>>>({});
  const [rows,setRows]=useState<Record<string,string[]>>({}),[hover,setHover]=useState<FrameworkSelection|null>(null),[pin,setPin]=useState<FrameworkSelection|null>(null);
  const updateInternals=useUpdateNodeInternals(),pendingRows=useRef<Record<string,string[]>>({}),rowFrame=useRef(0);
  const reportRows=(id:string,ids:string[],offsets:Record<string,number>)=>{setRowOffsets(old=>JSON.stringify(old[id]??{})===JSON.stringify(offsets)?old:{...old,[id]:offsets});pendingRows.current[id]=ids;if(!rowFrame.current)rowFrame.current=requestAnimationFrame(()=>{rowFrame.current=0;const batch=pendingRows.current;pendingRows.current={};setRows(old=>{const changed=Object.entries(batch).filter(([id,ids])=>(old[id]??[]).join('|')!==ids.join('|'));return changed.length?{...old,...Object.fromEntries(changed)}:old;});updateInternals(Object.keys(batch));});};
  useEffect(()=>()=>cancelAnimationFrame(rowFrame.current),[]);
  useEffect(()=>{if(p.selection!==undefined)setPin(p.selection);},[p.selection]);
  const [nodes,setNodes,applyChanges]=useNodesState<AnyNode>([]),[saved,setSaved]=useState(()=>project.layout.views[FRAMEWORK_VIEW]??{});
  const [heights,setHeights]=useState<Map<string,number>>(new Map());
  const onNodesChange=useCallback((changes:Parameters<typeof applyChanges>[0])=>{applyChanges(changes);},[applyChanges]);
  const saveChain=useRef(Promise.resolve());const root=project.root;
  const open=(f:Fn)=>!thumbnail&&(expanded.get(f.id)??false);
  const read=useCallback((f:Fn)=>{if(f.hash==='draft'){setBlocks(old=>({...old,[blockKey(f)]:[]}));return;}setErrors(old=>{if(!old[blockKey(f)])return old;const next={...old};delete next[blockKey(f)];return next;});loadFunctionBlocks(root,f).then(bs=>setBlocks(old=>({...old,[blockKey(f)]:bs})),e=>setErrors(old=>({...old,[blockKey(f)]:String(e)})));},[root]);
  // ??????????????????????????????
  useEffect(()=>{let cancelled=false,cursor=0;const result:Record<string,Block[]>={};const callers=new Set(model.calls.map(c=>c.from));const queue=model.layoutFunctions.filter(f=>callers.has(f.id)&&f.hash!=='draft');
    const worker=async()=>{while(cursor<queue.length){const f=queue[cursor++];try{result[blockKey(f)]=await loadFunctionBlocks(root,f);}catch{/* ??????????????? */}if(cancelled)return;}};
    void Promise.all(Array.from({length:Math.min(4,queue.length)},worker)).then(()=>{if(!cancelled&&Object.keys(result).length)setBlocks(old=>({...old,...result}));});return()=>{cancelled=true;};
  },[model,root]);
  const pick=(s:FrameworkSelection)=>{setPin(s);p.onSelect?.(s);if(thumbnail&&s.kind!=='variable')p.onOpenFull?.(s.fnId);};
  const active=hover??pin;
  const hoveredId=hover&&hover.kind!=='variable'?hover.fnId:null;
  const highlighted=useMemo(()=>hoverHighlights(project.edges,hoveredId),[project.edges,hoveredId]);
  const nearCalls=useMemo(()=>model.calls.map(c=>{const target=project.functions.find(f=>f.id===c.to);const list=flattenSteps(steps[c.from]??[]);const index=list.findIndex(s=>s.calls.some(name=>name===c.to||name===target?.name||name===target?.qual));return {...c,y:(!thumbnail&&(expanded.get(c.from)??false))&&index>=0?rowOffsets[c.from]?.[list[index].id]:undefined,order:index<0?Infinity:index};}).sort((a,b)=>a.order-b.order),[model,project,steps,expanded,rowOffsets,thumbnail]);
  // 结构、块加载和展开改变时重排；拖动后保存的位置始终优先。
  useEffect(()=>{
    const sizes=new Map(model.layoutFunctions.map(f=>[f.id,open(f)?heights.get(f.id)??(94+(flattenSteps(steps[f.id]??[]).length||2)*46):72]));

    const used=new Set(model.functions.flatMap(f=>[...f.globals,...f.writes]));
    const variables=project.globals.filter(v=>used.has(v.name)||p.drafts?.some(d=>d.name===v.name));
    const rect=frameRef.current?.getBoundingClientRect();
    const positions=placeFramework(model,sizes,thumbnail?{}:saved,nearCalls,rect?rect.width/rect.height:1.6,variables.map(v=>({id:`g:${v.name}`,height:92})));
    const byId=new Map(project.functions.map(f=>[f.id,f]));
    const fresh:AnyNode[]=model.functions.map(f=>{const [x,y]=positions[f.id],owner=model.owner.get(f.id)??'other';return {id:f.id,type:'function',position:{x,y},width:BOX_WIDTH,initialWidth:BOX_WIDTH,initialHeight:sizes.get(f.id),dragHandle:'.fw-header',selected:p.selected===f.id,zIndex:hoveredId===f.id?1000:open(f)?10:1,style:{opacity:hoveredId&&!highlighted.has(f.id)?.28:1},
      data:{editing:!readOnly&&!thumbnail&&!!p.onDraft,colorState:p.colors?.[f.id],intent:p.intents?.[f.id],onDraft:p.onDraft,onNewFunction:p.onNewFunction,onAnnotate:p.onAnnotate,fn:f,storageScope:project.root,root:entryLabel(byId.get(owner),project.functions),color:model.colors.get(owner)!,previewScale:1/rf.getZoom(),previewFlip:rf.flowToScreenPosition({x:x+BOX_WIDTH,y}).x+330>(frameRef.current?.getBoundingClientRect().right??innerWidth),previewOffset:Math.min(0,((frameRef.current?.getBoundingClientRect().bottom??innerHeight)-rf.flowToScreenPosition({x,y}).y-410)/rf.getZoom()),creator:project.edges.filter(e=>e.kind==='spawn'&&e.to===f.id).map(e=>byId.get(e.from)?.name).filter(Boolean).join('、'),hovered:hoveredId===f.id,expanded:open(f),steps:steps[f.id],error:errors[blockKey(f)],prs:progress.get(f.id),focus:!!p.focusIds?.includes(f.id),thumbnail,active:active?.kind==='step'?active.step.id:null,
      load:()=>read(f),toggle:()=>{userView.current=true;setHeights(old=>{const next=new Map(old);next.delete(f.id);return next;});setExpanded(new Map([[f.id,!open(f)]]));},pick:(step?:Step)=>pick(step?{kind:'step',fnId:f.id,step}:{kind:'function',fnId:f.id}),hover:(step?:Step|null)=>setHover(step===null?null:step?{kind:'step',fnId:f.id,step}:{kind:'function',fnId:f.id}),onRows:(ids:string[],offsets:Record<string,number>)=>reportRows(f.id,ids,offsets)}};});

    variables.forEach(v=>{const [x,y]=positions[`g:${v.name}`];const users=model.functions.filter(f=>f.globals.includes(v.name)||f.writes.includes(v.name));fresh.push({id:`g:${v.name}`,type:'variable',position:{x,y},width:224,initialHeight:92,draggable:false,data:{draftKind:p.drafts?.filter(d=>(d.kind==='new_var'||d.kind==='del_var')&&d.name===v.name).at(-1)?.kind,name:v.name,users:users.map(f=>`${f.name} ${f.writes.includes(v.name)?'写':'读'}`).join(' · '),active:active?.kind==='variable'&&active.name===v.name,pick:()=>pick({kind:'variable',name:v.name}),hover:on=>setHover(on?{kind:'variable',name:v.name}:null)}});});
    setNodes(old=>fresh.map(n=>{const previous=old.find(x=>x.id===n.id);return previous?{...previous,...n,position:previous.dragging?previous.position:n.position,measured:previous.measured}:n;}));
  },[model,steps,expanded,errors,rows,rowOffsets,saved,progress,p.selected,active,read,heights,p.editing,p.colors,p.intents,p.onDraft,p.onNewFunction,p.onAnnotate]);
  useEffect(()=>{setHeights(old=>{const changed=nodes.filter(n=>n.type==='function'&&n.measured?.height&&old.get(n.id)!==n.measured.height);if(!changed.length)return old;const next=new Map(old);changed.forEach(n=>next.set(n.id,n.measured!.height!));return next;});},[nodes]);
  // 框架图定位：只改变视口，不改变用户布局。
  const lastSelected=useRef<string|null>(null);
  useEffect(()=>{if(p.selected&&p.selected!==lastSelected.current){const n=nodes.find(n=>n.id===p.selected);if(n){lastSelected.current=p.selected;void rf.setViewport({x:48-n.position.x*.9,y:64-n.position.y*.9,zoom:.9},{duration:200});}}},[p.selected,nodes,rf]);
  const initialized=useRef(false),userView=useRef(false);
  const geometry=nodes.map(n=>`${n.id}:${n.position.x}:${n.position.y}:${n.measured?.height??n.initialHeight}`).join('|');
  useEffect(()=>{if(!nodes.length||userView.current&&!thumbnail)return;const timer=setTimeout(()=>{initialized.current=true;void rf.fitView({padding:.1,maxZoom:thumbnail?.8:1});},220);return()=>clearTimeout(timer);},[geometry,thumbnail,rf]);
  const relayout=()=>{setContext(null);userView.current=false;setSaved({});project.layout.views[FRAMEWORK_VIEW]={};initialized.current=false;saveChain.current=saveChain.current.catch(()=>{}).then(()=>api.saveLayout(FRAMEWORK_VIEW,{})).catch(e=>setErrors(old=>({...old,layout:String(e)})));requestAnimationFrame(()=>void rf.fitView({padding:.1,maxZoom:1}));};
  const obstacleGeometry=nodes.map(n=>`${n.position.x}:${n.position.y}:${n.measured?.width??n.width}:${n.measured?.height??n.initialHeight}`).join('|');
  const routeBoxes=useMemo(()=>nodes.map(n=>({...n.position,width:n.measured?.width??n.width??BOX_WIDTH,height:n.measured?.height??n.initialHeight??72})),[obstacleGeometry]);
  const edges=useMemo(()=>{
    const result:Edge<RouteData>[]=[],ids=new Set(nodes.map(n=>n.id));
    const obstacles=(_from:string,_to:string)=>routeBoxes;
    const firstCaller=callOwners(model,nearCalls);
    for(const e of project.edges){if(e.kind!=='call'||!ids.has(e.from)||!ids.has(e.to))continue;
      result.push({id:`call:${e.from}:${e.to}`,source:e.from,target:e.to,sourceHandle:(()=>{const target=project.functions.find(f=>f.id===e.to),step=flattenSteps(steps[e.from]??[]).find(s=>s.calls.some(name=>name===e.to||name===target?.name||name===target?.qual));return step&&(rows[e.from]??[]).includes(step.id)?`step:${step.id}`:'access';})(),targetHandle:'head',type:'call',markerEnd:{type:MarkerType.ArrowClosed,width:10,height:10,color:'#8291a3'},data:{boxes:obstacles(e.from,e.to),offset:0,shared:firstCaller.get(e.to)!==e.from,highlight:!!hoveredId&&(e.from===hoveredId||e.to===hoveredId),dim:!!hoveredId&&e.from!==hoveredId&&e.to!==hoveredId}});
    }
    for(const draft of p.drafts??[]){if(!active||draft.kind!=='new_var'||!draft.name)continue;for(const fnId of Array.isArray(draft.meta?.fnIds)?draft.meta.fnIds:[]){const target=`g:${draft.name}`;if(typeof fnId!=='string'||!ids.has(fnId)||!ids.has(target)||(active.kind==='variable'?active.name!==draft.name:active.fnId!==fnId))continue;result.push({id:`draft-access:${draft.id}:${fnId}`,source:fnId,target,sourceHandle:'access',type:'call',data:{boxes:obstacles(fnId,target),mode:draft.meta?.access==='write'?'write':'read',offset:0}});}}
    if(active){const names=active.kind==='variable'?[active.name]:project.globals.map(v=>v.name);for(const name of names){const target=`g:${name}`;if(!ids.has(target))continue;
      for(const n of nodes){if(n.type!=='function'||(active.kind!=='variable'&&n.id!==active.fnId))continue;
        const ss=active.kind==='step'?[active.step]:flattenSteps(steps[n.id]??[]).filter(s=>s.children.length===0);
        for(const s of ss){const access=variableAccess(s.block.code,name);for(const mode of ['read','write'] as const){if(!access[mode])continue;const visible=(rows[n.id]??[]).includes(s.id);result.push({id:`${mode}:${s.id}:${name}`,source:n.id,target,sourceHandle:visible?`step:${s.id}`:'access',type:'call',data:{boxes:obstacles(n.id,target),mode,offset:0},markerEnd:{type:MarkerType.ArrowClosed,width:10,height:10,color:mode==='write'?'var(--accent)':'var(--ai)'}});}}
      }
    }}
    return result;
  },[project,nodes,steps,rows,active,p.drafts,model,nearCalls]);
  return <div ref={frameRef} className={`framework ${thumbnail?'thumbnail':''}`} style={{height:p.height??'100%'}} aria-label={thumbnail?'框架图缩略图':'函数框架图'}>
    <ReactFlow nodes={nodes} edges={edges} nodeTypes={nodeTypes} edgeTypes={edgeTypes} onNodesChange={onNodesChange} onlyRenderVisibleElements={!p.focusIds} defaultViewport={{x:8,y:5,zoom:.82}} minZoom={.035} maxZoom={2} nodesDraggable={!readOnly&&!thumbnail} nodesConnectable={false} deleteKeyCode={null} zoomOnDoubleClick={false} panOnDrag={[0,1,2]} onPaneContextMenu={e=>{if(readOnly||thumbnail)return;e.preventDefault();const rect=frameRef.current!.getBoundingClientRect();setContext({x:Math.min(e.clientX-rect.left,rect.width-195),y:Math.min(e.clientY-rect.top,rect.height-120)});}} onMoveStart={e=>{if(e)userView.current=true;setContext(null);}} onPaneClick={()=>{setContext(null);setPin(null);setExpanded(new Map());p.onSelect?.(null);}} onNodeDragStop={(_,node)=>{const next={...saved,[node.id]:[node.position.x,node.position.y] as [number,number]};setSaved(next);project.layout.views[FRAMEWORK_VIEW]=next;saveChain.current=saveChain.current.catch(()=>{}).then(()=>api.saveLayout(FRAMEWORK_VIEW,next)).catch(e=>setErrors(old=>({...old,layout:String(e)})));}}>
      <Background gap={18} size={1} color="#c4cdd8"/>{!thumbnail&&<Controls showInteractive={false} position="bottom-right"><ControlButton title="重新排版" aria-label="重新排版" onClick={relayout}>↔</ControlButton></Controls>}
      {errors.layout&&<Panel position="top-left"><span role="alert">布局保存失败：{errors.layout}</span></Panel>}
    </ReactFlow>
    {context&&<div className="fw-context" role="menu" style={{left:context.x,top:context.y}} onKeyDown={e=>{if(e.key==='Escape')setContext(null);}}>{p.onCreate&&<><button role="menuitem" onClick={()=>{setContext(null);p.onCreate?.('new_thread');}}>新建线程 / 中断</button><button role="menuitem" onClick={()=>{setContext(null);p.onCreate?.('new_var');}}>新建共享变量</button></>}<button role="menuitem" onClick={relayout}>重新排版</button></div>}
    {!model.functions.length&&<div className="fw-empty">当前筛选没有匹配的函数</div>}
  </div>;
}
export default function Framework(p:FrameworkProps){return <ReactFlowProvider><Inner key={p.project.root} {...p}/></ReactFlowProvider>;}
