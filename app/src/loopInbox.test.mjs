import test from 'node:test';
import assert from 'node:assert/strict';
import { inboxGroups } from './loop/pageModel.ts';

test('收件箱按事项分组：冲突优先、每个待审 PR 一行、完成项不出现', () => {
  const state = {
    issues: [
      { id: 1, status: 'in_progress', syncConflict: true },
      { id: 2, status: 'in_progress' },
      { id: 3, status: 'awaiting_uat' },
      { id: 4, status: 'open' },
      { id: 5, status: 'closed' },
    ],
    prs: [
      { id: '1-1', issueId: 1, status: 'open' },
      { id: '2-1', issueId: 2, status: 'open' },
      { id: '2-2', issueId: 2, status: 'changes_requested' },
      { id: '3-1', issueId: 3, status: 'merged' },
    ],
  };
  const groups = inboxGroups(state);
  assert.deepEqual(groups.map(g => g.label), ['待审 PR', '打回与冲突', '待验收', '等 AI']);
  assert.deepEqual(groups[0].items, [{ kind: 'pr', prId: '2-1' }]);
  assert.deepEqual(groups[1].items, [{ kind: 'issue', issueId: 1 }, { kind: 'pr', prId: '2-2' }]);
  assert.deepEqual(groups[2].items, [{ kind: 'final', issueId: 3 }]);
  assert.deepEqual(groups[3].items, [{ kind: 'issue', issueId: 4 }]);
});
