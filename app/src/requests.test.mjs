import { test } from 'node:test';
import assert from 'node:assert/strict';
import { requestsPrompt, possiblyHandled, copyRequests } from './requests.ts';

const fn = { id: 'main.c#led', name: 'led', qual: 'led', hash: 'h', file: 'main.c', line: 40 };
const project = { root: 'D:/demo', functions: [fn] };
const base = { id: 'r1', kind: 'modify', target: fn.id, text: '改为 50ms', hash: 'h', status: 'draft', created: 1 };
test('提示词只包含待发送项，保留 ID、定位、草稿关系与新旧规格', () => {
  const p = requestsPrompt([base,
    { ...base, id: 'r2', kind: 'new_fn', parent: fn.id, text: '采样', name: 'sample', lane: fn.id },
    { ...base, id: 'r3', kind: 'new_thread', name: '串口线程', parent: fn.id },
    { ...base, id: 'r4', kind: 'link', to: 'r2', linkKind: 'notify' },
    { ...base, id: 'r5', kind: 'spec', old: { summary: '旧', steps: ['原步骤'] }, new: { summary: '新', steps: ['新步骤'] } },
    { ...base, id: 'excluded', status: 'sent' }], project);
  for (const value of ['r1', 'r2', 'r3', 'r4', 'r5', 'main.c:40', '50ms', '采样', '串口线程', '通知或传数据', '原步骤', '新步骤', 'vibec requests --done', '.vibec/SKILL.md']) assert.ok(p.includes(value), value);
  assert.ok(!p.includes('excluded'));
  assert.equal(requestsPrompt([], project), '');
});
test('可能已处理只推断已发送项，需有效原 hash；新增函数按名字匹配', () => {
  assert.equal(possiblyHandled({ ...base, status: 'sent' }, project), false);
  const changed = { ...project, functions: [{ ...fn, hash: 'changed' }] };
  assert.equal(possiblyHandled({ ...base, status: 'sent' }, changed), true);
  assert.equal(possiblyHandled(base, changed), false);
  assert.equal(possiblyHandled({ ...base, status: 'sent', hash: undefined }, changed), false);
  assert.equal(possiblyHandled({ ...base, kind: 'new_fn', name: 'led', status: 'sent' }, project), true);
});
test('复制等待就地编辑落盘，以最新条目生成提示词并只发送已复制快照', async () => {
  let stored = [{ ...base, status: 'sent' }];
  const pendingSave = Promise.resolve().then(() => { stored = [{ ...base, text: '刚刚编辑的新需求' }]; });
  let copied = '';
  let patches = [];
  await copyRequests(pendingSave, async () => stored, project, async text => { copied = text; }, async values => { patches = values; });
  assert.match(copied, /刚刚编辑的新需求/);
  assert.equal(patches[0].status, 'sent');
  assert.equal(patches[0].expected.text, '刚刚编辑的新需求');
});
test('剪贴板失败保留待发送，不能调用状态保存', async () => {
  let marked = false;
  await assert.rejects(copyRequests(Promise.resolve(), async () => [base], project, async () => { throw new Error('clipboard denied'); }, async () => { marked = true; }), /clipboard denied/);
  assert.equal(marked, false);
});
