import { memo, useEffect, useState } from 'react';
import { Handle, NodeResizer, Position, type Node, type NodeProps } from '@xyflow/react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import type { Draft } from '../api';
export interface FreeCardData extends Record<string, unknown> {draft: Draft; editing: boolean; save: (d: Draft) => void}
export type FreeCardNode = Node<FreeCardData,'free'>;
export default memo(function FreeCard({data:d,selected}:NodeProps<FreeCardNode>){
 const [edit,setEdit]=useState(!d.draft.text&&d.editing),[text,setText]=useState(d.draft.text??'');
 useEffect(()=>{setText(d.draft.text??'');},[d.draft.text]);
 const save=()=>{setEdit(false);if(text!==d.draft.text)d.save({...d.draft,text});};
 return <div className="fw-free-card" onDoubleClick={e=>{e.stopPropagation();if(d.editing)setEdit(true);}}>
  <NodeResizer isVisible={selected&&d.editing} minWidth={120} minHeight={80} onResizeEnd={(_,p)=>d.save({...d.draft,x:p.x,y:p.y,w:p.width,h:p.height})}/>
  <Handle type="target" id="target:left" position={Position.Left} isConnectable={d.editing}/>
  <Handle type="source" id="source:right" position={Position.Right} isConnectable={d.editing}/>
  {edit?<textarea autoFocus className="nodrag nopan nowheel" aria-label="自由卡片文字" placeholder="写下需求…" value={text} onChange={e=>setText(e.target.value)} onBlur={save} onKeyDown={e=>{e.stopPropagation();if(e.key==='Escape'){setText(d.draft.text??'');setEdit(false);}if(e.key==='Enter'&&(e.ctrlKey||e.metaKey))save();}}/>:<div className="fw-free-markdown nowheel"><ReactMarkdown remarkPlugins={[remarkGfm]}>{text||'\u00a0'}</ReactMarkdown></div>}
 </div>;
});
