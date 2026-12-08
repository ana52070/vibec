import type { Draft, Fn, Need, ProjectView } from '../api';
import type { ElkNode } from 'elkjs/lib/elk-api';
import type { Point } from './routing';

export const SMALL_TOOL_MAX_PROJECT_CALLS = 0;
export const SMALL_TOOL_MAX_SHARED_WRITES = 0;
export const TOOL_EXPANSION_VIEW = 'framework.v4.tools';
export const TREE_GAP = 64;
export const CARD_WIDTH = 224;
export const DEFAULT_CARD_HEIGHT = 85;
export const CHAIN_GAP_X = 64;
export const CHAIN_GAP_Y = 32;
export const TREE_PAD_X = 16;
export const TREE_PAD_TOP = 36;
export const TREE_PAD_BOTTOM = 16;

export interface CallInstance { id:string; fn:Fn; tree:string; reference:boolean; primaryId:string; tools:Fn[]; children:string[]; width?:number }
export interface CallEdge { id:string; from:string; to:string; kind:'call'|'then'; parent?:string; callerFnId?:string; draft?:boolean }
export interface CallForest { nodes:CallInstance[]; edges:CallEdge[]; trees:{id:string;entry:Fn}[] }
export interface ForestOptions { visibleIds?:Set<string>; protectedIds?:Set<string>; expandedTools?:Set<string>; callOrder?:Record<string,string[]>; uniqueFunctions?:boolean }
export interface ForestLayout { positions:Record<string,[number,number]>; routes:Record<string,Point[]>; trees:{id:string;x:number;y:number;width:number;height:number}[]; elapsed:number }

export function protectedFunctionIds(touched:Iterable<string>,drafts:Draft[],needs:Need[]):Set<string>{
  const ids=new Set(touched);
  for(const d of [...drafts,...needs]){
    if(d.fnId)ids.add(d.fnId);if(d.after)ids.add(d.after);
    if('meta' in d){if(typeof d.meta?.targetId==='string')ids.add(d.meta.targetId);
      for(const id of Array.isArray(d.meta?.fnIds)?d.meta.fnIds:[])if(typeof id==='string')ids.add(id);}
  }
  return ids;
}

export function instanceCallEdge(forest:CallForest,from:string,toFn:string){
  const source=forest.nodes.find(n=>n.id===from)?.primaryId;
  const targets=new Set(forest.nodes.filter(n=>n.fn.id===toFn).map(n=>n.id));
  return forest.edges.find(e=>(e.parent===source||e.from===source)&&targets.has(e.to));
}

export function isSmallTool(fn:Fn, project:Pick<ProjectView,'functions'|'edges'|'threadMap'>, protectedIds:Set<string>):boolean {
  if(fn.library||fn.threadEntry||project.threadMap.roots.includes(fn.id)||protectedIds.has(fn.id)||fn.writes.length>SMALL_TOOL_MAX_SHARED_WRITES)return false;
  const local=new Set(project.functions.filter(f=>!f.library).map(f=>f.id));
  return project.edges.filter(e=>e.kind==='call'&&e.from===fn.id&&local.has(e.to)).length<=SMALL_TOOL_MAX_PROJECT_CALLS;
}

