import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildLoopPrompt, loopItems, copyLoopPrompt, copyPreparedPrompt } from './loopPrompt.ts';
const fn = { id: 'f', qual: 'run', file: 'main.c', line: 4, hash: 'h', status: 'stale', annotation: { note: '频率？' } };
const request = { id: 'q', kind: 'question', text: '为何等待？', file: 'main.c', line: [4, 6], quote: 'wait();', status: 'draft', created: 1 };
const input = { project: { root: 'D:/demo', functions: [fn] }, requests: [request], answers: [{ fn, answer: { choice: '50ms', question: '频率？' } }], notes: '测试记录', attachNotes: true, extra: '使用中文' };
test('汇总回答、提问、补写与笔记，保留定位和执行规则', () => {
 const items = loopItems(input); assert.equal(items.length, 4);
 const text = buildLoopPrompt(input).text;
 for (const value of ['本轮共 4 项', '50ms', '为何等待？', 'main.c:4-6', 'wait();', '只回答', '--done q', '使用中文', '测试记录', '.vibec/SKILL.md']) assert.ok(text.includes(value), value);
});
test('取消勾选的条目不泄漏到原文；没有待补写函数时隐藏基础任务', () => {
 const result = buildLoopPrompt({ ...input, excluded: ['answer:f', 'request:q', 'notes', 'base'] });
 assert.equal(result.text, ''); assert.equal(result.items.length, 0);
 assert.equal(loopItems({ ...input, project: { ...input.project, functions: [{ ...fn, status: 'fresh' }] } }).some(x => x.id === 'base'), false);
});
test('复制等保存、读取最新快照，仅标记选中草稿，剪贴板失败不标记', async () => {
 let saved = false, patches = [], copied = '';
 await copyLoopPrompt(Promise.resolve().then(() => { saved = true; }), async () => { assert.ok(saved); return [request, { ...request, id: 'skip' }]; }, { ...input, excluded: ['request:skip'] }, async t => { copied = t; }, async p => { patches = p; });
 assert.ok(copied.includes('为何等待')); assert.deepEqual(patches.map(x => x.id), ['q']); assert.equal(patches[0].expected, request);
 patches = []; await assert.rejects(copyLoopPrompt(Promise.resolve(), async () => [request], input, async () => { throw Error('denied'); }, async p => { patches = p; }), /denied/); assert.deepEqual(patches, []);
});
test('预览复制使用展示的原文与条目快照，外部更新不会被误标发送', async () => {
 const preview = buildLoopPrompt(input);
 let copied = '', patches = [];
 await copyPreparedPrompt(preview, async text => { copied = text; }, async values => { patches = values; });
 assert.equal(copied, preview.text);
 assert.equal(patches[0].expected.text, '为何等待？');
 assert.deepEqual(patches.map(p => p.id), ['q']);
});
test('新增、关系和规格保留函数锚点、草稿依赖与新旧步骤', () => {
 const result = buildLoopPrompt({ ...input, requests: [
  { ...request, id: 'new', kind: 'new_fn', name: 'sample', parent: 'f', lane: 'f', text: '采样' },
  { ...request, id: 'thread', kind: 'new_thread', name: '采样线程', parent: 'f' },
  { ...request, id: 'link', kind: 'link', target: 'f', to: 'new', linkKind: 'notify' },
  { ...request, id: 'spec', kind: 'spec', target: 'f', old: { summary: '旧说明', steps: ['旧步骤'] }, new: { summary: '新说明', steps: ['新步骤'] } },
  { ...request, id: 'sent', status: 'sent' },
 ] });
 for (const value of ['sample [new]', 'main.c:4', '采样线程', '通知或传数据', '旧步骤', '新步骤']) assert.ok(result.text.includes(value), value);
 assert.ok(!result.text.includes('[id: sent]'));
});
test('可能过期数量附加到补写说明条目，且库函数不计入', () => {
 const suspectFn = { ...fn, id: 's', status: 'fresh', suspect: ['调用的 read_temp 改过'] };
 const libSuspect = { ...fn, id: 'l', library: true, status: 'fresh', suspect: ['调用的 x 改过'] };
 const both = loopItems({ ...input, project: { ...input.project, functions: [fn, suspectFn, libSuspect] } }).find(x => x.id === 'base');
 assert.ok(both && both.summary.includes('另有 1 个可能过期') && both.text.includes('另有 1 个可能过期'));
 const onlySuspect = loopItems({ ...input, project: { ...input.project, functions: [suspectFn, libSuspect] } }).find(x => x.id === 'base');
 assert.ok(onlySuspect && onlySuspect.summary.includes('1 个函数说明可能过期') && onlySuspect.text.includes('vibec stale'));
 const none = loopItems({ ...input, project: { ...input.project, functions: [{ ...fn, status: 'fresh' }, libSuspect] } }).find(x => x.id === 'base');
 assert.equal(none, undefined);
});
