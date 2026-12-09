import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { computeCallEdgePoints, roundedPath, routeFlow } from './routing.ts';

const box = (x, y, width = 224, height = 85) => ({ x, y, width, height });

test('共线对向且无遮挡时保持直线，即使存在缩放引起的亚像素误差', () => {
  const straightY = computeCallEdgePoints(
    { x: 112, y: 100 },
    { x: 112.4, y: 180 },
    [box(400, 100)],
    'bottom',
    'top',
  );
  assert.equal(straightY.length, 2);
  assert.deepEqual(straightY, [{ x: 112, y: 100 }, { x: 112.4, y: 180 }]);

  const straightX = computeCallEdgePoints(
    { x: 240, y: 40 },
    { x: 320, y: 39.5 },
    [],
    'right',
    'left',
  );
  assert.equal(straightX.length, 2);
  assert.deepEqual(straightX, [{ x: 240, y: 40 }, { x: 320, y: 39.5 }]);
});

test('共线但中间存在卡片遮挡时，绕行保持正交而不是直线穿过', () => {
  const obstacle = box(12, 140, 224, 85);
  const pts = computeCallEdgePoints(
    { x: 112, y: 100 },
    { x: 112, y: 300 },
    [obstacle],
    'bottom',
    'top',
  );
  assert.ok(pts.length > 2, '有遮挡时必须正交绕行');
  for (let i = 1; i < pts.length; i++) {
    assert.ok(pts[i].x === pts[i - 1].x || pts[i].y === pts[i - 1].y, '每段都必须水平或竖直');
  }
});

test('非共线拖动与短间距顺序边按正交圆角规则计算，不退化为斜线或反向折返', () => {
  const pts = computeCallEdgePoints(
    { x: 112, y: 185 },
    { x: 152, y: 217 },
    [],
    'bottom',
    'top',
  );
  assert.deepEqual(pts, [
    { x: 112, y: 185 },
    { x: 112, y: 201 },
    { x: 152, y: 201 },
    { x: 152, y: 217 },
  ]);
  const svg = roundedPath(pts, 6);
  assert.ok(svg.includes('Q112,201'), '非共线拐角应生成圆角路径');

  const horiz = routeFlow({ x: 240, y: 60 }, { x: 264, y: 90 }, [], 252, { x: 1, y: 0 }, { x: -1, y: 0 });
  assert.deepEqual(horiz, [
    { x: 240, y: 60 },
    { x: 252, y: 60 },
    { x: 252, y: 90 },
    { x: 264, y: 90 },
  ]);
});

test('手工重连到非面对面端口时仍保持正交折线', () => {
  const pts = computeCallEdgePoints(
    { x: 224, y: 42 },
    { x: 320, y: 10 },
    [box(0, 0), box(280, 10)],
    'right',
    'top',
  );
  assert.ok(pts.length >= 3);
  for (let i = 1; i < pts.length; i++) {
    assert.ok(pts[i].x === pts[i - 1].x || pts[i].y === pts[i - 1].y);
  }
});

test('CallEdge 移除拖动专用直线退化，且卡片宽度无 CSS 过渡延迟导致句柄中心漂移', () => {
  const fw = fs.readFileSync(path.join(import.meta.dirname, 'Framework.tsx'), 'utf8');
  assert.equal(/\bd\.straight\s*\|\|\s*d\.dragging\b/.test(fw), false, 'CallEdge 不能再用 d.dragging 退化为两点直线');
  const css = fs.readFileSync(path.join(import.meta.dirname, 'framework.css'), 'utf8');
  const boxRule = css.match(/\.fw-box\s*\{[^}]*\}/)?.[0] ?? '';
  assert.equal(/transition:[^;]*\bwidth\b/.test(boxRule), false, '.fw-box 不能对 width 做 CSS 过渡，避免 ResizeObserver 测到过期句柄中心');
});

test('拖动预览在近路被挡时仍使用贴端口的圆角正交折线', () => {
  const start = { x: 0, y: 10 }, end = { x: 260, y: 60 };
  const points = computeCallEdgePoints(start, end, [box(100, 18, 52, 35)], 'right', 'left', 0, 1, true);
  assert.deepEqual(points[0], start);
  assert.deepEqual(points.at(-1), end);
  assert.ok(roundedPath(points, 6).includes(' Q'));
  assert.ok(points.slice(1).every((point, i) => point.x === points[i].x || point.y === points[i].y));
});
