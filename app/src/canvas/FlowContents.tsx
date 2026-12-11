import { memo, useContext } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { Step } from './frameworkModel';
import type { FlowLayout } from './flowLayout';
import { LodContext } from './lod';

export default memo(function FlowContents({graph, pick, toggle, editing, marker}: {graph: FlowLayout; pick: (s: Step) => void; toggle: (id: string) => void; editing?: boolean; marker: string}) {
 const lod = useContext(LodContext);
 if (lod !== 'full') {
  return <div className="fw-flow fw-flow-lod" style={{width: graph.width, height: graph.height}}>
   {graph.items.filter(n => n.step).map(n => (
    <div key={n.id} className="fw-flow-step-anchor" style={{left: n.x, top: n.y, width: n.w, height: n.shape === 'loop' ? 40 : n.h}}>
     {lod === 'compact' && <div className="fw-lod-step-box" />}
     <Handle id={`step-target:${n.id}`} type="target" position={Position.Left} className="fw-step-handle fw-port-target" isConnectable={editing}/>
     <Handle id={`step-source-left:${n.id}`} type="source" position={Position.Left} className="fw-step-handle fw-port-source" isConnectable={editing}/>
     <Handle id={`step-source:${n.id}`} type="source" position={Position.Right} className="fw-step-handle fw-port-source" isConnectable={editing}/>
     <Handle id={`step-target-right:${n.id}`} type="target" position={Position.Right} className="fw-step-handle fw-port-target" isConnectable={editing}/>
    </div>
   ))}
  </div>;
 }
 return <div className="fw-flow" style={{width: graph.width, height: graph.height}}>
  <svg width={graph.width} height={graph.height} className="fw-flow-lines" aria-hidden="true">
   <defs><marker id={marker} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 0L10 5L0 10Z" fill="#65717f"/></marker></defs>
   {graph.items.filter(n=>n.shape==='loop').map(n=><rect key={n.id} className="fw-loop-frame" x={n.x} y={n.y} width={n.w} height={n.h} rx="8"/>)}
   {graph.edges.map((e,i)=><g key={i}><path d={e.points.map((p,j)=>`${j?'L':'M'}${p.x} ${p.y}`).join(' ')} fill="none" stroke="#65717f" strokeWidth="1.2" markerEnd={`url(#${marker})`}/>{e.label&&<text x={e.points[2].x} y={e.points[2].y-6} textAnchor="middle" className="fw-branch-label"><title>{e.label}</title>{e.label.length>24?e.label.slice(0,23)+'…':e.label}</text>}</g>)}
   {graph.items.filter(n=>n.shape==='decision').map(n=><path key={n.id} d={`M${n.x+n.w/2} ${n.y}L${n.x+n.w} ${n.y+n.h/2}L${n.x+n.w/2} ${n.y+n.h}L${n.x} ${n.y+n.h/2}Z`} className="fw-decision-shape"/>)}
   {graph.items.filter(n=>n.shape==='join'&&n.h>0).map(n=><circle key={n.id} cx={n.x+3} cy={n.y+3} r="2" fill="#65717f"/>)}
  </svg>
  {graph.items.filter(n=>n.step).map(n=><div key={n.id} className={`fw-flow-step ${n.shape} nodrag nopan`} style={{left:n.x,top:n.y,width:n.w,height:n.shape==='loop'?40:n.h}}>
   <button title={n.step!.block.code} onClick={e=>{e.stopPropagation();pick(n.step!);}} onDoubleClick={e=>{e.stopPropagation();if(n.folded)toggle(n.id);}}>
    <span>{n.shape==='loop'?'↻ ':''}{n.step!.text}</span>
    {n.shape!=='loop'&&n.step!.text!==n.step!.block.code&&<code>{n.step!.block.code.split('\n')[0]}</code>}
   </button>
   {n.collapsible&&<button className="fw-deep-expand" aria-label={n.folded?'展开嵌套步骤':'收起嵌套步骤'} onClick={()=>toggle(n.id)}>{n.folded?`展开 ${n.step!.children.length} 步`:'收起'}</button>}
   <Handle id={`step-target:${n.id}`} type="target" position={Position.Left} className="fw-step-handle fw-port-target" isConnectable={editing}/>
   <Handle id={`step-source-left:${n.id}`} type="source" position={Position.Left} className="fw-step-handle fw-port-source" isConnectable={editing}/>
   <Handle id={`step-source:${n.id}`} type="source" position={Position.Right} className="fw-step-handle fw-port-source" isConnectable={editing}/>
   <Handle id={`step-target-right:${n.id}`} type="target" position={Position.Right} className="fw-step-handle fw-port-target" isConnectable={editing}/>
  </div>)}
 </div>;
});
