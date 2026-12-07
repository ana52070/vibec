// PR 审阅页内嵌的小画布：只画被改函数 + 直接调用者/被调用者 + 涉及的共享变量。
// 接口由主代理约定，画布任务负责实现；循环页面任务只按此接口引用。
import type { ProjectView } from '../api';
import { useMemo } from 'react';
import { Background, Controls, Handle, Panel, Position, ReactFlow, type Node, type NodeProps } from '@xyflow/react';
import EmptyState from '../ui/EmptyState';
import { buildMiniGraph } from './miniGraph';

export interface MiniCanvasProps {
  project: ProjectView | null;
  /** 被这次 PR 改动的函数 id（SmallPr.touchedFunctions / Changes.functions[].id） */
  focusIds: string[];
  /** 打开完整画布并定位到该函数 */
  onOpenFull: (fnId: string) => void;
  height?: number;
}

type MiniNode = Node<{ title: string; summary?: string; focus?: boolean; variable?: boolean; lane?: boolean }>;
function MiniCard({ data }: NodeProps<MiniNode>) {
  return <div className={`mini-card ${data.focus ? 'is-focus' : ''} ${data.variable ? 'is-variable' : ''}`}>
    <Handle type="target" position={Position.Top} /><strong>{data.title}</strong>
    {data.summary && <p>{data.summary}</p>}<Handle type="source" position={Position.Bottom} />
  </div>;
}
function MiniLane({ data }: NodeProps<MiniNode>) { return <div className="mini-lane-title">{data.title}</div>; }
const nodeTypes = { mini: MiniCard, lane: MiniLane };

export default function MiniCanvas({ project, focusIds, onOpenFull, height = 280 }: MiniCanvasProps) {
  const graph = useMemo(() => buildMiniGraph(project, focusIds), [project, focusIds]);
  const { nodes, edges } = useMemo(() => {
    const focus = new Set(focusIds), nodes: MiniNode[] = [];
    graph.lanes.forEach((lane, column) => {
      nodes.push({ id: `lane:${lane.id}`, type: 'lane', position: { x: column * 268, y: 0 }, data: { title: lane.title, lane: true }, style: { width: 248, height: 52 + lane.functions.length * 100 }, selectable: false });
      lane.functions.forEach((fn, row) => nodes.push({ id: fn.id, type: 'mini', position: { x: column * 268 + 12, y: 40 + row * 100 }, data: { title: fn.name, summary: fn.annotation?.summary, focus: focus.has(fn.id) } }));
    });
    const y = 76 + Math.max(0, ...graph.lanes.map(l => l.functions.length)) * 100;
    graph.variables.forEach((v, i) => nodes.push({ id: `var:${v.file}:${v.name}`, type: 'mini', position: { x: i * 244, y }, data: { title: v.name, summary: `共享变量 · ${v.ty}`, variable: true } }));
    const edges = [
      ...graph.calls.map((e, i) => ({ id: `call:${i}`, source: e.from, target: e.to, style: { stroke: 'var(--rule-strong)' } })),
      ...graph.accesses.map((a, i) => ({ id: `access:${i}`, source: a.mode === 'write' ? a.fnId : a.variableId, target: a.mode === 'write' ? a.variableId : a.fnId, label: a.mode === 'write' ? '写' : '读', style: { stroke: 'var(--rule-strong)', strokeDasharray: a.mode === 'read' ? '4 4' : undefined }, labelStyle: { fill: 'var(--mute)', fontSize: 11 }, labelBgStyle: { fill: 'var(--surface)' } })),
    ];
    return { nodes, edges };
  }, [graph, focusIds]);
  if (!graph.functions.length) return <div className="mini-empty"><EmptyState title="暂无函数改动" description={!project ? '打开项目后查看关联画布' : '这次 PR 尚未关联项目中的函数'} /></div>;
  return <div className="mini-canvas" style={{ height }} aria-label="PR 关联函数画布">
    <ReactFlow key={nodes.map(n => n.id).join('|')} nodes={nodes} edges={edges} nodeTypes={nodeTypes} fitView fitViewOptions={{ padding: .15, maxZoom: 1 }} minZoom={.15} maxZoom={2} nodesDraggable={false} nodesConnectable={false} deleteKeyCode={null} zoomOnDoubleClick={false} onNodeClick={(_, node) => { if (!node.data.variable && !node.data.lane) onOpenFull(node.id); }}>
      <Background gap={20} size={1} color="var(--rule)" /><Controls showInteractive={false} />
      <Panel position="top-right"><button className="mini-open" onClick={() => onOpenFull(graph.functions.find(f => focusIds.includes(f.id))!.id)}>在完整画布中打开</button></Panel>
    </ReactFlow>
  </div>;
}
