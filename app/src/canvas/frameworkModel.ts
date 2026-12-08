import { layoutNear, type NearCard, type NearCall } from './layoutNear.ts';
import type { Block, Fn, ProjectView } from '../api';
export { routeFlow as routeCall } from './routing.ts';

export interface Step {
  id: string; fnId: string; offset: number; block: Block; text: string; missing: boolean;
  calls: string[]; children: Step[]; branch?: string;
}
/** 草稿引用使用函数 ID + 块相对行号，与现有 annotation.blocks 的键一致。 */
export function blockSteps(fn: Fn, blocks: Block[], branch?: string): Step[] {
  return blocks.map(block => {
    const offset = block.line - fn.line, text = fn.annotation?.blocks?.[String(offset)];
    return { id: `${fn.id}:${offset}`, fnId: fn.id, offset, block, text: text || (block.cond ? `${block.kind} (${block.cond})` : block.code.split('\n')[0]).slice(0, 160), missing: !text,
      calls: block.calls ?? [], branch,
      children: [...blockSteps(fn, block.body ?? []), ...(block.branches ?? []).flatMap(b => blockSteps(fn, b.blocks, b.label))] };
  });
}
export function flattenSteps(steps: Step[]): Step[] { return steps.flatMap(s => [s, ...flattenSteps(s.children)]); }
export function orderedCallIds(fnId: string, steps: Step[], project: Pick<ProjectView, 'functions' | 'edges'>): string[] {
  const targets = new Map(project.functions.map(f => [f.id, f]));
  const calls = [...new Set(project.edges.filter(e => e.kind === 'call' && e.from === fnId).map(e => e.to))];
  const ordered = flattenSteps(steps)
    .slice()
    .sort((a, b) => a.block.line - b.block.line)
    .flatMap(s => (s.calls ?? []).flatMap(name =>
      calls.filter(to => {
        const t = targets.get(to);
        return name === to || name === t?.qual || name === t?.name;
      })
    ));
  const seen = new Set<string>(), result: string[] = [];
  for (const id of [...ordered, ...calls]) {
    if (!seen.has(id) && targets.has(id)) {
      seen.add(id);
      result.push(id);
    }
  }
  return result;
}
// 画布配色固定，独立于应用主题。
export const THREAD_COLORS = Array.from({length:8},(_,i)=>[`var(--fw-t${i}-bg)`,`var(--fw-t${i}-border)`]);
export function functionSummary(summary?: string | null): string {
  if(!summary?.trim())return '缺说明';
  const boundary=/[\u3400-\u9fff]/u.test(summary)?/^.*?(?:[。！？]|\n|$)/u:/^.*?(?:[.!?](?=\s|$)|\n|$)/u;
  const first=summary.trim().match(boundary)?.[0].trim()||summary.trim();
  let text='',width=0;
  for(const c of first){const next=/[^\x00-\xff]/u.test(c)?2:1;if(width+next>60)return text+'…';text+=c;width+=next;}
  return text;
}
export function hoverHighlights(edges: ProjectView['edges'], id: string | null): Set<string> {
  const ids=new Set<string>();if(!id)return ids;ids.add(id);
  for(const e of edges)if(e.kind==='call'&&(e.from===id||e.to===id)){ids.add(e.from);ids.add(e.to);}
  return ids;
}
export const isInterrupt = (fn: Fn) => /(?:IRQHandler|ISR|interrupt)/i.test(fn.name);
export interface FrameworkFilter { threads?: string[]; only?: 'all' | 'changed' | 'missing' | 'findings'; touched?: Set<string>; focusIds?: string[] }
export interface FrameworkModel { functions: Fn[]; owner: Map<string,string>; columns: string[]; columnIndex: Map<string,number>; expanded: Set<string>; layoutFunctions: Fn[]; colors: Map<string,string[]>; calls: NearCall[]; roots:string[] }
export function frameworkModel(project: ProjectView, filter: FrameworkFilter = {}): FrameworkModel {
  const all = project.functions.filter(f => !f.library), byId = new Map(all.map(f=>[f.id,f]));
  const roots = project.threadMap.roots.filter(id => byId.has(id));
  const owner = new Map<string,string>(), colors = new Map<string,string[]>();
  let normalColor=0;
  roots.forEach((root) => { for(const id of project.threadMap.groups[root] ?? []) if(!owner.has(id)) owner.set(id,root);owner.set(root,root);colors.set(root,THREAD_COLORS[isInterrupt(byId.get(root)!)?4:[0,1,2,3,5,6,7][normalColor++%7]]); });
  const calls=project.edges.filter(e=>e.kind==='call'), outgoing=new Map<string,string[]>();
  for(const e of calls){const xs=outgoing.get(e.from)??[];xs.push(e.to);outgoing.set(e.from,xs);}
  const expanded=new Set(roots);
  roots.forEach(id=>(outgoing.get(id)??[]).forEach(to=>{if(byId.has(to))expanded.add(to);}));
  const focus=filter.focusIds ? new Set(filter.focusIds) : null, scope=focus ? new Set(focus):null;
  if(scope&&focus) for(const e of calls) if(focus.has(e.from)||focus.has(e.to)){scope.add(e.from);scope.add(e.to);}
  const issues=new Set(project.findings?.map(f=>f.function).filter(Boolean));
  const functions=all.filter(f=> (!scope||scope.has(f.id)) &&
    (filter.only==='changed' ? filter.touched?.has(f.id) : filter.only==='missing' ? f.status!=='fresh' : filter.only==='findings' ? issues.has(f.id)||project.findings?.some(x=>!x.function&&x.file===f.file&&x.line>=f.line&&x.line<=f.endLine) : true));
  const columns=[...roots,'other'].filter(root=>functions.some(f=>(owner.get(f.id)??'other')===root));
  colors.set('other',THREAD_COLORS[7]);
  // 深度优先让直接被调函数靠近调用者；入口始终置顶。
  const order:Fn[]=[],seen=new Set<string>(), allowed=new Set(functions.map(f=>f.id));
  const visit=(id:string)=>{if(seen.has(id)||!allowed.has(id))return;seen.add(id);order.push(byId.get(id)!);for(const to of outgoing.get(id)??[]) if(!roots.includes(to))visit(to);};
  roots.forEach(visit);functions.forEach(f=>visit(f.id));
  return {calls:calls.map(e=>({from:e.from,to:e.to})),roots,functions:order,layoutFunctions:scope?order:all,owner,columns,columnIndex:new Map([...roots,'other'].map((root,i)=>[root,i])),expanded,colors};
}
export const BOX_WIDTH=224;
export function stepWindow(steps: Step[], expanded=false): {steps:Step[];hidden:number} {
  return {steps:expanded?steps:steps.slice(0,6),hidden:expanded?0:Math.max(0,steps.length-6)};
}
export const FRAMEWORK_VIEW='framework.v4';
export function entryLabel(fn:Fn|undefined, functions:Fn[]):string {
  if(!fn)return '其他函数';
  return functions.filter(f=>f.name===fn.name).length>1?`${fn.name} · ${fn.file}`:fn.name;
}
export function placeFramework(model: FrameworkModel, heights: Map<string,number>, saved: Record<string,[number,number]> = {}, calls=model.calls, aspect=1.6, extraCards:NearCard[]=[]): Record<string,[number,number]> {
  return layoutNear([...model.layoutFunctions.map(f=>({id:f.id,height:heights.get(f.id)??72})),...extraCards],calls,model.roots,saved,aspect);
}
/** 仅报告源码里可定位的标识符访问；不把函数级 writes 伪装成逐步骤事实。 */
export function variableAccess(code: string, name: string): {read:boolean;write:boolean} {
  const clean=code.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'/g,' ');
  const escaped=name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
  const matches=[...clean.matchAll(new RegExp(`\\b${escaped}\\b`,'g'))];
  let read=false,write=false;
  for(const m of matches){const after=clean.slice(m.index!+name.length),before=clean.slice(0,m.index).trimEnd();const simple=/^\s*=(?!=)/.test(after),compound=/^\s*(?:[+*/%&|^-]=|<<=|>>=|\+\+|--)/.test(after)||/(?:\+\+|--)$/.test(before);write ||= simple||compound;read ||= !simple||compound;}
  return {read,write};
}

export function variableAccessSteps(steps:Step[],name:string){
  return flattenSteps(steps).map(step=>({step,...variableAccess(step.block.code,name)})).filter(a=>a.read||a.write);
}

/** 共用函数的主连线所属的调用者映射。 */
export function callOwners(model:FrameworkModel,calls=model.calls):Map<string,string>{
 const allowed=new Set(model.layoutFunctions.map(f=>f.id)),roots=new Set(model.roots),seen=new Set<string>(),owners=new Map<string,string>(),out=new Map<string,string[]>();
 for(const c of calls)if(allowed.has(c.from)&&allowed.has(c.to))out.set(c.from,[...(out.get(c.from)??[]),c.to]);
 const visit=(id:string)=>{if(seen.has(id)||!allowed.has(id))return;seen.add(id);for(const to of out.get(id)??[])if(!seen.has(to)&&!roots.has(to)){owners.set(to,id);visit(to);}};
 model.roots.forEach(visit);model.layoutFunctions.forEach(f=>visit(f.id));return owners;
}
