import test from 'node:test';
import assert from 'node:assert/strict';
import * as history from './canvasHistory.ts';
test('撤销重做覆盖组合操作，新编辑截断重做栈',()=>{
 const h=history.createCanvasHistory();let value=0;
 const change=n=>{const old=value;value=n;h.push({undo:()=>value=old,redo:()=>value=n});};
 change(1);h.begin();change(2);change(3);h.end();h.undo();assert.equal(value,1);h.redo();assert.equal(value,3);
 h.undo();change(4);assert.equal(h.canRedo(),false);h.undo();h.undo();assert.equal(value,0);h.redo();assert.equal(value,1);
});
