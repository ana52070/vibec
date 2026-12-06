import { test } from 'node:test';
import assert from 'node:assert/strict';
import { threadsOfFn, sharedVarsOfFn } from './factsModel.ts';

function makeFn(id, overrides = {}) {
  return {
    library: false,
    id,
    name: id.split('#').pop(),
    qual: id.split('#').pop(),
    class: null,
    file: 'main.c',
    module: '.',
    line: 1,
    endLine: 10,
    signature: 'void f(void)',
    hash: 'h',
    isLoop: false,
    threadEntry: false,
    fields: [],
    globals: [],
    writes: [],
    status: 'missing',
    annotation: null,
    ...overrides,
  };
}

function makeIndex(fns, edges) {
  const byId = new Map(fns.map((f) => [f.id, f]));
  const byName = new Map();
  const out = new Map();
  const inc = new Map();
  for (const f of fns) {
    const list = byName.get(f.name) ?? [];
    list.push(f);
    byName.set(f.name, list);
  }
  for (const e of edges) {
    const o = out.get(e.from) ?? [];
    o.push(e);
    out.set(e.from, o);
    const i = inc.get(e.to) ?? [];
    i.push(e);
    inc.set(e.to, i);
  }
  return { byId, byName, out, inc };
}

test('线程根自身直接返回自己；库函数返回空', () => {
  const main = makeFn('main.c#main');
  const task = makeFn('main.c#sensor_task', { threadEntry: true });
  const libTask = makeFn('rtos.c#vTaskDelay', { threadEntry: true, library: true });
  const ix = makeIndex([main, task, libTask], [{ from: 'main.c#main', to: 'main.c#sensor_task', kind: 'spawn', inferred: false }]);
  assert.deepEqual(threadsOfFn(main, ix).map((f) => f.id), ['main.c#main']);
  assert.deepEqual(threadsOfFn(task, ix).map((f) => f.id), ['main.c#sensor_task']);
  assert.deepEqual(threadsOfFn(libTask, ix), []);
});

test('多跳调用追溯归属多个线程，且不穿过其他线程根，遵循 8 层深度上限', () => {
  const main = makeFn('main.c#main');
  const t1 = makeFn('main.c#t1', { threadEntry: true });
  const t2 = makeFn('main.c#t2', { threadEntry: true });
  const helper = makeFn('a.c#helper');
  const shared = makeFn('a.c#shared');
  const chain = Array.from({ length: 9 }, (_, i) => makeFn(`a.c#c${i}`));
  const edges = [
    { from: t1.id, to: helper.id, kind: 'call', inferred: false },
    { from: helper.id, to: shared.id, kind: 'call', inferred: false },
    { from: t2.id, to: shared.id, kind: 'call', inferred: false },
    // main -> t1 是 spawn（不沿 spawn 回溯为 call）；若存在 main -> t1 call 也不穿过线程根 t1
    { from: main.id, to: t1.id, kind: 'call', inferred: false },
    // 8 跳链：t1 -> c0 -> c1 -> ... -> c7 -> c8
    { from: t1.id, to: chain[0].id, kind: 'call', inferred: false },
    ...chain.slice(0, -1).map((c, idx) => ({ from: c.id, to: chain[idx + 1].id, kind: 'call', inferred: false })),
  ];
  const ix = makeIndex([main, t1, t2, helper, shared, ...chain], edges);
  assert.deepEqual(threadsOfFn(shared, ix).map((f) => f.id), ['main.c#t1', 'main.c#t2']);
  // t1 -> c0 (1) ... -> c7 (8) 可达，到 c8 为第 9 跳不可达
  assert.deepEqual(threadsOfFn(chain[7], ix).map((f) => f.id), ['main.c#t1']);
  assert.deepEqual(threadsOfFn(chain[8], ix), []);
});

test('忽略 flow 与库函数调用，孤立中断函数返回空数组', () => {
  const t1 = makeFn('main.c#uart_task', { threadEntry: true });
  const isr = makeFn('usart.c#USART1_IRQHandler');
  const lib = makeFn('lib.c#lib_call', { library: true });
  const ix = makeIndex(
    [t1, isr, lib],
    [
      { from: isr.id, to: t1.id, kind: 'flow', inferred: true },
      { from: lib.id, to: isr.id, kind: 'call', inferred: false },
    ],
  );
  assert.deepEqual(threadsOfFn(isr, ix), []);
});

test('sharedVarsOfFn 区分全局与成员的读写状态', () => {
  const fn = makeFn('a.c#step', {
    class: 'Motor',
    globals: ['g_temp', 'g_alarm'],
    fields: ['speed', 'lock'],
    writes: ['g_alarm', 'speed'],
  });
  assert.deepEqual(sharedVarsOfFn(fn), {
    globals: [
      { name: 'g_temp', write: false },
      { name: 'g_alarm', write: true },
    ],
    fields: [
      { name: 'speed', write: true },
      { name: 'lock', write: false },
    ],
  });
});
