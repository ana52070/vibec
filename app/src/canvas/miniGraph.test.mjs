import test from 'node:test';
import assert from 'node:assert/strict';
import { buildMiniGraph } from './miniGraph.ts';
import { functionProgress } from './progress.ts';

const fn = (id, globals = [], writes = []) => ({ id, name: id, globals, writes, library: false });
const project = { functions: [fn('task'), fn('focus', ['count']), fn('child', ['count'], ['count']), fn('deep'), fn('other')], edges: [{from:'task',to:'focus',kind:'call'}, {from:'focus',to:'child',kind:'call'}, {from:'child',to:'deep',kind:'call'}, {from:'other',to:'focus',kind:'spawn'}], flows: [], globals:[{name:'count', file:'a.c', ty:'int'}], threadMap:{roots:['task'], groups:{}} };
test('只取焦点的直接调用者和被调用者，不扩展二跳或启动边', () => {
  const graph = buildMiniGraph(project, ['focus', 'focus', 'missing']);
  assert.deepEqual(graph.functions.map(f => f.id), ['task','focus','child']);
  assert.deepEqual(graph.lanes.map(l => [l.id,l.functions.map(f=>f.id)]), [['task',['task','focus','child']]]);
  assert.equal(graph.calls.length, 2);
  assert.deepEqual(graph.variables.map(v=>v.name), ['count']);
  assert.deepEqual(graph.accesses.map(a=>[a.fnId,a.mode]), [['focus','read'],['child','write']]);
});
test('空项目、空焦点和过期焦点均返回空图', () => {
  for (const [p, ids] of [[null,['focus']],[project,[]],[project,['missing']]]) assert.equal(buildMiniGraph(p,ids).functions.length,0);
});
test('没有线程归属的函数放入独立组，写操作也算变量访问', () => {
  const graph=buildMiniGraph({...project, functions:[fn('orphan',[],['count']),fn('reader',['count'])],edges:[]},['orphan']);
  assert.equal(graph.lanes[0].id,'unassigned');
  assert.equal(graph.accesses[0].mode,'write');
});
test('同步类字段按所属类计算，避免同名字段串联', () => {
  const p={...project,functions:[{...fn('a'),class:'Device',fields:['ready'],writes:['ready']},{...fn('b'),class:'Device',fields:['ready']},{...fn('c'),class:'Other',fields:['ready']}],edges:[],globals:[],classes:[{name:'Device',file:'device.h',line:1,fields:[{name:'ready',ty:'bool',sync:true}]}]};
  const graph=buildMiniGraph(p,['a']);
  assert.deepEqual(graph.variables.map(v=>v.name),['Device::ready']);
  assert.equal(graph.accesses[0].variableId,'var:device.h:Device::ready');
});
test('进度只包含活动 PR，兼容缺失字段、去重，并关联 issue 标题', () => {
  const state={issues:[{id:2,title:'报警回差'}],prs:[{id:'2-1',issueId:2,title:'修正阈值',status:'open',touchedFunctions:['focus','focus']},{id:'2-2',issueId:2,title:'补充检查',status:'changes_requested',touchedFunctions:['focus']},{id:'2-3',status:'merged',touchedFunctions:['child']},{id:'2-4',status:'open'}]};
  const result=functionProgress(state);
  assert.equal(result.get('focus').length,2);
  assert.equal(result.get('focus')[0].issueTitle,'报警回差');
  assert.equal(result.has('child'),false);
  assert.equal(functionProgress(null).size,0);
});
