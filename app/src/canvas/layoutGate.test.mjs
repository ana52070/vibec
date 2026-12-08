import test from 'node:test';
import assert from 'node:assert/strict';
import { createLayoutGate } from './layoutGate.ts';

test('拖动中收到的布局在松手时应用，期间保持现有节点位置',()=>{
 const gate=createLayoutGate(),events=[];gate.freeze();gate.receive(()=>events.push('新布局'));
 assert.deepEqual(events,[]);gate.release();assert.deepEqual(events,['新布局']);
});
test('冻结期间只执行最新布局请求，旧回包不覆盖新布局',()=>{
 const gate=createLayoutGate(),events=[];gate.freeze();gate.run(()=>events.push('旧请求'));gate.run(()=>events.push('新请求'));gate.receive(()=>events.push('旧回包'));
 assert.deepEqual(events,[]);gate.release();assert.deepEqual(events,['新请求']);
 gate.receive(()=>events.push('新回包'));assert.deepEqual(events,['新请求','新回包']);
});
