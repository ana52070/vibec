import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mergeSettings, DEFAULTS } from './settingsModel.ts';
import { deriveAccent } from './themeModel.ts';
import { agentIdentity, userIdentity, validAvatar } from './ui/avatarModel.ts';

test('白灰默认与主题迁移、非法配置回退', () => {
  assert.equal(DEFAULTS['appearance.theme'], 'light');
  assert.equal(mergeSettings({'appearance.theme':'warm'})['appearance.theme'], 'warm');
  assert.equal(mergeSettings({'appearance.theme':'contrast'})['appearance.theme'], 'contrast');
  assert.equal(mergeSettings({'appearance.accent':'javascript:bad'})['appearance.accent'], '#4F46E5');
  assert.equal(mergeSettings({'appearance.avatar':'https://example.org/avatar'})['appearance.avatar'], '');
});
test('强调色规范化、亮暗前景和背景派生', () => {
  assert.equal(deriveAccent('#abc', 'light').accent, '#AABBCC');
  assert.equal(deriveAccent('#ffffff', 'light').onAccent, '#18181B');
  assert.equal(deriveAccent('#000000', 'dark').onAccent, '#FFFFFF');
  assert.notEqual(deriveAccent('#4f46e5', 'light').background, deriveAccent('#4f46e5', 'dark').background);
  assert.equal(deriveAccent('bad', 'light').accent, '#4F46E5');
});
test('代理短名、别名和未知身份', () => {
  for (const id of ['codex','claude-code','gemini-cli','opencode','cline','openclaw','qwen-code','cursor','antigravity']) {
    assert.equal(agentIdentity(id).id, id);
    assert.notEqual(agentIdentity(id).icon, 'generic');
  }
  assert.equal(agentIdentity('Claude Code').id, 'claude-code');
  assert.equal(agentIdentity('future-agent').label, 'future-agent');
  assert.equal(agentIdentity(undefined).label, 'AI');
  assert.equal(agentIdentity('future-agent').icon, 'generic');
});
test('用户名字首字、稳定哈希颜色和图片限制', () => {
  assert.equal(userIdentity(' 张三 ').initial, '张');
  assert.equal(userIdentity('alice').initial, 'A');
  assert.equal(userIdentity('').initial, '你');
  assert.deepEqual(userIdentity('张三'), userIdentity('张三'));
  assert.notEqual(userIdentity('张三').background, userIdentity('李四').background);
  assert.equal(validAvatar('data:image/svg+xml;base64,xxx'), false);
  assert.equal(validAvatar('data:image/png;base64,'+'A'.repeat(800000)), false);
  assert.equal(validAvatar('data:image/png;base64,aGVsbG8='), true);
});
