import { test } from 'node:test';
import assert from 'node:assert/strict';
import { requestsPrompt, verifyRequest, doneMismatchText, copyRequests } from './requests.ts';

const fn = { id: 'main.c#led', name: 'led', qual: 'led', hash: 'h', file: 'main.c', line: 40, threadEntry: false, annotation: null };
const mainFn = { id: 'main.c#main', name: 'main', qual: 'main', hash: 'hm', file: 'main.c', line: 1, threadEntry: false, annotation: null };
const taskFn = { id: 'main.c#uart_task', name: 'uart_task', qual: 'uart_task', hash: 'ht', file: 'main.c', line: 80, threadEntry: true, annotation: null };
const project = { root: 'D:/demo', functions: [mainFn, fn], edges: [], flows: [] };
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

test('变更单核对只检查 sent/done 条目，draft/dropped 返回 null', () => {
  assert.equal(verifyRequest({ ...base, status: 'draft' }, project), null);
  assert.equal(verifyRequest({ ...base, status: 'dropped' }, project), null);
});

test('new_fn 核对：函数是否出现、真实 parent 调用边是否建立', () => {
  const missing = verifyRequest({ ...base, kind: 'new_fn', name: 'sample', parent: mainFn.id, status: 'sent' }, project);
  assert.equal(missing.state, 'mismatch');
  assert.match(missing.reason, /未在工程中找到函数 sample/);

  const sampleFn = { ...fn, id: 'main.c#sample', name: 'sample', qual: 'sample' };
  const noCallProject = { ...project, functions: [mainFn, fn, sampleFn] };
  const noCall = verifyRequest({ ...base, kind: 'new_fn', name: 'sample', parent: mainFn.id, status: 'done', doneNote: '已加' }, noCallProject);
  assert.equal(noCall.state, 'mismatch');
  assert.match(noCall.reason, /函数已出现，但没有被 main 调用/);
  assert.match(doneMismatchText({ ...base, kind: 'new_fn', name: 'sample', parent: mainFn.id, status: 'done', doneNote: '已加' }, noCall), /AI 标记完成，但没找到对应的调用/);

  const withCallProject = { ...noCallProject, edges: [{ from: mainFn.id, to: sampleFn.id, kind: 'call', inferred: false }] };
  const verified = verifyRequest({ ...base, kind: 'new_fn', name: 'sample', parent: mainFn.id, status: 'sent' }, withCallProject);
  assert.equal(verified.state, 'verified');

  // 无 parent 或 parent 为草稿 ID 时，函数出现即可核实
  const noParent = verifyRequest({ ...base, kind: 'new_fn', name: 'sample()', parent: 'draft-1', status: 'sent' }, noCallProject);
  assert.equal(noParent.state, 'verified');
});

test('new_thread 核对：要求线程入口与可选 spawn 边', () => {
  const notEntry = verifyRequest({ ...base, kind: 'new_thread', name: 'led', status: 'sent' }, project);
  assert.equal(notEntry.state, 'mismatch');
  assert.match(notEntry.reason, /未识别为线程入口/);

  const pWithTask = { ...project, functions: [mainFn, fn, taskFn], edges: [] };
  const noSpawn = verifyRequest({ ...base, kind: 'new_thread', name: 'uart_task', parent: mainFn.id, status: 'sent' }, pWithTask);
  assert.equal(noSpawn.state, 'mismatch');
  assert.match(noSpawn.reason, /没有被 main 启动/);

  const pSpawned = { ...pWithTask, edges: [{ from: mainFn.id, to: taskFn.id, kind: 'spawn', inferred: false }] };
  const ok = verifyRequest({ ...base, kind: 'new_thread', name: 'uart_task', parent: mainFn.id, status: 'done' }, pSpawned);
  assert.equal(ok.state, 'verified');

  const noStarter = verifyRequest({ ...base, kind: 'new_thread', name: 'uart_task', parent: null, status: 'sent' }, pWithTask);
  assert.equal(noStarter.state, 'verified');
});

