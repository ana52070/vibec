import test from 'node:test';
import assert from 'node:assert/strict';
import { diffLines, stackFor, finalMergeReason, defaultPromptIssues, otherHunks, sortIssuesLatestFirst } from './loop/pageModel.ts';

test('差异保留旧新绝对行号，删除行不冒充新行', () => {
  assert.deepEqual(diffLines('a\nb', 'a\nc', 10, 20), [
    { type: ' ', text: 'a', oldLine: 10, line: 20 },
    { type: '-', text: 'b', oldLine: 11 },
    { type: '+', text: 'c', line: 21 },
  ]);
});
test('叠栈包含选中 PR 的祖先和后代，不吞并旁支', () => {
  const prs = [{id:'a',stackOn:null,status:'open'}, {id:'b',stackOn:'a',status:'open'}, {id:'c',stackOn:'b',status:'open'}, {id:'d',stackOn:'a',status:'open'}];
  assert.deepEqual(stackFor(prs, 'b').map(p => p.id), ['a','b','c']);
});
test('有效 pass 才放行，主干同步和未合小 PR 优先阻止合并', () => {
  const issue = {status:'awaiting_uat',needsSync:false,featHead:'new'};
  const uat = {valid:true,report:{verdict:'pass',commit:'new'}};
  assert.equal(finalMergeReason(issue, [{status:'merged'}], uat), '');
  assert.match(finalMergeReason(issue, [{status:'open'}], uat), /小 PR/);
  assert.match(finalMergeReason(issue, [{status:'merged'}], {...uat,valid:false}), /失效/);
  assert.match(finalMergeReason({...issue,needsSync:true}, [{status:'merged'}], uat), /同步/);
});
test('提示词默认包含失败报告、待同步、待教程和进行中的 issue', () => {
  const issues = [{id:1,status:'in_progress'}, {id:2,status:'awaiting_uat'}, {id:3,status:'closed',needsTutorial:true}, {id:4,status:'awaiting_sync'}, {id:5,status:'awaiting_uat',needsTutorial:true}];
  assert.deepEqual(defaultPromptIssues(issues,[{issueId:2,report:{verdict:'fail'}}]), [1,2,4,5]);
});
test('函数外改动按行过滤，同一文件的宏仍出现在其他改动', () => {
  const hunks = [{header:'@@ -1,2 +1,2 @@',lines:['-#define X 1','+#define X 2',' void f() {}']}, {header:'@@ -10 +10 @@',lines:['-old','+new']}];
  const out = otherHunks(hunks, [{oldLine:10,line:10,old:'old',new:'new'}]);
  assert.equal(out.length,1); assert.equal(out[0].lines[0], '-#define X 1');
});
test('全部 issue 按最新编号降序排列且不原地修改共享数组', () => {
  const issues = [{id:1,title:'a'},{id:3,title:'c'},{id:2,title:'b'}];
  const snapshot = structuredClone(issues);
  const sorted = sortIssuesLatestFirst(issues);
  assert.deepEqual(sorted.map(i => i.id), [3, 2, 1]);
  assert.deepEqual(issues, snapshot);
});
