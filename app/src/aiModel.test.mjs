import test from 'node:test';
import assert from 'node:assert/strict';
import { autoSlug, localSlugCandidates, suggestBranchSlugs } from './aiModel.ts';

test('中文标题保留空短述，英文数字生成合法默认值，截断不留下尾连字符', () => {
  assert.equal(autoSlug('报警回差改为五度'), '');
  assert.equal(autoSlug('Fix Sensor 5'), 'fix-sensor-5');
  assert.equal(autoSlug('a'.repeat(47) + ' b'), 'a'.repeat(47));
  assert.equal(autoSlug(' --Alarm__limit-- '), 'alarm-limit');
});

test('本地起名候选在纯中文时返回合法 fallback，在英文标题时生成合理短述', () => {
  assert.deepEqual(localSlugCandidates('报警回差改为五度'), ['feature']);
  const en = localSlugCandidates('Fix Sensor Calibration Drift', 'update threshold');
  assert.ok(en.includes('fix-sensor-calibration-drift'));
  assert.ok(en.every(s => /^[a-z0-9]+(-[a-z0-9]+)*$/.test(s)));
});

test('AI 起名正常返回标为 AI 建议，失败/超时/未配置回退本地建议且不挂死', async () => {
  const ok = await suggestBranchSlugs({
    title: '报警回差调整',
    body: '说明',
    configured: true,
    requestSlugs: async () => ['alarm-hysteresis', 'sensor_limit'],
  });
  assert.equal(ok.source, 'ai');
  assert.deepEqual(ok.candidates, ['alarm-hysteresis', 'sensor-limit']);

  const fail = await suggestBranchSlugs({
    title: '报警回差调整',
    body: '说明',
    configured: true,
    requestSlugs: async () => {
      throw new Error('500 sk-secret-123');
    },
  });
  assert.equal(fail.source, 'local');
  assert.deepEqual(fail.candidates, ['feature']);
  assert.ok(!fail.notice.includes('sk-secret-123'));

  const started = Date.now();
  const slow = await suggestBranchSlugs({
    title: 'Fix Temp',
    body: '',
    configured: true,
    timeoutMs: 60,
    requestSlugs: () => new Promise(() => {}),
  });
  assert.ok(Date.now() - started < 500);
  assert.equal(slow.source, 'local');
  assert.deepEqual(slow.candidates, ['fix-temp']);

  let called = false;
  const unconfigured = await suggestBranchSlugs({
    title: '报警',
    body: '',
    configured: false,
    requestSlugs: async () => {
      called = true;
      return ['should-not-run'];
    },
  });
  assert.equal(called, false);
  assert.equal(unconfigured.source, 'local');
  assert.deepEqual(unconfigured.candidates, ['feature']);
});