test('link 核对：call 检查 call 边（支持草稿端点），notify 保持 unknown 且识别 AI flow', () => {
  const sampleFn = { ...fn, id: 'main.c#sample', name: 'sample', qual: 'sample' };
  const draftTo = { ...base, id: 'd_sample', kind: 'new_fn', name: 'sample', status: 'done' };
  const callReq = { ...base, kind: 'link', target: mainFn.id, to: 'd_sample', linkKind: 'call', status: 'done', doneNote: '已接通' };

  const missingCall = verifyRequest(callReq, { ...project, functions: [mainFn, sampleFn] }, [callReq, draftTo]);
  assert.equal(missingCall.state, 'mismatch');
  assert.match(doneMismatchText(callReq, missingCall), /AI 标记完成，但没找到对应的调用/);

  const verifiedCall = verifyRequest(callReq, { ...project, functions: [mainFn, sampleFn], edges: [{ from: mainFn.id, to: sampleFn.id, kind: 'call', inferred: false }] }, [callReq, draftTo]);
  assert.equal(verifiedCall.state, 'verified');

  const notifyReq = { ...base, kind: 'link', target: fn.id, to: taskFn.id, linkKind: 'notify', status: 'sent' };
  const noFlow = verifyRequest(notifyReq, { ...project, functions: [mainFn, fn, taskFn] });
  assert.equal(noFlow.state, 'unknown');
  assert.equal(noFlow.reason, '通知/传数据需人工确认');

  const withFlow = verifyRequest(notifyReq, { ...project, functions: [mainFn, fn, taskFn], flows: [{ from: fn.id, to: taskFn.id, kind: 'flow', label: '队列', inferred: true }] });
  assert.equal(withFlow.state, 'unknown');
  assert.match(withFlow.reason, /AI 已登记数据流（非解析事实）/);
});

test('modify 与 spec 核对：hash 变化仍为 unknown 需人工审阅；spec 对比新规格说明', () => {
  const unchanged = verifyRequest({ ...base, kind: 'modify', status: 'sent' }, project);
  assert.equal(unchanged.state, 'mismatch');
  assert.match(unchanged.reason, /未变化/);

  const changedProject = { ...project, functions: [mainFn, { ...fn, hash: 'h2', annotation: { hash: 'h2', summary: '旧说明', steps: [], updated: 1 } }] };
  const modChanged = verifyRequest({ ...base, kind: 'modify', status: 'sent' }, changedProject);
  assert.equal(modChanged.state, 'unknown');
  assert.equal(modChanged.reason, '代码已改动，是否符合要求需你审阅');

  const noHash = verifyRequest({ ...base, kind: 'modify', hash: undefined, status: 'sent' }, changedProject);
  assert.equal(noHash.state, 'unknown');

  const specMismatchSummary = verifyRequest({
    ...base,
    kind: 'spec',
    status: 'sent',
    old: { summary: '旧说明', steps: [] },
    new: { summary: '新规格说明', steps: ['第一步'] },
  }, changedProject);
  assert.equal(specMismatchSummary.state, 'unknown');
  assert.match(specMismatchSummary.reason, /说明未更新为新规格/);

  const specSyncedProject = { ...project, functions: [mainFn, { ...fn, hash: 'h2', annotation: { hash: 'h2', summary: '新规格说明', steps: ['第一步'], updated: 1 } }] };
  const specSynced = verifyRequest({
    ...base,
    kind: 'spec',
    status: 'sent',
    old: { summary: '旧说明', steps: [] },
    new: { summary: '新规格说明', steps: ['第一步'] },
  }, specSyncedProject);
  assert.equal(specSynced.state, 'unknown');
  assert.equal(specSynced.reason, '代码已改动，是否符合要求需你审阅');
});

test('question 核对：done 且有 doneNote 才为 verified', () => {
  const waiting = verifyRequest({ ...base, kind: 'question', status: 'sent' }, project);
  assert.equal(waiting.state, 'unknown');

  const emptyDone = verifyRequest({ ...base, kind: 'question', status: 'done', doneNote: '   ' }, project);
  assert.equal(emptyDone.state, 'mismatch');

  const answered = verifyRequest({ ...base, kind: 'question', status: 'done', doneNote: '等待串口数据' }, project);
  assert.equal(answered.state, 'verified');
  assert.equal(answered.reason, '已回答');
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
