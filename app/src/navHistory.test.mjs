import { test } from 'node:test';
import assert from 'node:assert/strict';
import { NavHistory } from './navHistory.ts';
const canvas = selected => ({ kind: 'canvas', selected });
const editor = line => ({ kind: 'editor', rel: 'main.c', line });
test('侧栏循环与画布、文件之间可以往返，重复循环不新增历史', () => {
  const h = new NavHistory({kind: 'loop'});
  h.push({kind: 'loop'}); assert.equal(h.canBack, false);
  h.push(canvas(null)); h.push(editor(12));
  assert.deepEqual(h.back(), canvas(null));
  assert.deepEqual(h.back(), {kind: 'loop'});
  assert.deepEqual(h.forward(), canvas(null));
});
test('跨视图后退前进，新跳转清空前进，重复位置不压栈', () => {
  const h = new NavHistory(canvas(null));
  h.push(canvas('a')); h.push({ kind: 'blocks', id: 'a' }); h.push(editor(20));
  assert.deepEqual(h.back(), { kind: 'blocks', id: 'a' });
  assert.deepEqual(h.back(), canvas('a'));
  assert.deepEqual(h.forward(), { kind: 'blocks', id: 'a' });
  h.push(canvas('b')); h.push(canvas('b'));
  assert.equal(h.canForward, false);
  assert.deepEqual(h.back(), { kind: 'blocks', id: 'a' });
});
test('同文件小于十行合并，十行跳转保留，返回跳转前最新行', () => {
  const h = new NavHistory(canvas(null));
  h.push(editor(20)); h.push(editor(25)); h.push(editor(35));
  assert.deepEqual(h.back(), editor(25));
  assert.deepEqual(h.back(), canvas(null));
  assert.deepEqual(h.forward(), editor(25));
});
test('后退后的原地选择保留前进，小幅移动作为新位置清空前进', () => {
  const h = new NavHistory(editor(1)); h.push(editor(20)); h.back();
  h.push(editor(1)); assert.equal(h.canForward, true);
  h.push(editor(2)); assert.equal(h.canForward, false);
});
test('最多保留一百个位置，空栈不改变当前位置', () => {
  const h = new NavHistory(canvas(null));
  for (let i = 0; i < 150; i++) h.push(canvas(String(i)));
  let count = 0; while(h.back()) count++;
  assert.equal(count, 99); assert.deepEqual(h.current, canvas('50'));
  assert.equal(h.back(), null);
});
test('跳过失效文件和函数，双向恢复不新增位置', () => {
  const h = new NavHistory(canvas(null)); h.push(editor(10)); h.push({ kind: 'blocks', id: 'gone' }); h.push(canvas('a'));
  const valid = loc => loc.kind === 'canvas';
  assert.deepEqual(h.back(valid), canvas(null)); assert.equal(h.canBack, false);
  assert.deepEqual(h.forward(valid), canvas('a')); assert.equal(h.canForward, false);
});

test('任务详情之间保留 issue 与 PR 路由历史', () => {
 const h=new NavHistory({kind:'loop',route:{page:'home'}});
 h.push({kind:'loop',route:{page:'issue',issueId:3}});
 h.push({kind:'loop',route:{page:'pr',prId:'3-1'}});
 assert.deepEqual(h.back(),{kind:'loop',route:{page:'issue',issueId:3}});
 assert.deepEqual(h.forward(),{kind:'loop',route:{page:'pr',prId:'3-1'}});
});
