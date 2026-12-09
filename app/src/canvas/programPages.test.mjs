import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { programPages, pageProject, pageForFunction, readPageState, splitPageLabel } from './programPages.ts';

const fn=(id,name=id,file='src/main.c')=>({id,name,file,library:false});
const p={
  functions:[fn('test','main','tests/test.c'),fn('main','main','src/latest/main.c'),fn('init','init','src/latest/main.c'),fn('task'),fn('nested'),fn('irq','SysTick_Handler'),fn('check','check','tests/test.c')],
  edges:[{from:'main',to:'init',kind:'call'},{from:'init',to:'task',kind:'spawn'},{from:'task',to:'nested',kind:'spawn'},{from:'test',to:'check',kind:'call'}],
  threadMap:{roots:['test','main','task','nested','irq'],groups:{test:['test','check'],main:['main','init'],task:['task'],nested:['nested'],irq:['irq']},edges:[]},
  layout:{views:{}}
};

test('默认主程序优先，测试入口分页，间接创建任务与无归属 ISR 留在主程序页',()=>{
  const pages=programPages(p);
  assert.deepEqual(pages.map(x=>x.key),['main','test']);
  assert.equal(pages[0].label,'main · src/latest/main.c');
  assert.equal(pages[1].label,'main · tests/test.c');
  assert.deepEqual([...pages[0].ids].sort(),['init','irq','main','nested','task']);
  assert.deepEqual(pages[0].roots,['main','task','nested','irq']);
  assert.deepEqual([...pages[1].ids].sort(),['check','test']);
  const paged=pageProject(p,pages[1]);
  assert.deepEqual(paged.threadMap.roots,['test']);
  assert.deepEqual(paged.threadMap.groups,{test:['test','check']});
  assert.equal(pageForFunction(pages,'check')?.key,'test');
  assert.equal(pageForFunction(pages,'irq')?.key,'main');
});

test('examples、spec 与文件名含 test 的入口均排在主程序之后',()=>{
  const q={
    functions:[fn('ex','main','examples/demo.cpp'),fn('sp','main','spec/run.cpp'),fn('ft','main','src/feature_test.cpp'),fn('app','main','src/app.cpp')],
    edges:[],
    threadMap:{roots:['ex','sp','ft','app'],groups:{}},
    layout:{views:{}}
  };
  assert.deepEqual(programPages(q).map(x=>x.key),['app','ex','sp','ft']);
});

test('每页状态隔离，旧版 v3 与平铺布局不作为新版页面位置使用',()=>{
  p.layout.views['framework.v3']={main:{positions:{a:[99,99]},expanded:['a'],expandedTools:[]}};
  p.layout.views['framework.v4']={legacy:[3,4],main:{positions:{a:[10,20]},expanded:[],expandedTools:[],viewport:{x:5,y:6,zoom:.8}}};
  assert.deepEqual(readPageState(p,'main').positions,{a:[10,20]});
  assert.deepEqual(readPageState(p,'test').positions,{});
  assert.deepEqual(readPageState(p,'legacy').positions,{});
});

test('普通画布移除顶部重复程序入口栏，左栏拆分入口名与可读路径，PR 审查画布保留独立入口选择',()=>{
  assert.deepEqual(splitPageLabel('main · src/latest/main.c'), { name: 'main', file: 'src/latest/main.c' });
  assert.deepEqual(splitPageLabel('worker'), { name: 'worker', file: '' });
  const fw = fs.readFileSync(path.join(import.meta.dirname, 'Framework.tsx'), 'utf8');
  assert.equal(fw.includes('fw-pages'), false, 'Framework 不应再渲染上方重复入口条');
  assert.equal(fw.includes('fw-page-select'), false, 'Framework 不应再渲染上方重复入口下拉框');
  const prPreview = fs.readFileSync(path.join(import.meta.dirname, '../loop/PrCanvasPreview.tsx'), 'utf8');
  assert.equal(prPreview.includes('aria-label="画布入口"'), true, 'PR 审查只读画布仍保留自身入口选择');
  const sidebar = fs.readFileSync(path.join(import.meta.dirname, 'CanvasSidebar.tsx'), 'utf8');
  assert.equal(sidebar.includes('fw-sb-pages'), true, '左栏使用优化后的程序入口列表');
  assert.equal(sidebar.includes('fw-sb-select'), false);
});

test('未进入任何入口调用链的函数保留独立布局页',()=>{
  const pages=programPages({...p, functions:[...p.functions, fn('unused')]});
  assert.deepEqual(pages.map(page=>page.key),['main','test','@unassigned']);
  assert.equal(pageForFunction(pages,'unused')?.key,'@unassigned');
});