/** 同一调用者内重复调用只保留首次出现的一张卡；不同调用者调用同一函数时才生成引用卡。连线按顺序链组织：父→首子（call）+ 兄弟间（then）。 */
export function buildCallForest(project:ProjectView, options:ForestOptions={}):CallForest {
  const all=project.functions.filter(f=>!f.library),byId=new Map(all.map(f=>[f.id,f]));
  const allowed=new Set(all.filter(f=>!options.visibleIds||options.visibleIds.has(f.id)).map(f=>f.id));
  const out=new Map<string,string[]>();
  for(const e of project.edges)if(e.kind==='call'&&allowed.has(e.from)&&allowed.has(e.to)){
    const list=out.get(e.from)??[];if(!list.includes(e.to))list.push(e.to);out.set(e.from,list);
  }
  for(const [from,order] of Object.entries(options.callOrder??{})){
    const targets=out.get(from)??[],ordered=[...new Set(order.filter(id=>targets.includes(id)))];
    out.set(from,[...ordered,...targets.filter(id=>!ordered.includes(id))]);
  }
  const protectedIds=options.protectedIds??new Set<string>();
  const tools=new Set(all.filter(f=>isSmallTool(f,project,protectedIds)).map(f=>f.id));
  const forest:CallForest={nodes:[],edges:[],trees:[]},primary=new Map<string,string>(),reached=new Set<string>();
  const rootIds=project.threadMap.roots.filter(id=>allowed.has(id));
  // 线程入口始终拥有主卡片；其它树中的调用成为就地引用。
  rootIds.forEach(id=>primary.set(id,`${encodeURIComponent(id)}@root`));
  const visit=(fnId:string,tree:string,parent?:string,index=0):string=>{
    const fn=byId.get(fnId)!,id=parent?`${encodeURIComponent(fnId)}@${parent}/${index}`:`${encodeURIComponent(fnId)}@root`;
    const previous=primary.get(fnId),reference=!!previous&&previous!==id;
    if(!previous)primary.set(fnId,id);reached.add(fnId);
    const node:CallInstance={id,fn,tree,reference,primaryId:primary.get(fnId)!,tools:[],children:[]};forest.nodes.push(node);
    if(reference)return id;
    const occurrences=new Map<string,number>();
    for(const to of out.get(fnId)??[]){
      const i=occurrences.get(to)??0;occurrences.set(to,i+1);
      if(tools.has(to)){
        if(!node.tools.some(f=>f.id===to))node.tools.push(byId.get(to)!);
        reached.add(to);if(!options.expandedTools?.has(to))continue;
      }
      const child=visit(to,tree,id,i);
      node.children.push(child);
    }
    if(node.children.length){
      forest.edges.push({id:`call:${id}:${node.children[0]}`,from:id,to:node.children[0],kind:'call',parent:id,callerFnId:fnId});
      for(let k=1;k<node.children.length;k++){
        forest.edges.push({id:`then:${id}:${node.children[k-1]}:${node.children[k]}`,from:node.children[k-1],to:node.children[k],kind:'then',parent:id,callerFnId:fnId});
      }
    }
    return id;
  };
  const addTree=(id:string)=>{forest.trees.push({id,entry:byId.get(id)!});visit(id,id);};
  rootIds.forEach(addTree);
  // 无调用者的剩余函数先作为入口，避免文件枚举顺序制造额外引用树。
  const incoming=new Set([...out.values()].flat());
  all.filter(f=>allowed.has(f.id)&&!incoming.has(f.id)&&!reached.has(f.id)).forEach(f=>{if(!reached.has(f.id))addTree(f.id);});
  all.forEach(f=>{if(allowed.has(f.id)&&!reached.has(f.id))addTree(f.id);});
  if(options.uniqueFunctions){
    const references=new Map(forest.nodes.filter(n=>n.reference).map(n=>[n.id,n.primaryId]));
    forest.nodes=forest.nodes.filter(n=>!n.reference).map(n=>({...n,children:n.children.filter(id=>!references.has(id))}));
    forest.edges=forest.edges.map(e=>({...e,from:references.get(e.from)??e.from,to:references.get(e.to)??e.to}));
  }
  return forest;
}

