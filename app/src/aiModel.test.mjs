import test from 'node:test';
import assert from 'node:assert/strict';
import { autoSlug } from './aiModel.ts';

test('中文标题保留空短述，英文数字生成合法默认值，截断不留下尾连字符', () => {
  assert.equal(autoSlug('报警回差改为五度'), '');
  assert.equal(autoSlug('Fix Sensor 5'), 'fix-sensor-5');
  assert.equal(autoSlug('a'.repeat(47) + ' b'), 'a'.repeat(47));
  assert.equal(autoSlug(' --Alarm__limit-- '), 'alarm-limit');
});
