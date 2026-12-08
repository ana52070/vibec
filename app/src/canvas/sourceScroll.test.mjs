import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { computeNearestScrollTop, scrollSourceContainerToHighlight } from './sourceScroll.ts';

test('computeNearestScrollTop 仅在目标超出源码容器可见区时计算最小偏移，折叠时返回 null', () => {
  assert.equal(computeNearestScrollTop({ scrollTop: 50, clientHeight: 0, targetTop: 200, targetHeight: 20 }), null);
  assert.equal(computeNearestScrollTop({ scrollTop: 100, clientHeight: 200, targetTop: 140, targetHeight: 20 }), null);
  assert.equal(computeNearestScrollTop({ scrollTop: 100, clientHeight: 200, targetTop: 60, targetHeight: 20 }), 60);
  assert.equal(computeNearestScrollTop({ scrollTop: 100, clientHeight: 200, targetTop: 310, targetHeight: 20 }), 130);
  assert.equal(computeNearestScrollTop({ scrollTop: 0, clientHeight: 120, targetTop: 200, targetHeight: 160 }), 200);
});

test('长面板联动只调整内部源码容器 scrollTop，不触发外层检查器滚动且折叠态不自动打开', () => {
  const outerInspector = { scrollTop: 420 };
  let scrollIntoViewCalled = 0;
  let scrollToArgs = null;
  const container = {
    scrollTop: 20,
    clientHeight: 200,
    clientTop: 1,
    getBoundingClientRect: () => ({ top: 100 }),
    scrollTo: (opts) => {
      scrollToArgs = opts;
      container.scrollTop = opts.top;
    },
  };
  const hiElement = {
    getBoundingClientRect: () => ({ top: 351, height: 24 }),
    scrollIntoView: () => {
      scrollIntoViewCalled++;
      outerInspector.scrollTop = 999;
    },
  };

  // 折叠态：不滚动容器、不触碰外层 scrollTop、不自动打开
  const collapsed = scrollSourceContainerToHighlight(container, hiElement, { open: false, reduceMotion: true });
  assert.equal(collapsed, false);
  assert.equal(container.scrollTop, 20);
  assert.equal(outerInspector.scrollTop, 420);
  assert.equal(scrollIntoViewCalled, 0);

  // 展开态：只滚内部源码容器，外层 scrollTop 保持不变
  const expanded = scrollSourceContainerToHighlight(container, hiElement, { open: true, reduceMotion: true });
  assert.equal(expanded, true);
  assert.equal(scrollIntoViewCalled, 0);
  assert.equal(outerInspector.scrollTop, 420);
  assert.deepEqual(scrollToArgs, { top: 94, behavior: 'auto' });
  assert.equal(container.scrollTop, 94);
});

test('FrameworkInspector 不再直接调用 .hi.scrollIntoView 且传递 open 状态给 Source', () => {
  const src = fs.readFileSync(path.join(import.meta.dirname, 'FrameworkInspector.tsx'), 'utf8');
  assert.equal(src.includes('.scrollIntoView('), false, '不应再调用 scrollIntoView 避免上滚外层检查器');
  assert.match(src, /<Source\b[^>]*open=\{sourceOpen\}/);
});
