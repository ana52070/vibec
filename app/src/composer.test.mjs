import { test } from 'node:test';
import assert from 'node:assert/strict';
import { canCollapseComposer } from './composer/model.ts';
test('加入上下文后的两秒保护外部点击，之后允许收起', () => {
  assert.equal(canCollapseComposer(1000, 1000), false);
  assert.equal(canCollapseComposer(2999, 1000), false);
  assert.equal(canCollapseComposer(3000, 1000), true);
  assert.equal(canCollapseComposer(1000, null), true);
});
