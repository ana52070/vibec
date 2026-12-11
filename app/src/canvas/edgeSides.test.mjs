import test from 'node:test';
import assert from 'node:assert/strict';
import * as sides from './edgeSides.ts';
import {routeFlow} from './routing.ts';
const box=(x,y,width=224,height=100)=>({x,y,width,height});
test('按四个主方向与斜向选择面对面的边，展开步骤只从左右出线',()=>{
 for(const [x,y,source,target] of [[400,0,'right','left'],[-400,0,'left','right'],[0,300,'bottom','top'],[0,-300,'top','bottom'],[400,200,'right','left'],[100,400,'bottom','top']]) {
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
test('展开步骤的真实流坐标用于选边，右侧目标从左侧进入',()=>{
 const step=sides.expandedStepBox(box(100,100,560,500),{x:40,y:120,width:180,height:50});
 assert.deepEqual(step,box(156,306,180,50));
 assert.deepEqual(sides.autoSides(step,box(800,280),true),{source:'right',target:'left'});
 assert.deepEqual(sides.autoSides(step,box(-300,280),true),{source:'left',target:'right'});
 assert.deepEqual(sides.autoSides(step,box(250,-200),true),{source:'right',target:'bottom'});
});
test('展开步骤水平路由不向下绕行',()=>{
 const points=routeFlow({x:336,y:331},{x:800,y:330},[],568,{x:1,y:0},{x:-1,y:0});
 assert.ok(points.every(p=>p.y===331||p.y===330));
 assert.ok(Math.max(...points.map(p=>p.y))<500);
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
test('自由连线四向端口解析兼容旧左右默认端口，并阻止自环与重复连接',()=>{
 assert.deepEqual(sides.freeLinkSides({fromSide:'top',toSide:'bottom'}),{source:'top',target:'bottom'});
 assert.deepEqual(sides.freeLinkSides({}),{source:'right',target:'left'});
 assert.deepEqual(sides.freeLinkSides({fromSide:'bottom'}),{source:'bottom',target:'left'});
 assert.equal(sides.canConnectFreeLink([],'c1','c1'),false);
 assert.equal(sides.canConnectFreeLink([{kind:'free_link',from:'c1',to:'c2'}],'c1','c2'),false);
 assert.equal(sides.canConnectFreeLink([{kind:'free_link',from:'c1',to:'c2'}],'c2','c1'),true);
 assert.equal(sides.canConnectFreeLink([{kind:'free_card',id:'c1'}],'c1','c2'),true);
});
test('步骤左右双端口与就近边缘吸附解析准确',()=>{
 assert.equal(sides.stepSourceHandle('fn:0','left'),'step-source-left:fn:0');
 assert.equal(sides.stepSourceHandle('fn:0','right'),'step-source:fn:0');
 assert.equal(sides.stepTargetHandle('fn:0','left'),'step-target:fn:0');
 assert.equal(sides.stepTargetHandle('fn:0','right'),'step-target-right:fn:0');
 assert.equal(sides.handleSide('step-source-left:fn:0'),'left');
 assert.equal(sides.handleSide('step-source:fn:0'),'right');
 assert.equal(sides.handleSide('step-target:fn:0'),'left');
 assert.equal(sides.handleSide('step-target-right:fn:0'),'right');
 assert.equal(sides.closestSide(box(100,100,200,100),{x:105,y:150}),'left');
 assert.equal(sides.closestSide(box(100,100,200,100),{x:295,y:150}),'right');
 assert.equal(sides.closestSide(box(100,100,200,100),{x:200,y:104}),'top');
 assert.equal(sides.closestSide(box(100,100,200,100),{x:200,y:196}),'bottom');
});
