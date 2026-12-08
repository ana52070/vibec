import test from 'node:test';
import assert from 'node:assert/strict';
import { layoutNear } from './layoutNear.ts';
const card=(id,height=72)=>({id,height});
function noOverlap(nodes,pos){for(let i=0;i<nodes.length;i++)for(let j=i+1;j<nodes.length;j++){const a=nodes[i],b=nodes[j],[x,y]=pos[a.id],[u,v]=pos[b.id];assert.ok(x+224+20<=u||u+224+20<=x||y+a.height+20<=v||v+b.height+20<=y,`${a.id} overlaps ${b.id}`);}}
test('被调函数优先在调用者右侧，与展开调用步骤对齐',()=>{
 const p=layoutNear([card('main',360),card('a'),card('b')],[{from:'main',to:'a',y:130},{from:'main',to:'b',y:240}],['main'],{},1.6);
 assert.deepEqual(p.a,[p.main[0]+280,p.main[1]+130]);assert.equal(p.b[1],p.main[1]+240);
});
test('宽度不足向下折回，共用函数与递归只摆放一次',()=>{
 const nodes=['main','a','b','shared','task'].map(id=>card(id));
 const p=layoutNear(nodes,[{from:'main',to:'a'},{from:'a',to:'b'},{from:'a',to:'shared'},{from:'task',to:'shared'},{from:'shared',to:'main'}],['main','task']);
 assert.equal(Object.keys(p).length,5);noOverlap(nodes,p);assert.ok(p.a[0]>p.main[0]||p.a[1]>p.main[1]);assert.ok(p.b[1]>p.a[1]);
});
test('600+ 函数紧凑装箱且无重叠，长链不会形成细长图',()=>{
 for(const shape of ['chain','star','roots']){const nodes=Array.from({length:613},(_,i)=>card('f'+i,i%11===0?300:72));
 const calls=shape==='roots'?[]:nodes.slice(1).map((n,i)=>({from:shape==='star'?'f0':'f'+i,to:n.id}));
 const t=performance.now(),p=layoutNear(nodes,calls,shape==='roots'?nodes.map(n=>n.id):['f0']);const ms=performance.now()-t;
 noOverlap(nodes,p);const w=Math.max(...nodes.map(n=>p[n.id][0]+224))-32,h=Math.max(...nodes.map(n=>p[n.id][1]+n.height))-32;
 assert.ok(w/h>.9&&w/h<2.4,`${shape}: ${w}/${h}`);assert.ok(ms<200,`${shape}: ${ms}ms`);console.log(`layoutNear ${shape}: ${ms.toFixed(2)}ms, ${w}×${h}`);}
});
test('新版手动坐标优先且不改变输入，自动卡片避让展开卡片',()=>{
 const saved={b:[32,32]},nodes=[card('a',600),card('b',300),card('c')];const p=layoutNear(nodes,[{from:'a',to:'c'}],['a'],saved);
 assert.deepEqual(p.b,[32,32]);assert.deepEqual(saved,{b:[32,32]});noOverlap(nodes,p);
});

test('等高函数与共享变量卡片一同装箱不重叠',()=>{
 const nodes=[...Array.from({length:20},(_,i)=>card('f'+i)),...Array.from({length:40},(_,i)=>card('g:'+i,92))];
 const positions=layoutNear(nodes,[],nodes.slice(0,20).map(n=>n.id));noOverlap(nodes,positions);
 const width=Math.max(...nodes.map(n=>positions[n.id][0]+224))-32,height=Math.max(...nodes.map(n=>positions[n.id][1]+n.height))-32;assert.ok(width/height>1&&width/height<2.2);
});
