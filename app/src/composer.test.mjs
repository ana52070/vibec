import { test } from 'node:test';
import assert from 'node:assert/strict';
import { canCollapseComposer, MAX_HISTORY, parseHistory, promptOptions } from './composer/model.ts';

test('加入上下文后的两秒保护外部点击，之后允许收起', () => {
  assert.equal(canCollapseComposer(1000, 1000), false);
  assert.equal(canCollapseComposer(2999, 1000), false);
  assert.equal(canCollapseComposer(3000, 1000), true);
  assert.equal(canCollapseComposer(1000, null), true);
});

test('promptOptions 真实传递 includeDrafts 开关，默认关闭并支持显式开启', () => {
  assert.equal(promptOptions([], 'extra', '').includeDrafts, false);
  assert.equal(promptOptions([], 'extra', '', false).includeDrafts, false);
  assert.equal(promptOptions([], 'extra', '', true).includeDrafts, true);
});

test('parseHistory 容错解析历史记录并限制最多保留 40 条', () => {
  assert.deepEqual(parseHistory(null), []);
  assert.deepEqual(parseHistory('{broken json'), []);
  assert.deepEqual(parseHistory('{"not":"array"}'), []);
  const entries = Array.from({ length: 45 }, (_, idx) => ({
    id: `h-${idx}`,
    root: 'D:/proj',
    at: 1000 + idx,
    text: `prompt ${idx}`,
    count: idx,
  }));
  const mixed = JSON.stringify([null, { id: 123 }, ...entries]);
  const parsed = parseHistory(mixed);
  assert.equal(parsed.length, MAX_HISTORY);
  assert.equal(parsed[0].id, 'h-0');
  assert.equal(parsed[39].id, 'h-39');
});
