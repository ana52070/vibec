import type { ProjectView } from '../api';
import { FRAMEWORK_VIEW } from './frameworkModel.ts';

export interface ProgramPage { key:string; label:string; roots:string[]; ids:Set<string> }
export interface PageState { positions:Record<string,[number,number]>; expanded:string[]; expandedTools:string[]; viewport?:{x:number;y:number;zoom:number} }

export function splitPageLabel(label: string): { name: string; file: string } {
  const idx = label.indexOf(' · ');
  if (idx < 0) return { name: label, file: '' };
  return { name: label.slice(0, idx), file: label.slice(idx + 3) };
}

const interrupt=(name:string)=>/(?:IRQHandler|ISR|interrupt|(?:SysTick|HardFault|PendSV)_Handler)/i.test(name);
const secondary=(file:string)=>{
  const parts=file.replaceAll('\\','/').split('/');
  const dirTest=parts.slice(0,-1).some(d=>/^(?:tests?|spec|examples?)$/i.test(d));
  const fileTest=/test/i.test(parts.at(-1)??'');
  return dirTest||fileTest;
};

export function programPages(project:ProjectView):ProgramPage[]{
  const all=project.functions.filter(f=>!f.library),byId=new Map(all.map(f=>[f.id,f]));
  const edges=[...project.edges,...(project.threadMap.edges??[])].filter(e=>e.kind==='call'||e.kind==='spawn');
  const out=new Map<string,string[]>();
  for(const e of edges){const list=out.get(e.from)??[];list.push(e.to);out.set(e.from,list);}
  let entries=all.filter(f=>f.name==='main');
  if(!entries.length){
    const spawned=new Set(edges.filter(e=>e.kind==='spawn').map(e=>e.to));
    entries=all.filter(f=>project.threadMap.roots.includes(f.id)&&!spawned.has(f.id)&&!interrupt(f.name));
  }
  if(!entries.length&&all.length)entries=[all[0]];
  entries.sort((a,b)=>Number(secondary(a.file))-Number(secondary(b.file)));
  const entryIds=new Set(entries.map(f=>f.id));
  const reach=(start:string,ids:Set<string>)=>{
    const queue=[start];
    while(queue.length){
      const id=queue.shift()!;
      if(ids.has(id)||!byId.has(id)||(entryIds.has(id)&&id!==start))continue;
      ids.add(id);
      queue.push(...(out.get(id)??[]));
    }
  };
  const pages=entries.map(f=>{
    const ids=new Set<string>();
    reach(f.id,ids);
    return {key:f.id,label:`${f.name} · ${f.file}`,roots:[] as string[],ids};
  });
  for(const f of all.filter(f=>interrupt(f.name))){
    if(!pages.some(p=>p.ids.has(f.id))&&pages[0])reach(f.id,pages[0].ids);
  }
  for(const page of pages){
    page.roots=[page.key,...project.threadMap.roots.filter(id=>id!==page.key&&page.ids.has(id))];
  }
  const assigned = new Set(pages.flatMap(page => [...page.ids]));
  const unassigned = all.filter(fn => !assigned.has(fn.id));
  if (unassigned.length) {
    const ids = new Set(unassigned.map(fn => fn.id));
    pages.push({ key: '@unassigned', label: '未归属入口的函数', ids,
      roots: project.threadMap.roots.filter(id => ids.has(id)) });
  }
  return pages;
}

export function pageForFunction(pages:ProgramPage[],fnId:string):ProgramPage|undefined{
  return pages.find(p=>p.ids.has(fnId));
}

export function pageProject(project:ProjectView,page:ProgramPage):ProjectView{
  const groups=Object.fromEntries(
    page.roots
      .filter(r=>project.threadMap.groups[r])
      .map(r=>[r,project.threadMap.groups[r].filter(id=>page.ids.has(id))])
  );
  return {
    ...project,
    functions:project.functions.filter(f=>page.ids.has(f.id)),
    edges:project.edges.filter(e=>page.ids.has(e.from)&&page.ids.has(e.to)),
    threadMap:{...project.threadMap,roots:page.roots,groups},
  };
}

export function readPageState(project:ProjectView,key:string):PageState{
  const views = project.layout.views as unknown as Record<string, Record<string, PageState> | undefined>;
  const value = views[FRAMEWORK_VIEW]?.[key];
  if(!value||Array.isArray(value)||typeof value!=='object'||!value.positions||Array.isArray(value.positions)){
    return {positions:{},expanded:[],expandedTools:[]};
  }
  return {
    positions:value.positions,
    expanded:Array.isArray(value.expanded)?value.expanded:[],
    expandedTools:Array.isArray(value.expandedTools)?value.expandedTools:[],
    ...(value.viewport?{viewport:value.viewport}:{}),
  };
}
