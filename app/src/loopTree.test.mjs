import test from 'node:test';
import assert from 'node:assert/strict';
import { buildTree, graphWidth } from './loop/treeModel.ts';

// 主干 m1 → 开 issue#1（feat 提交 f1，PR 1-1 合并 p1）→ 合并到主干 m2；issue#2 有一个待审 PR（头 q1）
const commits = [
  { sha: 'q1', short: 'q1', subject: 'PR 2-1 改动', parents: ['m2'], refs: ['pr/2-a'], time: 5 },
  { sha: 'm2', short: 'm2', subject: '合并 issue #1', parents: ['m1', 'p1'], refs: ['main'], time: 4 },
  { sha: 'p1', short: 'p1', subject: '合并小 PR 1-1', parents: ['m1', 'f1'], refs: [], time: 3 },
  { sha: 'f1', short: 'f1', subject: 'PR 1-1 改动', parents: ['m1'], refs: [], time: 2 },
  { sha: 'm1', short: 'm1', subject: '初始', parents: [], refs: [], time: 1 },
];
const state = {
  isRepo: true, currentBranch: 'main', mainHead: 'm2', warnings: [], userSteps: [],
  graph: { commits, branches: [{ name: 'main', head: 'm2', kind: 'main', issueId: null, prId: null }] },
  issues: [
    { id: 1, title: '已完成', body: '', status: 'closed', branch: 'feat/1-a', base: 'main', created: 1, finalSummary: '', forkCommit: 'm1', acceptedCommit: 'p1', needsSync: false, needsTutorial: false, mergedSha: 'm2' },
    { id: 2, title: '进行中', body: '', status: 'in_progress', branch: 'feat/2-b', base: 'main', created: 2, finalSummary: '', featHead: 'm2', forkCommit: 'm2', acceptedCommit: null, needsSync: false, needsTutorial: false, mergedSha: null },
  ],
  prs: [
    { id: '1-1', issueId: 1, branch: 'pr/1-a', title: 'a', sections: {}, status: 'merged', stackOn: null, created: 1, mergedSha: 'p1', comments: [], diff: [], checkFindings: 0, checkDetails: [], head: 'f1', baseCommit: 'm1', blocked: false },
    { id: '2-1', issueId: 2, branch: 'pr/2-a', title: 'b', sections: {}, status: 'changes_requested', stackOn: null, created: 2, mergedSha: null, comments: [{ id: 'c', author: 'user', fnName: null, file: null, line: null, text: 'x', at: 1, resolved: false, replies: [] }], diff: [], checkFindings: 0, checkDetails: [], head: 'q1', baseCommit: 'm2', blocked: false },
  ],
  uats: [{ issueId: 1, tutorial: [], tutorialHash: 'h', valid: true, report: { commit: 'p1', verdict: 'pass', submittedAt: 1, tutorialHash: 'h', steps: [] } }],
};

test('提交归属：主干第一父链属于 main，feat 与 PR 提交归属对应 issue', () => {
  const m = buildTree(state);
  const own = Object.fromEntries(m.rows.map(r => [r.commit.sha, r.owner]));
  assert.deepEqual(own.m1, { kind: 'main' });
  assert.deepEqual(own.m2, { kind: 'main' });
  assert.deepEqual(own.f1, { kind: 'issue', issueId: 1 });
  assert.deepEqual(own.p1, { kind: 'issue', issueId: 1 });
  assert.deepEqual(own.q1, { kind: 'issue', issueId: 2 });
});

test('行标注：最终合并带 UAT 勾，待审 PR 有红点，选中目标正确', () => {
  const m = buildTree(state);
  const row = sha => m.rows.find(r => r.commit.sha === sha);
  assert.equal(row('m2').node, 'final');
  assert.equal(row('m2').uat, true);
  assert.deepEqual(row('m2').select, { kind: 'final', issueId: 1 });
  assert.ok(row('m2').pills.some(p => p.text.startsWith('#2 进行中')), '主干头上显示进行中 issue 的胶囊');
  assert.equal(row('q1').node, 'pr');
  assert.equal(row('q1').alert, true);
  assert.deepEqual(row('q1').select, { kind: 'pr', prId: '2-1' });
  assert.ok(row('q1').pills.some(p => p.text.includes('已打回') && p.tone === 'bad'));
  assert.equal(row('p1').node, 'pr');
});

test('车道颜色：PR 分支在最新时也不会把主干染色；已完成 issue 紫、有打回红', () => {
  const m = buildTree(state);
  const row = sha => m.rows.find(r => r.commit.sha === sha);
  // m2 → m1 是主干第一父边：墨色
  assert.ok(row('m2').segments.some(s => s.half === 'bottom' && s.tone === 'main'));
  // m2 的合并边（第二父 p1）用 issue#1 的颜色
  assert.ok(row('m2').segments.some(s => s.half === 'bottom' && s.tone === 'purple'));
  // q1（被打回 PR 头）指向 m2 的边是红色
  assert.ok(row('q1').segments.some(s => s.half === 'bottom' && s.tone === 'bad'));
  assert.equal(row('q1').tone, 'bad');
  assert.equal(row('m1').tone, 'main');
  assert.equal(row('f1').tone, 'purple');
});
test('已合并 PR 的原提交头仍显示为空心 PR 节点，并能进入审阅记录', () => {
 const row=buildTree(state).rows.find(r=>r.commit.sha==='f1');
 assert.equal(row.node,'pr');
 assert.deepEqual(row.select,{kind:'pr',prId:'1-1'});
 const edge=buildTree(state).rows.find(r=>r.commit.sha==='q1').segments.find(s=>s.half==='bottom');
 assert.equal(edge.issueId,2);
});

test('graphWidth 动态收窄左列空白并随车道扩展', () => {
  assert.equal(graphWidth(1), 52);
  assert.equal(graphWidth(2), 52);
  assert.equal(graphWidth(3), 68);
  assert.equal(graphWidth(4), 88);
});
