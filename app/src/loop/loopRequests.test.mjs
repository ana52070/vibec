import test from 'node:test';
import assert from 'node:assert/strict';
import {createLoopRequests} from './loopRequests.ts';
test('多个视图共用在途状态读取，动作等待读取结束并让后续读取看到新状态',async()=>{
 const q=createLoopRequests();let release;let count=0,value=0;const gate=new Promise(r=>release=r);
 const read=async()=>{count++;await gate;return value;};
 const a=q.read(read),b=q.read(read);assert.equal(a,b);
 const write=q.mutate(async()=>{value=1;return value;});const after=q.read(async()=>value);
 release();assert.deepEqual(await Promise.all([a,b,write,after]),[0,0,1,1]);assert.equal(count,1);
});
test('请求失败不会阻断后续协作动作',async()=>{
 const q=createLoopRequests();await assert.rejects(q.run(async()=>{throw Error('失败');}),/失败/);assert.equal(await q.run(async()=>42),42);
});
