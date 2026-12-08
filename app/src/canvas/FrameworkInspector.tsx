import { useEffect, useState } from 'react';
import { api, type Answer, type Fn, type LoopState, type ProjectView } from '../api';
import QuestionBox from '../QuestionBox';
import { blockSteps, flattenSteps, variableAccess, type Step } from './frameworkModel';
import { loadFunctionBlocks, type FrameworkSelection } from './Framework';
import PrBadges from './PrBadges';
import { functionProgress } from './progress';

function Source({file,from,to,version}:{file:string;from:number;to:number;version:number}){
 const [source,setSource]=useState<string|null>(null),[error,setError]=useState('');
 useEffect(()=>{let live=true;setSource(null);setError('');if(from>0&&file)api.readFile(file).then(s=>{if(live)setSource(s);},e=>{if(live)setError(String(e));});return()=>{live=false;};},[file,from,version]);
 if(from<=0)return <p className="fw-ins-muted">草稿步骤</p>;
 const lines=source?.split(/\r?\n/),start=Math.max(1,from-3),end=Math.min(lines?.length??0,to+3);
 return error?<p role="alert">读取失败：{error}</p>:lines?<div className="fw-source" aria-label="对应源代码">{lines.slice(start-1,end).map((text,i)=><div key={start+i} className={start+i>=from&&start+i<=to?'hi':''}><b>{start+i}</b><code>{text||' '}</code></div>)}</div>:<p className="fw-ins-muted">读取源码…</p>;
}
interface Props{
 project:ProjectView;selection:FrameworkSelection;version:number;loopState?:LoopState|null;
 note:string;onNote:(text:string)=>void;answer?:Answer;onAnswer:(a:Answer|null)=>void;
 onClose:()=>void;onOpen:(file:string,line:number)=>void;onSelect:(s:FrameworkSelection)=>void;onAnnotate:(id:string)=>void;
}
export default function FrameworkInspector(p:Props){
 const {project,selection,version,onOpen,onSelect}=p;
 const fn=selection.kind==='variable'?undefined:project.functions.find(f=>f.id===selection.fnId);
 const step=selection.kind==='step'?selection.step:undefined;
 const variable=selection.kind==='variable'?project.globals.find(v=>v.name===selection.name):undefined;
 const name=fn?.name??(selection.kind==='variable'?selection.name:'新函数');
 const file=fn?.file??variable?.file??'',line=step?.block.line??fn?.line??variable?.line??0;
 const [note,setNote]=useState(p.note),[noteOpen,setNoteOpen]=useState(false);
 useEffect(()=>{setNote(p.note);setNoteOpen(false);},[name,p.note]);
 const roots=fn?project.threadMap.roots.filter(r=>r===fn.id||project.threadMap.groups[r]?.includes(fn.id)):[];
 const related=(direction:'in'|'out')=>fn?project.edges.filter(e=>e.kind==='call'&&(direction==='in'?e.to:e.from)===fn.id).map(e=>direction==='in'?e.from:e.to):[];
 const functions=(ids:string[])=>[...new Set(ids)].map(id=>{const f=project.functions.find(f=>f.id===id);return f?<button key={id} onClick={()=>onSelect({kind:'function',fnId:id})}>{f.name}</button>:null;});
 const vars=(names:string[])=>[...new Set(names)].map(name=><button key={name} onClick={()=>onSelect({kind:'variable',name})}>{name}</button>);
 const findings=project.findings?.filter(f=>fn?f.function===fn.id||!f.function&&f.file===fn.file&&f.line>=fn.line&&f.line<=fn.endLine:f.related?.includes(`g:${name}`))??[];
 const readers=project.functions.filter(f=>f.globals.includes(name)),writers=project.functions.filter(f=>f.writes.includes(name));
 const relationRows=fn?[
   ['调用',functions(related('out'))],['被调',functions(related('in'))],['读',vars(fn.globals)],['写',vars(fn.writes)],
 ]:[['读',functions(readers.map(f=>f.id))],['写',functions(writers.map(f=>f.id))]];
 return <aside className="fw-inspector" aria-label="画布检查器">
   <header className="fw-ins-top"><div className="fw-ins-title"><strong>{name}</strong><button aria-label="关闭检查器" onClick={p.onClose}>×</button></div>
   {file&&<button className="fw-ins-location" title={file} onClick={()=>onOpen(file,line)}>{file}:{line}</button>}
   <div className="fw-ins-tags">{fn&&<span>{({fresh:'说明最新',stale:'说明过期',missing:'说明缺失'})[fn.status]}</span>}{roots.map(id=><span key={id}>{project.functions.find(f=>f.id===id)?.name}</span>)}{variable&&<span>{variable.ty}</span>}{fn&&<PrBadges prs={functionProgress(p.loopState??null).get(fn.id)}/>}</div></header>
   <section><h3>{step?'这一步':fn?'函数说明':'共享变量'}{fn&&<small>{step&&'draftKind' in step?'你的说法':step?.missing?'源码摘要':'AI 说法'}</small>}</h3><p>{step?.text??fn?.annotation?.summary??(fn?'尚无白话说明':variable?.ty??name)}</p>
   <div className="fw-ins-actions">{fn&&<button onClick={()=>p.onAnnotate(fn.id)}>✎ 交给 AI 补写</button>}{file&&line>0&&<button onClick={()=>onOpen(file,line)}>↗ 在编辑器打开</button>}<details><summary aria-label="更多操作">⋯</summary><div><button onClick={()=>void navigator.clipboard.writeText(fn?.id??`g:${name}`)}>复制 ID</button>{!noteOpen&&!p.note&&<button onClick={()=>setNoteOpen(true)}>添加笔记</button>}</div></details></div></section>
   {file&&<section><h3>源码</h3><Source file={file} from={line} to={step?.block.endLine??fn?.endLine??line} version={version}/></section>}
   <section><h3>关系</h3><dl className="fw-relations">{relationRows.map(([label,values])=><div key={String(label)}><dt>{label}</dt><dd>{Array.isArray(values)&&values.some(Boolean)?values:<span className="fw-ins-muted">—</span>}</dd></div>)}</dl></section>
   {(p.note||noteOpen)&&<section><h3>笔记</h3><textarea aria-label="画布笔记" placeholder="写下笔记…" value={note} onChange={e=>setNote(e.target.value)} onBlur={()=>{if(note!==p.note)p.onNote(note);}}/></section>}
   {fn&&(fn.annotation?.note||p.answer)&&<section><h3>问答</h3><QuestionBox fn={fn} answer={p.answer} onAnswer={p.onAnswer}/></section>}
   {!!findings.length&&<section><h3>代码检查</h3>{findings.map((f,i)=><button key={i} className="fw-ins-finding" onClick={()=>onOpen(f.file,f.line)}><span>{f.rule} · {f.line}</span>{f.message}</button>)}</section>}
   {selection.kind==='variable'&&<VariableSteps project={project} name={name} onSelect={onSelect}/>}
 </aside>;
}

