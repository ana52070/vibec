import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layoutGitGraph } from './GitGraph.ts';

const c = (sha, ...parents) => ({ sha, parents });
test('线性历史同列连接，根提交终止，不修改输入', () => {
  const input = [c('c', 'b'), c('b', 'a'), c('a')];
  const copy = structuredClone(input);
  const graph = layoutGitGraph(input);
  assert.deepEqual(graph.rows.map(r => r.lane), [0, 0, 0]);
  assert.deepEqual(graph.rows.map(r => r.bottom.map(l => l.lane)), [[0], [0], []]);
  assert.equal(graph.rows[0].segments.length, 1);
  assert.equal(graph.rows[1].segments.length, 2);
  assert.equal(graph.rows[2].segments.length, 1);
  assert.deepEqual(input, copy);
});
test('合并分开两条历史并在共同祖先汇合', () => {
  const graph = layoutGitGraph([c('m', 'a', 'b'), c('a', 'r'), c('b', 'r'), c('r')]);
  assert.deepEqual(graph.rows.map(r => r.lane), [0, 0, 1, 0]);
  assert.equal(graph.width, 2);
  assert.deepEqual(graph.rows[0].bottom.map(l => l.lane), [0, 1]);
  assert.ok(graph.rows[0].segments.some(s => s.from === 0 && s.to === 1));
  assert.ok(graph.rows[2].segments.some(s => s.from === 1 && s.to === 0));
  assert.deepEqual(graph.rows[2].bottom.map(l => l.lane), [0]);
});
test('未合并分支并行且穿过无关提交，连续区域保持颜色', () => {
  const graph = layoutGitGraph([c('x', 'a'), c('y', 'b'), c('a', 'r'), c('b', 'r'), c('r')]);
  assert.deepEqual(graph.rows.map(r => r.lane), [0, 1, 0, 1, 0]);
  assert.deepEqual(graph.rows[1].bottom.map(l => l.lane), [0, 1]);
  assert.equal(graph.rows[0].color, graph.rows[2].color);
  assert.ok(graph.rows[1].segments.some(s => s.from === 0 && s.to === 0 && s.half === 'top'));
});
test('空列表、筛选缺失父节点及截断不会产生幽灵 lane', () => {
  assert.deepEqual(layoutGitGraph([]), { rows: [], width: 1 });
  const graph = layoutGitGraph([c('a', 'missing'), c('b', 'missing')]);
  assert.deepEqual(graph.rows.map(r => r.lane), [0, 0]);
  assert.ok(graph.rows.every(r => r.bottom.length === 0));
});
test('多父合并所有父边可见，释放空列后复用', () => {
  const graph = layoutGitGraph([c('m', 'a', 'b', 'c'), c('a'), c('d'), c('b'), c('c')]);
  assert.equal(graph.width, 3);
  assert.deepEqual(graph.rows.map(r => r.lane), [0, 0, 0, 1, 2]);
  assert.equal(graph.rows[0].bottom.length, 3);
});
