import test from 'node:test';
import assert from 'node:assert/strict';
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
