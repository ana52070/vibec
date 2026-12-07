import test from 'node:test';
import assert from 'node:assert/strict';
import { Text } from '@codemirror/state';

test('选中整行含换行符时，定位范围止于最后实际选中行', async () => {
  const { selectionLineRange } = await import('./issueEntry.ts');
  const doc = Text.of(['first', 'second', 'third']);
  assert.deepEqual(selectionLineRange(doc, 0, 6), [1, 1]);
  assert.deepEqual(selectionLineRange(doc, 2, 9), [1, 2]);
  assert.deepEqual(selectionLineRange(doc, 6, 6), [2, 2]);
});

test('函数与选区入口保留定位信息，源码围栏不会被反引号截断', async () => {
  const { functionIssueBody, selectionIssueBody, newIssue } = await import('./issueEntry.ts');
  assert.equal(functionIssueBody({ name: 'sensor_task', file: 'User/main.c', line: 64 }), '涉及函数：sensor_task（User/main.c:64）');
  assert.equal(selectionIssueBody('User/main.c', 4, 6, 'a\n```\nb'), 'User/main.c:4-6\n\n````\na\n```\nb\n````');
  let detail;
  const target = new EventTarget();
  target.addEventListener('vibec:new-issue', e => { detail = e.detail; });
  newIssue('函数信息', target);
  assert.deepEqual(detail, { body: '函数信息' });
  newIssue(undefined, target);
  assert.deepEqual(detail, {});
});

test('状态栏只统计活跃 issue 的待审 PR 与待验收功能', async () => {
  const { loopCounts } = await import('./issueEntry.ts');
  assert.deepEqual(loopCounts(null), { review: 0, uat: 0 });
  assert.deepEqual(loopCounts({ issues: [{ id: 1, status: 'in_progress' }, { id: 2, status: 'awaiting_uat' }, { id: 3, status: 'cancelled' }], prs: [{ issueId: 1, status: 'open' }, { issueId: 1, status: 'changes_requested' }, { issueId: 2, status: 'merged' }, { issueId: 3, status: 'open' }] }), { review: 2, uat: 1 });
});
