import test from 'node:test';
import assert from 'node:assert/strict';
import * as interaction from './interaction.ts';
import { resolvePositions, finishPositions } from './interaction.ts';
import { layoutNear } from './layoutNear.ts';

test('拖动结束只覆盖被拖节点集合，保留其余坐标和隐藏节点', () => {
  const before={main:[32,32],a:[312,32],hidden:[600,32]};
  const after=finishPositions(before,[{id:'main',position:{x:80,y:90}},{id:'a',position:{x:360,y:90}}]);
  assert.deepEqual(after,{main:[80,90],a:[360,90],hidden:[600,32]});
  assert.deepEqual(before.main,[32,32]);
});
test('布局冻结期间不计算，已有坐标不因测量、加载或展开而重算', () => {
  let count=0;const compute=()=>{count++;return {main:[0,0],a:[280,0]};};
  assert.deepEqual(resolvePositions({},['main'],true,compute),{});
  assert.equal(count,0);
  const first=resolvePositions({},['main','a'],false,compute);
  assert.equal(count,1);
  assert.deepEqual(resolvePositions(first,['main','a'],false,compute),first);
  assert.equal(count,1);
  assert.deepEqual(resolvePositions(first,['main','a','new'],false,()=>({main:[100,100],a:[100,200],new:[500,32]})),{...first,new:[500,32]});
});
test('刷新时重叠的手动锚点仍精确保留',()=>{
  const saved={main:[32,32],a:[32,40]};
  assert.deepEqual(layoutNear([{id:'main',height:500},{id:'a',height:72}],[],['main'],saved),saved);
});
test('吸附采用屏幕六像素阈值，边缘与中心对齐，排除拖动组',async()=>{
 const {snapAlignment}=await import('./interaction.ts');
 const b={id:'b',x:100,y:100,width:100,height:80};
 assert.deepEqual(snapAlignment({id:'a',x:203,y:182,width:100,height:80},[b],1).position,{x:200,y:180});
 assert.equal(snapAlignment({id:'a',x:207,y:300,width:100,height:80},[b],1).position.x,207);
 assert.equal(snapAlignment({id:'a',x:207,y:300,width:100,height:80},[b],.5).position.x,200);
 assert.equal(snapAlignment({...b,x:103},[b],1).guides.length,0);
});
test('工具栏拖放建卡：判定落点在画布内且排除工具栏区域，并按落点居中生成草稿坐标',()=>{
 const pane={left:200,top:60,right:1000,bottom:700};
 const toolbar={left:940,top:200,right:990,bottom:420};
 assert.equal(interaction.TOOLBAR_DRAG_THRESHOLD_PX,5);
 assert.equal(interaction.isPointInsidePane({x:500,y:300},pane,toolbar),true);
 assert.equal(interaction.isPointInsidePane({x:960,y:250},pane,toolbar),false);
 assert.equal(interaction.isPointInsidePane({x:120,y:300},pane,toolbar),false);
 assert.equal(interaction.isPointInsidePane({x:500,y:40},pane,toolbar),false);
 assert.deepEqual(interaction.freeCardFromDrop({x:400,y:240}),{x:260,y:160,w:280,h:160});
});
test('Ctrl+左键拖动可编辑自由卡片生成新UUID副本且保留文本与尺寸，零位移或非自由卡不复制',()=>{
 const src={id:'card-1',kind:'free_card',text:'需求说明',x:100,y:80,w:320,h:200};
 const dup=interaction.duplicateFreeCardDraft(src,{x:420,y:240},'card-2');
 assert.deepEqual(dup,{id:'card-2',kind:'free_card',text:'需求说明',x:420,y:240,w:320,h:200});
 assert.equal(src.x,100);
 assert.equal(src.y,80);
 assert.equal(interaction.duplicateFreeCardDraft(src,{x:101,y:81},'card-2'),null);
 assert.equal(interaction.duplicateFreeCardDraft({id:'l1',kind:'free_link',from:'card-1',to:'fn-1'},{x:300,y:300},'l2'),null);
});
