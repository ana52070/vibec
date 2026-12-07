import test from 'node:test';
import assert from 'node:assert/strict';
import { initialGroups, reduceGroups } from './editorGroups.ts';
test('默认循环固定标签，关闭所有文件回到循环，画布仍可激活',()=>{
 const s=initialGroups();assert.equal(s.active[0],'loop');
 const file=reduceGroups(s,{type:'open',rel:'a.c',id:'a'});
 assert.equal(reduceGroups(file,{type:'close',ids:['a','loop']}).active[0],'loop');
 assert.equal(reduceGroups(s,{type:'activate',group:0,id:'canvas'}).active[0],'canvas');
 assert.equal(reduceGroups(s,{type:'activate',group:0,id:'loop'}).active[0],'loop');
});
