import test from 'node:test';
import assert from 'node:assert/strict';
import { rebaseElkRoute } from './elkRoute.ts';
const route=[{x:224,y:20},{x:252,y:20},{x:252,y:120},{x:288,y:120}];
test('未拖动的 ELK 路由不变，拖动后的四向端点保持正交且朝卡片外侧',()=>{
 assert.deepEqual(rebaseElkRoute(route,route[0],route.at(-1),'right'),route);
 for(const [side,a,b] of [['left',{x:400,y:120},{x:200,y:20}],['right',{x:224,y:20},{x:600,y:240}],['bottom',{x:112,y:76},{x:400,y:300}],['top',{x:112,y:0},{x:400,y:-300}]]){
  const ps=rebaseElkRoute(route,a,b,side);assert.deepEqual(ps[0],a);assert.deepEqual(ps.at(-1),b);
  for(let i=1;i<ps.length;i++)assert.ok(ps[i].x===ps[i-1].x||ps[i].y===ps[i-1].y);
  assert.ok(side==='left'?ps[1].x<a.x:side==='right'?ps[1].x>a.x:side==='top'?ps[1].y<a.y:ps[1].y>a.y);
 }
});
test('同层 ELK 直线拖成斜向后补正交端部，所有坐标有限',()=>{
 const ps=rebaseElkRoute([{x:224,y:20},{x:288,y:20}],{x:224,y:20},{x:500,y:160},'right');
 for(let i=1;i<ps.length;i++){assert.ok(Number.isFinite(ps[i].x)&&Number.isFinite(ps[i].y));assert.ok(ps[i].x===ps[i-1].x||ps[i].y===ps[i-1].y);}
});