/** 确定性递归 tidy-tree：首子与父顶对齐在右侧展开，后续兄弟严格置于前一兄弟整棵子树下方。 */
export function layoutTree(forest:CallForest, treeId:string, heights:Record<string,number>={}):{positions:Record<string,[number,number]>;width:number;height:number}{
  const nodeMap=new Map(forest.nodes.map(n=>[n.id,n]));
  const root=forest.nodes.find(n=>n.tree===treeId&&n.id===`${encodeURIComponent(treeId)}@root`)??forest.nodes.find(n=>n.tree===treeId);
  const positions:Record<string,[number,number]>={};
  if(!root)return {positions,width:CARD_WIDTH+TREE_PAD_X*2,height:DEFAULT_CARD_HEIGHT+TREE_PAD_TOP+TREE_PAD_BOTTOM};
  const layout=(nodeId:string,x:number,y:number):{width:number;height:number}=>{
    const h=heights[nodeId]??DEFAULT_CARD_HEIGHT;
    positions[nodeId]=[x,y];
    const children=nodeMap.get(nodeId)?.children??[];
    const width=nodeMap.get(nodeId)?.width??CARD_WIDTH;
    if(!children.length)return {width,height:h};
    const childX=x+width+CHAIN_GAP_X;
    let cursorY=y,maxRight=x+width;
    for(let i=0;i<children.length;i++){
      const box=layout(children[i],childX,cursorY);
      maxRight=Math.max(maxRight,childX+box.width);
      cursorY+=box.height+(i<children.length-1?CHAIN_GAP_Y:0);
    }
    return {width:maxRight-x,height:Math.max(h,cursorY-y)};
  };
  const box=layout(root.id,TREE_PAD_X,TREE_PAD_TOP);
  return {positions,width:box.width+TREE_PAD_X*2,height:box.height+TREE_PAD_TOP+TREE_PAD_BOTTOM};
}

function packFallback(trees:{id:string;width:number;height:number}[]):Map<string,{x:number;y:number}>{
  const offsets=new Map<string,{x:number;y:number}>();
  const area=trees.reduce((sum,t)=>sum+(t.width+TREE_GAP)*(t.height+TREE_GAP),0);
  const targetWidth=Math.max(Math.sqrt(area*1.6),...trees.map(t=>t.width+32));
  let x=16,y=16,rowHeight=0;
  for(const t of trees){
    if(x>16&&x+t.width>targetWidth){x=16;y+=rowHeight+TREE_GAP;rowHeight=0;}
    offsets.set(t.id,{x,y});
    x+=t.width+TREE_GAP;
    rowHeight=Math.max(rowHeight,t.height);
  }
  return offsets;
}

export async function layoutForest(elk:{layout:(graph:ElkNode)=>Promise<ElkNode>}|null,forest:CallForest,heights:Record<string,number>):Promise<ForestLayout>{
  const start=performance.now(),result:ForestLayout={positions:{},routes:{},trees:[],elapsed:0};
  if(!forest.trees.length){result.elapsed=performance.now()-start;return result;}
  const laidTrees=forest.trees.map(tree=>({id:tree.id,...layoutTree(forest,tree.id,heights)}));
  let offsets=new Map<string,{x:number;y:number}>();
  if(laidTrees.length===1){
    offsets.set(laidTrees[0].id,{x:16,y:16});
  }else if(elk){
    const packed=await elk.layout({
      id:'forest',
      layoutOptions:{
        'elk.algorithm':'rectpacking',
        'elk.aspectRatio':'1.6',
        'elk.spacing.nodeNode':String(TREE_GAP),
        'elk.padding':'[top=16,left=16,bottom=16,right=16]'
      },
      children:laidTrees.map(({id,width,height})=>({id,width,height}))
    });
    for(const box of packed.children??[])offsets.set(box.id,{x:box.x??16,y:box.y??16});
  }else{
    offsets=packFallback(laidTrees);
  }
  const treeOf=new Map(forest.nodes.map(n=>[n.id,n.tree]));
  for(const {id,positions,width,height} of laidTrees){
    const offset=offsets.get(id)??{x:16,y:16};
    for(const [nodeId,[x,y]] of Object.entries(positions))result.positions[nodeId]=[x+offset.x,y+offset.y];
    result.trees.push({id,x:offset.x,y:offset.y,width,height});
  }
  for(const edge of forest.edges){
    if(treeOf.get(edge.from)!==treeOf.get(edge.to))continue;
    const from=result.positions[edge.from],to=result.positions[edge.to];
    if(!from||!to)continue;
    if(edge.kind==='then'){
      const fromH=heights[edge.from]??DEFAULT_CARD_HEIGHT;
      result.routes[edge.id]=[{x:from[0]+CARD_WIDTH/2,y:from[1]+fromH},{x:to[0]+CARD_WIDTH/2,y:to[1]}];
    }else{
      result.routes[edge.id]=[{x:from[0]+CARD_WIDTH,y:from[1]+20},{x:to[0],y:to[1]+20}];
    }
  }
  result.elapsed=performance.now()-start;return result;
}
