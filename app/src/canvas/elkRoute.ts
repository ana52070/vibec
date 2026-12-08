import type { Point } from './routing';
import type { Side } from './edgeSides';

/** 只在拖动时将已有 ELK 折点仿射映射到新端点，保留正交拓扑，不搜索通道。 */
export function rebaseElkRoute(route:Point[],a:Point,b:Point,side:Side):Point[]{
  if(route.length<2)return [];
  const first=route[0],last=route.at(-1)!;
  if(side==='right'&&a.x===first.x&&a.y===first.y&&b.x===last.x&&b.y===last.y)return route;
  const vertical=side==='top'||side==='bottom',axis=vertical?'y':'x',cross=vertical?'x':'y';
  const dx=last.x-first.x,dy=last.y-first.y;
  if(!dx||!dy){
    const middle=(a[axis]+b[axis])/2;
    return [a,{...a,[axis]:middle},{...b,[axis]:middle},b];
  }
  return route.map((p,i)=>i===0?a:i===route.length-1?b:{
    [axis]:a[axis]+(p.x-first.x)/dx*(b[axis]-a[axis]),
    [cross]:a[cross]+(p.y-first.y)/dy*(b[cross]-a[cross])
  } as Point);
}
