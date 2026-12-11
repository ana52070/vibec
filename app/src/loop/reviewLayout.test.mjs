import test from 'node:test';
import assert from 'node:assert/strict';
import {
  countReviewLayoutEdits,
  hasReviewLayoutPatch,
  projectWithReviewLayout,
  reviewHidden,
  updateReviewEdgeSides,
  updateReviewPage,
} from './reviewLayout.ts';

const project = (views = {}) => ({
  root: 'D:/repo',
  functions: [],
  edges: [],
  threadMap: { roots: [], groups: {}, edges: [] },
  globals: [],
  classes: [],
  findings: [],
  layout: { views },
});

test('PR 审查布局差量记录坐标、展开状态、工具折叠与连线端点，并统计编辑数', () => {
  let patch = {};
  assert.equal(hasReviewLayoutPatch(patch), false);
  assert.equal(countReviewLayoutEdits(patch), 0);

  patch = updateReviewPage(
    patch,
    'main',
    { positions: { a: [10, 20] }, expanded: ['old'], expandedTools: [] },
    { positions: { a: [10, 20], b: [42, 88] }, expanded: ['open'], expandedTools: ['t1'] },
  );
  patch = updateReviewEdgeSides(patch, { e1: [1, 3], e2: [0, 2] }, { e1: [2, 0] });

  assert.equal(hasReviewLayoutPatch(patch), true);
  assert.equal(countReviewLayoutEdits(patch), 6);
  assert.deepEqual(patch, {
    pages: {
      main: {
        positions: { b: [42, 88] },
        expanded: { old: false, open: true },
        expandedTools: { t1: true },
      },
    },
    edgeSides: { e1: [2, 0], e2: null },
  });
});

test('projectWithReviewLayout 仅在副本上叠加页面、隐藏与连线端点改动，不污染 baseline', () => {
  const baseline = project({
    'framework.v4': {
      main: { positions: { keep: [3, 4] }, expanded: ['old', 'keep'], expandedTools: [] },
    },
    'framework.v4.hidden': { 'a.c#f': true },
    'framework.v4.edgeSides': { e1: [0, 2], e2: [1, 3] },
  });
  const snapshot = project();
  const patch = {
    pages: {
      main: {
        positions: { moved: [42, 18] },
        expanded: { open: true, old: false },
        expandedTools: { leaf: true },
      },
    },
    hidden: { 'a.c#f': false, 'a.c#g': true },
    edgeSides: { e1: [3, 1], e2: null },
  };

  const overlaid = projectWithReviewLayout(snapshot, baseline, patch);
  assert.deepEqual(baseline.layout.views['framework.v4'].main.positions, { keep: [3, 4] });
  assert.deepEqual(baseline.layout.views['framework.v4'].main.expanded, ['old', 'keep']);
  assert.deepEqual(baseline.layout.views['framework.v4.edgeSides'], { e1: [0, 2], e2: [1, 3] });

  assert.deepEqual(overlaid.layout.views['framework.v4'].main.positions, { keep: [3, 4], moved: [42, 18] });
  assert.deepEqual(overlaid.layout.views['framework.v4'].main.expanded.sort(), ['keep', 'open']);
  assert.deepEqual(overlaid.layout.views['framework.v4'].main.expandedTools, ['leaf']);
  assert.deepEqual(overlaid.layout.views['framework.v4.edgeSides'], { e1: [3, 1] });
  assert.deepEqual([...reviewHidden(baseline, patch)], ['a.c#g']);
});
