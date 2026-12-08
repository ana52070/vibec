export interface NearCard { id:string; height:number }
export interface NearCall { from:string; to:string; y?:number }
const WIDTH=224, DX=280, GAP=20, PAD=32;
type Rect={x:number;y:number;height:number};
/** 按入口深度优先就近摆放；空间不足时折回，扫描线填补空位。 */
export function layoutNear(nodes:NearCard[],calls:NearCall[],roots:string[],saved:Record<string,[number,number]>={},aspect=1.6):Record<string,[number,number]>{
 const positions:Record<string,[number,number]>={},byId=new Map(nodes.map(n=>[n.id,n]));
 const area=nodes.reduce((s,n)=>s+DX*(n.height+GAP),0);
 const columns=Math.max(2,Math.ceil(Math.sqrt(area*Math.max(1,Math.min(2,aspect)))/DX));
 const targetWidth=columns*DX-56,targetHeight=Math.max(360,area/(columns*DX));
 const placed:Rect[]=[],buckets=new Map<string,Rect[]>(),lanes:Rect[][]=Array.from({length:columns},()=>[]);
 const keys=(r:Rect)=>{const result:string[]=[];for(let x=Math.floor((r.x-GAP)/DX);x<=Math.floor((r.x+WIDTH+GAP)/DX);x++)for(let y=Math.floor((r.y-GAP)/128);y<=Math.floor((r.y+r.height+GAP)/128);y++)result.push(`${x}:${y}`);return result;};
 const collision=(r:Rect)=>keys(r).some(k=>(buckets.get(k)??[]).some(b=>r.x<b.x+WIDTH+GAP&&r.x+WIDTH+GAP>b.x&&r.y<b.y+b.height+GAP&&r.y+r.height+GAP>b.y));
 const put=(id:string,x:number,y:number)=>{const r={x,y,height:byId.get(id)!.height};positions[id]=[x,y];placed.push(r);for(let col=0;col<columns;col++){const cx=PAD+col*DX;if(cx<x+WIDTH+GAP&&cx+WIDTH+GAP>x){const lane=lanes[col];const at=lane.findIndex(b=>b.y>y);if(at<0)lane.push(r);else lane.splice(at,0,r);}}for(const k of keys(r)){const list=buckets.get(k)??[];list.push(r);buckets.set(k,list);}};
 const nextSlot=(height:number):[number,number]=>{let best:[number,number]=[PAD,Infinity];for(let col=0;col<columns;col++){let y=PAD;for(const r of lanes[col]){if(y+height+GAP<=r.y)break;y=Math.max(y,r.y+r.height+GAP);}if(y<best[1])best=[PAD+col*DX,y];}return best;};
 // 手动锚点先占位，展开造成的锚点冲突只向下避让，不回写用户输入。
 for(const n of nodes){const anchor=saved[n.id];if(!anchor||!anchor.every(Number.isFinite))continue;let [x,y]=anchor;while(collision({x,y,height:n.height}))y=Math.min(...placed.filter(b=>x<b.x+WIDTH+GAP&&x+WIDTH+GAP>b.x&&y<b.y+b.height+GAP&&y+n.height+GAP>b.y).map(b=>b.y+b.height+GAP));put(n.id,x,y);}
 const outgoing=new Map<string,NearCall[]>();for(const c of calls)if(byId.has(c.from)&&byId.has(c.to)){const xs=outgoing.get(c.from)??[];if(!xs.some(x=>x.to===c.to))xs.push(c);outgoing.set(c.from,xs);}
 const visited=new Set<string>(),entries=new Set(roots);
 const visit=(id:string)=>{if(visited.has(id)||!byId.has(id))return;visited.add(id);if(!positions[id])put(id,...nextSlot(byId.get(id)!.height));
 const [x,y]=positions[id],parent=byId.get(id)!;let rightY=y,belowY=y+parent.height+GAP;
 for(const c of outgoing.get(id)??[]){if(visited.has(c.to)||entries.has(c.to))continue;const child=byId.get(c.to)!;
 if(!positions[c.to]){const ry=Math.max(rightY,y+(c.y??0)),right={x:x+DX,y:ry,height:child.height},below={x,y:belowY,height:child.height};
 if(right.x+WIDTH<=PAD+targetWidth&&right.y+child.height<=PAD+Math.max(targetHeight,parent.height+300)&&!collision(right)){put(c.to,right.x,right.y);rightY=ry+child.height+GAP;}
 else if(below.y+child.height<=PAD+targetHeight&&!collision(below)){put(c.to,below.x,below.y);belowY+=child.height+GAP;}
 else put(c.to,...nextSlot(child.height));}
 visit(c.to);
 }};
 roots.forEach(visit);nodes.forEach(n=>visit(n.id));return positions;
}
