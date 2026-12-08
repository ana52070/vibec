import test from 'node:test';
import assert from 'node:assert/strict';
import { inboxGroups, sidebarSections } from './loop/pageModel.ts';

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

test('sidebarSections 直接展开待我处理路由、进行中 issue 下挂未合并 PR、已完成可归档', () => {
  const state = {
    issues: [
      { id: 1, title: '冲突项', status: 'in_progress', syncConflict: true },
      { id: 2, title: '主开发', status: 'in_progress' },
      { id: 3, title: '可验收', status: 'awaiting_uat' },
      { id: 4, title: '已完成', status: 'closed' },
      { id: 5, title: '已取消', status: 'cancelled' },
    ],
    prs: [
      { id: '2-1', issueId: 2, title: '修布局', status: 'open' },
      { id: '2-2', issueId: 2, title: '已合入', status: 'merged' },
      { id: '3-1', issueId: 3, title: '收尾', status: 'merged' },
    ],
  };
  const sections = sidebarSections(state);
  assert.deepEqual(
    sections.todo.map(t => ({ key: t.key, route: t.route })),
    [
      { key: 'pr:2-1', route: { page: 'pr', prId: '2-1' } },
      { key: 'conflict:1', route: { page: 'final', issueId: 1 } },
      { key: 'final:3', route: { page: 'final', issueId: 3 } },
    ],
  );
  assert.deepEqual(sections.active.map(a => a.issue.id), [1, 2, 3]);
  assert.deepEqual(sections.active.find(a => a.issue.id === 2)?.pendingPrs.map(p => p.id), ['2-1']);
  assert.deepEqual(sections.archived.map(i => i.id), [4, 5]);
});
