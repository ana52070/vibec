import test from 'node:test';
import assert from 'node:assert/strict';
import * as sides from './edgeSides.ts';
import {routeFlow} from './routing.ts';
const box=(x,y,width=224,height=100)=>({x,y,width,height});
test('按四个主方向与斜向选择面对面的边，展开步骤只从左右出线',()=>{
 for(const [x,y,source,target] of [[400,0,'right','left'],[-400,0,'left','right'],[0,300,'bottom','top'],[0,-300,'top','bottom'],[400,200,'right','left'],[100,400,'bottom','top']]){
  assert.deepEqual(sides.autoSides(box(0,0),box(x,y)),{source,target});
 }
 assert.deepEqual(sides.autoSides(box(0,0),box(-400,500),true),{source:'left',target:'top'});
});
test('手动端点往返布局存储，恢复只删除选中线，重新排版清空全部',()=>{
 const saved=sides.writeSides({},'a',{source:'bottom',target:'top'});
 const next=sides.writeSides(saved,'b',{source:'left',target:'right'});
 assert.deepEqual(sides.readSides(JSON.parse(JSON.stringify(next)),'a'),{source:'bottom',target:'top'});
 assert.deepEqual(sides.readSides(sides.writeSides(next,'a',null),'a'),{});
 assert.deepEqual(sides.readSides(sides.writeSides(next,'a',null),'b'),{source:'left',target:'right'});
 assert.deepEqual(sides.readSides({},'b'),{});
 assert.deepEqual(sides.readSides({bad:[99,-7]},'bad'),{});
});
test('重连只锁定被拖动的端点，拖回原边不锁定另一端，跨函数重连被拒绝',()=>{
 const edge={source:'a',target:'b',sourceHandle:'source:right',targetHandle:'target:left'};
 assert.deepEqual(sides.reconnectedSides(edge,{...edge},{}),null);
 assert.deepEqual(sides.reconnectedSides(edge,{...edge,sourceHandle:'source:bottom'},{target:'top'}),{source:'bottom',target:'top'});
 assert.deepEqual(sides.reconnectedSides(edge,{...edge,targetHandle:'source:bottom'},{}),{target:'bottom'});
 assert.equal(sides.reconnectedSides(edge,{...edge,target:'c',targetHandle:'target:top'},{}),null);
});
test('上下端口路由保持正交且绕开中间卡片',()=>{
 const obstacles=[box(0,0),box(0,400),box(0,180)];
 const points=routeFlow({x:112,y:100},{x:112,y:400},obstacles,112,{x:0,y:1},{x:0,y:-1});
 for(let i=1;i<points.length;i++){
  const a=points[i-1],b=points[i];assert.ok(a.x===b.x||a.y===b.y);
  const r=obstacles[2];
  assert.equal(a.x===b.x?a.x>r.x&&a.x<r.x+r.width&&Math.max(a.y,b.y)>r.y&&Math.min(a.y,b.y)<r.y+r.height:a.y>r.y&&a.y<r.y+r.height&&Math.max(a.x,b.x)>r.x&&Math.min(a.x,b.x)<r.x+r.width,false);
 }
});
test('顺序边始终实线，调用及自由关联使用虚线',async()=>{
 const {edgeDash}=await import('./edgeSides.ts');
 assert.equal(edgeDash('then'),undefined);assert.equal(edgeDash('call'),'7 5');
});
