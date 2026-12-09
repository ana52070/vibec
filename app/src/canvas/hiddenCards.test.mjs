import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  HIDDEN_FUNCTIONS_VIEW,
  filterCanvasElements,
  hideFunctionId,
  listHiddenFunctions,
  readHiddenIds,
  restoreFunctionId,
  writeHiddenIds,
} from './hiddenCards.ts';
import { shouldOpenContextMenuAfterPan } from './interaction.ts';
import { frameworkModel, variableAccessSteps, blockSteps } from './frameworkModel.ts';
import { projectWithDrafts } from './draftModel.ts';

const fn = (id, more = {}) => ({
  id,
  name: id.split('#').pop(),
  qual: id,
  file: 'src/main.c',
  module: 'main',
  line: 10,
  endLine: 30,
  signature: `void ${id.split('#').pop()}(void)`,
  hash: 'h1',
  isLoop: false,
  threadEntry: false,
  fields: [],
  globals: [],
  writes: [],
  library: false,
  status: 'fresh',
  annotation: { hash: 'h1', summary: `${id} 摘要`, steps: [], updated: 1 },
  ...more,
});

test('隐藏布局兼容旧版 layout.json 且读写稳定往返', () => {
  assert.equal(HIDDEN_FUNCTIONS_VIEW, 'framework.v4.hidden');
  assert.deepEqual([...readHiddenIds(undefined)], []);
  assert.deepEqual([...readHiddenIds({ views: { framework: { a: [0, 0] }, 'framework.v3': {} } })], []);
  assert.deepEqual([...readHiddenIds({ views: { 'framework.v4.hidden': ['bad'] } })], []);
  assert.deepEqual(
    [...readHiddenIds({ views: { 'framework.v4.hidden': { 'a.c#fn1': true, 'a.c#fn2': false, 'a.c#fn3': null } } })],
    ['a.c#fn1'],
  );

  const s1 = hideFunctionId(new Set(), 'a.c#fn1');
  const s2 = hideFunctionId(s1, 'a.c#fn2');
  assert.deepEqual(writeHiddenIds(s2), { 'a.c#fn1': true, 'a.c#fn2': true });
  assert.deepEqual([...readHiddenIds({ views: { 'framework.v4.hidden': writeHiddenIds(s2) } })], ['a.c#fn1', 'a.c#fn2']);
  assert.deepEqual(writeHiddenIds(restoreFunctionId(restoreFunctionId(s2, 'a.c#fn1'), 'a.c#fn2')), {});
});

test('隐藏函数仅移除画布节点及附着边，保留其余位置、共享视角恢复与多视图一致性', () => {
  const nodes = [
    { id: 'main@root', type: 'function', position: { x: 16, y: 36 }, data: { fn: fn('main') } },
    { id: 'leaf@main/0', type: 'function', position: { x: 304, y: 36 }, data: { fn: fn('leaf') } },
    { id: 'other@main/1', type: 'function', position: { x: 304, y: 153 }, data: { fn: fn('other') } },
    { id: 'free-1', type: 'free', position: { x: 500, y: 36 }, data: {} },
  ];
  const edges = [
    { id: 'call:main@root:leaf@main/0', source: 'main@root', target: 'leaf@main/0' },
    { id: 'then:main@root:leaf@main/0:other@main/1', source: 'leaf@main/0', target: 'other@main/1' },
    { id: 'free-link', source: 'other@main/1', target: 'free-1' },
  ];
  const hidden = hideFunctionId(new Set(), 'leaf');
  const filtered = filterCanvasElements(nodes, edges, hidden);
  assert.deepEqual(filtered.nodes.map(n => n.id), ['main@root', 'other@main/1', 'free-1']);
  assert.deepEqual(filtered.edges.map(e => e.id), ['free-link']);
  assert.deepEqual(filtered.nodes[1].position, { x: 304, y: 153 }, '其余卡片坐标不得被重排破坏');
});

