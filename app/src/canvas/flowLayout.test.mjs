import test from 'node:test';
import assert from 'node:assert/strict';
import * as flow from './flowLayout.ts';
const s=(id,kind='stmt',children=[],branch)=>({id,fnId:'f',text:id,block:{kind,line:1,endLine:2,code:id,cond:id},calls:[],children,branch});
test('判断分支分列、标是与否、汇合后继续，终止分支不穿回主线',()=>{
 const g=flow.layoutFlow([s('if','if',[s('yes','stmt',[],'是'),s('no','stmt',[],'否则')]),s('next')]);
 assert.equal(g.items.find(n=>n.id==='if').shape,'decision');
 assert.notEqual(g.items.find(n=>n.id==='yes').x,g.items.find(n=>n.id==='no').x);
 assert.deepEqual(g.edges.filter(e=>e.from==='if').map(e=>e.label),['是','否']);
 assert.ok(g.edges.some(e=>e.from==='yes'&&e.to==='if:join'));
 assert.ok(g.edges.some(e=>e.from==='if:join'&&e.to==='next'));
 const terminal=flow.layoutFlow([s('if','if',[s('stop','return',[],'是')]),s('next')]);
 assert.ok(!terminal.edges.some(e=>e.from==='stop'));
});
test('循环框包含循环体，回边向上，深层可按需展开',()=>{
 const steps=[s('loop','loop',[s('body')]),s('after')],g=flow.layoutFlow(steps);
 const box=g.items.find(n=>n.id==='loop'),body=g.items.find(n=>n.id==='body');
 assert.equal(box.shape,'loop');assert.ok(body.x>box.x&&body.y>box.y&&body.y+body.h<box.y+box.h);
 assert.ok(g.edges.some(e=>e.back&&e.points.at(-1).y<e.points[0].y));
 assert.ok(g.edges.some(e=>e.from==='loop:exit'&&e.to==='after'));
 assert.deepEqual(flow.layoutFlow(steps),g);
});
test('循环内 break 连接退出，continue 连接循环头，返回不接后续步骤',()=>{
 const stop=s('break','jump');stop.block.code='break;';const next=s('continue','jump');next.block.code='continue;';
 const graph=flow.layoutFlow([s('loop','loop',[s('if','if',[{...stop,branch:'是'},{...next,branch:'否则'}])]),s('after')]);
 assert.ok(graph.edges.some(e=>e.from==='break'&&e.to==='loop:exit'));
 assert.ok(graph.edges.some(e=>e.from==='continue'&&e.to==='loop:head'&&e.back));
});
test('嵌套步骤折叠时，连线锚点回退到可见的外层步骤，展开后恢复精确锚点',()=>{
 const steps=[s('outer','loop',[s('middle','if',[s('deep','if',[s('hidden','stmt',[],'是')],'是')])])];
 assert.equal(flow.visibleFlowStep(flow.layoutFlow(steps),'hidden').id,'deep');
 assert.equal(flow.visibleFlowStep(flow.layoutFlow(steps,new Set(['deep'])),'hidden').id,'hidden');
});
