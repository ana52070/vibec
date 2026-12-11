import type {Point,RouteBox} from './routing';
export const SIDES=['top','right','bottom','left'] as const;
export type Side=typeof SIDES[number];
export type EdgeSides={source?:Side;target?:Side};
export type StepPlacement={x:number;y:number;width?:number;height?:number;w:number;h:number};
/** 展开流程图相对卡片内边距定位；头部 38px，摘要及底部留白合计 48px。 */
export function expandedStepBox(card:RouteBox,step:StepPlacement):RouteBox{
 return {x:card.x+16+step.x,y:card.y+86+step.y,width:step.width??step.w,height:step.height??step.h};
}
export function stepSourceHandle(stepId:string,side:Side='right'):string{
 return side==='left'?`step-source-left:${stepId}`:`step-source:${stepId}`;
}
export function stepTargetHandle(stepId:string,side:Side='left'):string{
 return side==='right'?`step-target-right:${stepId}`:`step-target:${stepId}`;
}
export const edgeDash=(kind?:'call'|'then')=>kind==='then'?undefined:'7 5';
export const EDGE_SIDES_VIEW='framework.v4.edgeSides';
export const vectors={top:{x:0,y:-1},right:{x:1,y:0},bottom:{x:0,y:1},left:{x:-1,y:0}};
export function autoSides(a:RouteBox,b:RouteBox,step=false):Required<EdgeSides>{
 const dx=b.x+b.width/2-a.x-a.width/2,dy=b.y+b.height/2-a.y-a.height/2;
 // 按中心位移的主方向选边；步骤出口保持与步骤同高。
 const horizontal=Math.abs(dx)>=Math.abs(dy);
 return {source:step?(dx<0?'left':'right'):horizontal?(dx<0?'left':'right'):(dy<0?'top':'bottom'),target:horizontal?(dx<0?'right':'left'):(dy<0?'bottom':'top')};
}
export function closestSide(box:RouteBox,point:Point):Side{
 const d:[Side,number][]=[
  ['left',Math.abs(point.x-box.x)],
  ['right',Math.abs(point.x-(box.x+box.width))],
  ['top',Math.abs(point.y-box.y)],
  ['bottom',Math.abs(point.y-(box.y+box.height))],
 ];
 d.sort((a,b)=>a[1]-b[1]);
 return d[0][0];
}
// 布局子视图沿用坐标接口的二元组；-1 表示该端仍自动选边。
export function readSides(layout:Record<string,[number,number]>,id:string):EdgeSides{
 const pair=layout[id];return pair?{...(SIDES[pair[0]]?{source:SIDES[pair[0]]}:{}),...(SIDES[pair[1]]?{target:SIDES[pair[1]]}:{})}:{};
}
export function writeSides(layout:Record<string,[number,number]>,id:string,value:EdgeSides|null):Record<string,[number,number]>{
 const next={...layout};if(!value||!value.source&&!value.target)delete next[id];else next[id]=[value.source?SIDES.indexOf(value.source):-1,value.target?SIDES.indexOf(value.target):-1];return next;
}
export function handleSide(handle:string|null|undefined):Side|undefined{
 if(!handle)return undefined;
 if(handle==='head'||handle.startsWith('step-source-left:')||handle.startsWith('step-target:'))return 'left';
 if(handle==='access'||handle.startsWith('step-target-right:')||handle.startsWith('step-source:'))return 'right';
 return SIDES.find(side=>handle===`source:${side}`||handle===`target:${side}`||handle.endsWith(`:${side}`));
}
export function freeLinkSides(draft:{fromSide?:Side;toSide?:Side}):Required<EdgeSides>{
 return {source:draft.fromSide??'right',target:draft.toSide??'left'};
}
export function canConnectFreeLink(drafts:readonly {kind?:string;from?:string;to?:string}[],from:string,to:string):boolean{
 if(!from||!to||from===to)return false;
 return !drafts.some(d=>d.kind==='free_link'&&d.from===from&&d.to===to);
}
type Endpoints={source:string;target:string;sourceHandle?:string|null;targetHandle?:string|null};
export function reconnectedSides(edge:Endpoints,next:Endpoints,current:EdgeSides):EdgeSides|null{
 if(edge.source!==next.source||edge.target!==next.target)return null;
 const sourceChanged=edge.sourceHandle!==next.sourceHandle,targetChanged=edge.targetHandle!==next.targetHandle;
 if(sourceChanged===targetChanged)return null;
 const side=handleSide(sourceChanged?next.sourceHandle:next.targetHandle);
 return side?{...current,[sourceChanged?'source':'target']:side}:null;
}