export function VariableSteps({project,name,onSelect}:{project:ProjectView;name:string;onSelect:(s:FrameworkSelection)=>void}) {
  const [entries,setEntries]=useState<{fn:Fn;step:Step;read:boolean;write:boolean}[]>([]),[error,setError]=useState(''),[loading,setLoading]=useState(true);
  useEffect(()=>{let disposed=false;setEntries([]);setError('');setLoading(true);const users=project.functions.filter(f=>!f.library&&(f.globals.includes(name)||f.writes.includes(name)));let index=0;const worker=async()=>{while(index<users.length&&!disposed){const fn=users[index++];try{const steps=flattenSteps(blockSteps(fn,await loadFunctionBlocks(project.root,fn)));if(!disposed)setEntries(old=>[...old,...steps.filter(s=>!s.children.length).flatMap(step=>{const a=variableAccess(step.block.code,name);return a.read||a.write?[{fn,step,...a}]:[];})]);}catch(e){if(!disposed)setError(String(e));}}};void Promise.all(Array.from({length:Math.min(4,users.length)},worker)).then(()=>{if(!disposed)setLoading(false);});return()=>{disposed=true;};},[project,name]);
  return <section className="fw-variable-steps"><div className="ins-h">相关步骤</div>{entries.map(e=><button key={e.step.id} onClick={()=>onSelect({kind:'step',fnId:e.fn.id,step:e.step})}><strong>{e.write?'写':''}{e.read?' / 读':''} · {e.fn.name}:{e.step.block.line}</strong><br/>{e.step.text}</button>)}{loading&&<p>读取相关函数…</p>}{!loading&&!entries.length&&<p>没有可定位的直接读写步骤</p>}{error&&<p role="alert">部分函数读取失败：{error}</p>}</section>;
}
