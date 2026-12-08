import test from 'node:test';
import assert from 'node:assert/strict';
import {createBlockLoader} from './blockLoader.ts';
test('逻辑块加载合并同版本请求并限制实际并发，失败后可以重试',async()=>{
 let running=0,max=0,attempts=0;const releases=[];
 const loader=createBlockLoader(async id=>{attempts++;running++;max=Math.max(max,running);await new Promise(resolve=>releases.push(resolve));running--;if(id==='bad')throw new Error('读取失败');return [{kind:'stmt',line:1,endLine:1,code:id}];},2);
 const a=loader('a1','a'),duplicate=loader('a1','a'),b=loader('b1','b'),c=loader('c1','c');
 assert.equal(a,duplicate);assert.equal(attempts,2);
 releases.shift()();await a;await new Promise(resolve=>setImmediate(resolve));assert.equal(attempts,3);
 releases.shift()();releases.shift()();await Promise.all([b,c]);assert.equal(max,2);
 const bad=loader('bad1','bad');releases.shift()();await assert.rejects(bad,/读取失败/);
 const retry=loader('bad1','ok');releases.shift()();assert.equal((await retry)[0].code,'ok');
});
