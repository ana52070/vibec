import test from 'node:test';
import assert from 'node:assert/strict';
import { layoutTree } from './treeLayout.ts';
const commit = (sha, parents = [], time = 0) => ({ sha, parents, time, short: sha, subject: sha, refs: [] });
const issue = (id, forkCommit, mergedSha = null) => ({ id, title: `功能 ${id}`, forkCommit, mergedSha, branch: `feat/${id}-work`, status: mergedSha ? 'closed' : 'in_progress', created: id });
const state = (issues, commits, prs = []) => ({ mainHead: commits[0]?.sha, issues, prs, uats: [], graph: { commits, branches: [] } });
test('单个 feat 从主干分叉并合并形成闭环，时间从左到右', () => {
 const r = layoutTree(state([issue(1, 'a', 'm')], [commit('m', ['b','f']),commit('f',['a']),commit('b',['a']),commit('a')]));
 const p = r.branches[0]; assert.ok(p.closed); assert.ok(p.startX < p.endX); assert.ok(p.path.endsWith(`${p.endX} ${r.mainY}`));
 assert.equal(r.nodes.find(n => n.kind === 'final').sha, 'm');
 assert.ok(r.nodes.find(n => n.sha === 'a').x < r.nodes.find(n => n.sha === 'm').x);
});
test('两个并行 feat 独占车道，完成后的车道可复用', () => {
 const r = layoutTree(state([issue(1,'a','c'),issue(2,'b','e'),issue(3,'d')], [commit('e',['d']),commit('d',['c']),commit('c',['b']),commit('b',['a']),commit('a')]));
 assert.notEqual(r.branches[0].lane,r.branches[1].lane); assert.equal(r.branches[0].lane,r.branches[2].lane);
});
test('已删除分支的历史 issue 依靠合并记录保留环和 PR 节点、UAT 勾', () => {
 const s = state([issue(1,'a','m')],[commit('m',['a','f']),commit('f',['a']),commit('a')],[{id:'1-1',issueId:1,status:'merged',mergedSha:'f',comments:[]}]);
 s.uats=[{issueId:1,valid:true,report:{verdict:'pass'}}];const r=layoutTree(s);
 assert.equal(r.branches.length,1);assert.equal(r.nodes.find(n=>n.kind==='pr').sha,'f');assert.equal(r.nodes.find(n=>n.kind==='final').uat,true);
});
test('待审 PR 画成独立虚线短枝，打回或未处理评论标红点', () => {
 const r=layoutTree(state([issue(1,'a')],[commit('a')],[{id:'1-1',issueId:1,status:'changes_requested',head:'p',comments:[{resolved:false}]}]));
 assert.equal(r.pending.length,1);assert.ok(r.pending[0].path);assert.equal(r.nodes.find(n=>n.prId==='1-1').alert,true);
});
test('短历史合并点与同 SHA 的主干提交对齐，所有节点标识唯一', () => {
 const s=state([issue(1,'a','m')],[commit('m',['a','f']),commit('f',['g']),commit('g',['a']),commit('a')]);
 const r=layoutTree(s);assert.equal(new Set(r.nodes.map(n=>n.id)).size,r.nodes.length);
 const short=layoutTree(state([issue(1,'a','m')],[commit('m',['a']),commit('a')]));
 assert.equal(short.nodes.find(n=>n.kind==='final').x,short.nodes.find(n=>n.kind==='commit'&&n.sha==='m').x);
});
