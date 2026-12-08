import type { Step } from './frameworkModel';
export type FlowPoint = {x: number; y: number};
export interface FlowItem {id: string; x: number; y: number; w: number; h: number; shape: 'step' | 'decision' | 'loop' | 'join'; step?: Step; folded?: boolean; collapsible?:boolean}
export interface FlowEdge {from: string; to: string; points: FlowPoint[]; label?: string; back?: boolean}
export interface FlowLayout {width: number; height: number; items: FlowItem[]; edges: FlowEdge[]; entry?: string; exits: string[]; jumps:{id:string;kind:'break'|'continue'}[]}
export function visibleFlowStep(graph:FlowLayout|undefined,id:string):FlowItem|undefined{
 const contains=(ss:Step[]):boolean=>ss.some(s=>s.id===id||contains(s.children));
 return graph?.items.find(n=>n.id===id)??graph?.items.find(n=>n.folded&&n.step&&contains(n.step.children));
}
/** 独立的顺序/分支/循环布局，所有边均为容器内的真实执行顺序。 */
export function layoutFlow(steps: Step[], open: Set<string> = new Set(), depth = 0): FlowLayout {
 const items: FlowItem[] = [], edges: FlowEdge[] = [];
 const jumps:FlowLayout['jumps']=[];
 let width = 240, y = 0, entry: string | undefined, exits: string[] = [];
 const addEdge = (from: string, to: string, label?: string) => {
  const a = items.find(n => n.id === from)!, b = items.find(n => n.id === to)!;
  const start = {x: a.x + a.w / 2, y: a.y + a.h}, end = {x: b.x + b.w / 2, y: b.y};
  edges.push({from, to, label, points: [start, {x: start.x, y: (start.y + end.y) / 2}, {x: end.x, y: (start.y + end.y) / 2}, end]});
 };
 for (const step of steps.filter(s => !('draftKind' in s && s.draftKind === 'delete'))) {
  const composite = ['if', 'switch', 'loop'].includes(step.block.kind), folded = composite && depth >= 2 && !open.has(step.id);
  let partWidth = 240, partHeight = 64;
  const decision=['if', 'switch'].includes(step.block.kind);
  if(decision)partHeight=88;
  const item: FlowItem = {id: step.id, x: 0, y, w: 240, h: partHeight, shape: decision ? 'decision' : 'step', step, folded, collapsible:composite&&depth>=2};
  const previous = exits;
  if (!entry) entry = step.id;
  items.push(item);
  if (composite && !folded && step.block.kind !== 'loop') {
   item.h = 88;
   const groups = new Map<string, Step[]>();
   for (const child of step.children) { const label = child.branch === '否则' ? '否' : child.branch ?? '是'; groups.set(label, [...(groups.get(label) ?? []), child]); }
   // 没有 else 的判断仍需显示跳过该分支的「否」路径。
   if (step.block.kind === 'if' && ![...groups.keys()].some(k => k === '否')) groups.set('否', []);
   if (!groups.size) groups.set('是', []);
   const branches = [...groups].map(([label, children]) => ({label, graph: layoutFlow(children, open, depth + 1)}));
   partWidth = Math.max(240, branches.reduce((n, b) => n + b.graph.width, 0) + (branches.length - 1) * 32);
   item.x = (partWidth - item.w) / 2;
   partHeight = 88 + 48 + Math.max(0, ...branches.map(b => b.graph.height)) + 36;
   const join = {id: `${step.id}:join`, x: partWidth / 2 - 3, y: y + partHeight - 6, w: 6, h: 6, shape: 'join' as const}; items.push(join);
   let x = 0, live = false;
   for (const {label, graph} of branches) {
    jumps.push(...graph.jumps);
    items.push(...graph.items.map(n => ({...n, x: n.x + x, y: n.y + y + 136})));
    edges.push(...graph.edges.map(e => ({...e, points: e.points.map(p => ({x: p.x + x, y: p.y + y + 136}))})));
    if (graph.entry) { addEdge(step.id, graph.entry, label); for (const end of graph.exits) { addEdge(end, join.id); live = true; } }
    else { const start = {x: item.x + item.w / 2, y: y + item.h}; edges.push({from: step.id, to: join.id, label, points: [start, {x: x + graph.width / 2, y: start.y + 24}, {x: x + graph.width / 2, y: join.y - 12}, {x: join.x + 3, y: join.y}]}); live = true; }
    x += graph.width + 32;
   }
   exits = live ? [join.id] : [];
  } else if (step.block.kind === 'loop' && !folded) {
   const body = layoutFlow(step.children, open, depth + 1); partWidth = body.width + 64; partHeight = body.height + 128;
   item.shape = 'loop'; item.w = partWidth; item.h = partHeight;
   items.push(...body.items.map(n => ({...n, x: n.x + 24, y: n.y + y + 56})));
   edges.push(...body.edges.map(e => ({...e, points: e.points.map(p => ({x: p.x + 24, y: p.y + y + 56}))})));
   const head = {id: `${step.id}:head`, x: partWidth / 2 - 3, y: y + 38, w: 6, h: 6, shape: 'join' as const};
   const exit = {id: `${step.id}:exit`, x: partWidth / 2 - 3, y: y + partHeight, w: 6, h: 0, shape: 'join' as const}; items.push(head, exit);
   if (body.entry) addEdge(head.id, body.entry);
   for(const jump of body.jumps){
    const n=items.find(n=>n.id===jump.id)!;
    if(jump.kind==='break')addEdge(jump.id,exit.id,'跳出');
    else edges.push({from:jump.id,to:head.id,back:true,points:[{x:n.x+n.w,y:n.y+n.h/2},{x:partWidth-16,y:n.y+n.h/2},{x:partWidth-16,y:head.y+3},{x:head.x+6,y:head.y+3}]});
   }
   for (const end of body.exits.length ? body.exits : body.entry ? [] : [head.id]) {
    const n = items.find(n => n.id === end)!; edges.push({from: end, to: head.id, back: true, points: [{x: n.x + n.w / 2, y: n.y + n.h}, {x: n.x + n.w / 2, y: y + partHeight - 24}, {x: partWidth - 16, y: y + partHeight - 24}, {x: partWidth - 16, y: head.y + 3}, {x: head.x + 6, y: head.y + 3}]});
   }
   edges.push({from: head.id, to: exit.id, label: '结束', points: [{x: head.x, y: head.y + 3}, {x: 12, y: head.y + 3}, {x: 12, y: exit.y - 8}, {x: exit.x + 3, y: exit.y}]});
   exits = [exit.id];
  } else {
   const jump=/^(break|continue)\b/.exec(step.block.code.trim());
   if(step.block.kind==='jump'&&jump)jumps.push({id:step.id,kind:jump[1] as 'break'|'continue'});
   exits=step.block.kind === 'return' || /^(?:break|continue|throw)\b/.test(step.block.code.trim()) ? [] : [step.id];
  }
  // 宽度增长时保持之前的流程在同一条中轴线上。
  if (partWidth > width) { const dx = (partWidth - width) / 2; for (const n of items) if (n.y < y) n.x += dx; for (const e of edges) if (e.points.every(p => p.y < y)) e.points.forEach(p => p.x += dx); width = partWidth; }
  if (partWidth < width) { const dx = (width - partWidth) / 2; for (const n of items) if (n.y >= y) n.x += dx; for (const e of edges) if (e.points.every(p => p.y >= y)) e.points.forEach(p => p.x += dx); }
  for (const from of previous) addEdge(from, step.id);
  y += partHeight + 36;
 }
 return {width, height: Math.max(0, y - 36), items, edges, entry, exits,jumps};
}
