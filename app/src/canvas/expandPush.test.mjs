import test from 'node:test';
import assert from 'node:assert/strict';
import { resolveExpandCollisions } from './expandPush.ts';

const size = { width: 200, height: 100 };

test('展开卡片保持锚定，右侧邻居向右让出间距', () => {
  const base = { main: [0, 0], right: [350, 30] };
  const result = resolveExpandCollisions(base, { main: { width: 400, height: 400 }, right: size }, new Set(['main']));
  assert.deepEqual(result.main, [0, 0]);
  assert.deepEqual(result.right, [428, 30]);
});

test('下方邻居向下推开，上方和左侧邻居沿反方向离开', () => {
  const result = resolveExpandCollisions(
    { main: [0, 0], below: [20, 350], above: [0, -80], left: [-150, 20] },
    { main: { width: 400, height: 400 }, below: size, above: size, left: size },
    new Set(['main']),
  );
  assert.deepEqual(result.below, [20, 428]);
  assert.deepEqual(result.above, [0, -128]);
  assert.deepEqual(result.left, [-228, 20]);
});

test('碰撞最多通过十二轮级联传递，三张卡片互不重叠', () => {
  const result = resolveExpandCollisions(
    { main: [0, 0], a: [250, 0], b: [320, 0], c: [390, 0] },
    { main: { width: 300, height: 300 }, a: size, b: size, c: size },
    new Set(['main']),
    20,
  );
  assert.deepEqual(result.a, [320, 0]);
  assert.deepEqual(result.b, [540, 0]);
  assert.deepEqual(result.c, [760, 0]);
});

test('收起展开卡片时直接恢复基准坐标', () => {
  const base = { main: [0, 0], a: [250, 0], b: [320, 0] };
  assert.deepEqual(resolveExpandCollisions(base, {}, new Set()), base);
});

test('计算不修改基础坐标，返回坐标数组也不共享引用', () => {
  const base = { main: [0, 0], a: [250, 0] };
  const snapshot = structuredClone(base);
  const result = resolveExpandCollisions(base, { main: { width: 300, height: 300 }, a: size }, new Set(['main']));
  assert.deepEqual(base, snapshot);
  result.main[0] = 999;
  assert.deepEqual(base, snapshot);
});
