import test from 'node:test';
import assert from 'node:assert/strict';
import { issueEvents, reviewReady, issueColor, prCommitCount } from './loop/taskModel.ts';
test('审阅放行必须检查通过且没有未处理评论', () => {
 const p = {status:'open', blocked:false, checkFindings:0, comments:[]};
 assert.equal(reviewReady(p), true);
 for (const patch of [{checkFindings:null},{checkFindings:2},{comments:[{resolved:false}]},{blocked:true},{status:'changes_requested'}]) assert.equal(reviewReady({...p,...patch}), false);
});
test('时间线保留提交、打回、合并及报告真实时间并排序', () => {
 const issue = {id:1, created:10, mergedSha:'final'};
 const state = {prs:[{id:'1-1',issueId:1,created:20,title:'修改',status:'changes_requested',mergedSha:'merge',comments:[{at:25,text:'改一下',resolved:false}]}],graph:{commits:[{sha:'merge',time:30,subject:'merge'},{sha:'final',time:50,subject:'final'}]},uats:[{issueId:1,report:{submittedAt:40,verdict:'pass'}}]};
 assert.deepEqual(issueEvents(issue,state).map(x=>x.at),[10,20,25,30,40,50]);
});
test('issue 颜色稳定且相邻 issue 不同色',()=> {assert.equal(issueColor(8),issueColor(8));assert.notEqual(issueColor(1),issueColor(2));});
test('PR 提交数量回溯到基线，截断图返回未知',()=> {
 const state={graph:{commits:[{sha:'a',parents:['b']},{sha:'b',parents:['base']},{sha:'base',parents:[]}]}};
 assert.equal(prCommitCount(state,{head:'a',baseCommit:'base'}),2);
 assert.equal(prCommitCount(state,{head:'missing',baseCommit:'base'}),null);
});

test('系统检查、自动同步与报告失效使用 vibec，确认合并使用用户身份',()=>{
 const issue={id:1,created:1,branch:'feat/1-test',featHead:'sync',mergedSha:null};
 const state={issues:[issue],prs:[{id:'1-1',issueId:1,created:2,title:'修改',comments:[],checkFindings:0,mergedSha:'merge'}],graph:{commits:[{sha:'merge',time:3,subject:'合并 PR',parents:[],actor:'vibec'},{sha:'sync',time:5,subject:'同步主干最新提交进 feat/1-test',parents:['merge'],actor:'vibec'}]},uats:[{issueId:1,valid:false,report:{submittedAt:4,verdict:'pass'}}]};
 const events=issueEvents(issue,state);
 assert.equal(events.find(e=>e.text.includes('自动检查')).agent,'vibec');
 assert.equal(events.find(e=>e.text.includes('同步主干')).actor,'vibec');
 assert.equal(events.find(e=>e.text.includes('报告失效')).actor,'vibec');
 assert.equal(events.find(e=>e.text.includes('你 合并')).actor,'user');
});