test('已隐藏卡片列表不受当前分页/筛选限制，可在空页、切页或空选择下恢复', () => {
  const fns = [
    fn('a.c#main', { threadEntry: true }),
    fn('a.c#hiddenInPage1'),
    fn('b.c#hiddenInPage2'),
    fn('lib.c#memset', { library: true }),
  ];
  const hidden = new Set(['a.c#hiddenInPage1', 'b.c#hiddenInPage2', 'lib.c#memset']);
  const list = listHiddenFunctions(fns, hidden, new Set(['a.c#main', 'a.c#hiddenInPage1']));
  assert.deepEqual(
    list.map(item => ({ id: item.fn.id, inPage: item.inCurrentPage })),
    [
      { id: 'a.c#hiddenInPage1', inPage: true },
      { id: 'b.c#hiddenInPage2', inPage: false },
    ],
  );
});

test('右键平移超过阈值或左右键组合平移后不得误弹右键菜单，原地右键允许弹出', () => {
  assert.equal(shouldOpenContextMenuAfterPan({ distancePx: 0, comboPanned: false }), true);
  assert.equal(shouldOpenContextMenuAfterPan({ distancePx: 3.5, comboPanned: false }), true);
  assert.equal(shouldOpenContextMenuAfterPan({ distancePx: 4.1, comboPanned: false }), false);
  assert.equal(shouldOpenContextMenuAfterPan({ distancePx: 1, comboPanned: true }), false);
});

test('画布不再绘制共享变量节点与变量边，同时保留模型与草稿中的共享变量及读写分析', () => {
  const fw = fs.readFileSync(path.join(import.meta.dirname, 'Framework.tsx'), 'utf8');
  assert.equal(fw.includes('VariableBox'), false, 'Framework 不应再定义或渲染 VariableBox');
  assert.equal(/type:\s*'variable'/.test(fw), false, 'Framework 不应再生成 variable 类型画布节点');
  assert.equal(fw.includes('draft-access:'), false, 'Framework 不应再生成变量画布边');

  const baseProject = {
    root: 'p',
    files: ['src/main.c'],
    functions: [fn('src/main.c#task', { globals: ['g_alarm'], writes: ['g_alarm'] })],
    classes: [],
    globals: [{ name: 'g_alarm', ty: 'int', file: 'src/main.c', line: 3, isConst: false }],
    edges: [],
    flows: [],
    threadMap: { roots: ['src/main.c#task'], spawners: [], groups: { 'src/main.c#task': ['src/main.c#task'] }, sync: {}, edges: [] },
    stats: { files: 1, total: 1, fresh: 1, stale: 0, missing: 0 },
    layout: { views: {} },
  };
  const withDraft = projectWithDrafts(baseProject, [
    { id: 'd1', kind: 'new_var', name: 'g_new', meta: { fnIds: ['src/main.c#task'], access: 'write' } },
  ]);
  assert.equal(withDraft.globals.some(g => g.name === 'g_new'), true);
  assert.equal(frameworkModel(withDraft).functions.length, 1);
  const steps = blockSteps(baseProject.functions[0], [{ kind: 'stmt', line: 12, endLine: 12, code: 'g_alarm = 1;' }]);
  assert.equal(variableAccessSteps(steps, 'g_alarm')[0].write, true);
});

test('移除右侧检查器顶栏隐藏函数/笔记/代码检查标签，保留独立入口与左栏右键恢复', () => {
  const app = fs.readFileSync(path.join(import.meta.dirname, '../App.tsx'), 'utf8');
  assert.equal(app.includes('v3-inspector-tabs'), false, '右侧检查器顶栏不应再显示切换标签栏');
  assert.equal(app.includes("setRail('hidden')"), false, '隐藏函数后不再切入已移除的隐藏标签页');
  assert.equal(app.includes('onAddToNotes={appendProjectNote}'), true, '终端添加笔记入口应继续保留');
  assert.equal(app.includes('sb-checks'), true, '状态栏代码检查独立入口应继续保留');
  assert.equal(app.includes('onRestoreFunction={restoreCanvasFunction}'), true, '左栏应接入恢复隐藏函数回调');

  const sidebar = fs.readFileSync(path.join(import.meta.dirname, 'CanvasSidebar.tsx'), 'utf8');
  assert.equal(sidebar.includes('onContextMenu'), true, '左栏线程与调用函数项应支持右键恢复已隐藏函数');
  assert.equal(sidebar.includes('恢复显示'), true);
});
