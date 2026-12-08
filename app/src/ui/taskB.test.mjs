import test from 'node:test';
import assert from 'node:assert/strict';
import {mergeSettings, DEFAULTS} from '../settingsModel.ts';
import {initialGroups, reduceGroups} from '../editorGroups.ts';
test('画布颜色兼容旧设置并规范化合法色值',()=>{
  assert.equal(DEFAULTS['canvas.background'],'#FFFFFF');
  assert.equal(mergeSettings({'canvas.background':'#abc'})['canvas.background'],'#AABBCC');
  assert.equal(mergeSettings({'canvas.background':'url(x)'})['canvas.background'],'#FFFFFF');
  assert.equal(mergeSettings({})['canvas.background'],'#FFFFFF');
});
test('AI 页面在编辑组状态变更后保持激活',()=>{
  const s=reduceGroups(initialGroups(),{type:'activate',group:0,id:'ai'});
  assert.equal(s.active[0],'ai');
  assert.equal(reduceGroups(s,{type:'close',ids:[]}).active[0],'ai');
});
