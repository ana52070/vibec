import { test } from 'node:test';
import assert from 'node:assert/strict';
import { issueBadge, prBadge } from './status.ts';
import { promptOptions, addContextItem } from '../composer/model.ts';

test('状态语义区分主干、feat、待验收与等待 AI', () => {
  assert.equal(issueBadge({id: 1, status: 'closed'}).tone, 'purple');
  assert.equal(issueBadge({id: 1, status: 'open'}).tone, 'muted');
  assert.equal(issueBadge({id: 1, status: 'awaiting_uat'}).tone, 'amber');
  assert.equal(issueBadge({id: 1, status: 'cancelled'}).cancelled, true);
  assert.equal(prBadge({status: 'merged'}).tone, 'green');
  assert.equal(prBadge({status: 'open'}).tone, 'accent');
  assert.equal(prBadge({status: 'changes_requested'}).tone, 'red');
});
test('打回与有效验收失败优先，失效的验收报告不再判为失败', () => {
  const issue = {id: 1, status: 'awaiting_uat', needsSync: true};
  assert.equal(issueBadge(issue, {prs: [{issueId: 1, status: 'changes_requested'}]}).tone, 'red');
  assert.equal(issueBadge({...issue, needsSync: false}, {uats: [{issueId: 1, valid: true, report: {verdict: 'fail'}}]}).tone, 'red');
  assert.equal(issueBadge(issue, {uats: [{issueId: 1, valid: false, report: {verdict: 'fail'}}]}).tone, 'amber');
});
test('托盘去重保留不同种类的同名 ID，重新加入更新内容', () => {
  const a = {kind: 'issue', id: 1, label: '旧', payload: {}};
  const b = {...a, label: '新'};
  assert.deepEqual(addContextItem([a], b), [b]);
  assert.equal(addContextItem([a], {...a, kind: 'snippet'}).length, 2);
});
test('提示词按服务端契约分流，并安全包围含反引号的代码', () => {
  const result = promptOptions([
    {kind: 'issue', id: 2, label: '#2', payload: {}},
    {kind: 'comment', id: 'c1', label: '评论', payload: {prId: '2-1'}},
    {kind: 'comment', id: 'c2', label: '评论', payload: {prId: '2-1'}},
    {kind: 'snippet', id: 's', label: '代码', payload: {file: 'a.ts', line: 8, endLine: 10, name: 'run', code: '```hello'}},
  ], '本轮要求', '全局要求');
  assert.deepEqual(result.issues, [2]);
  assert.deepEqual(result.comments, ['2-1']);
  assert.match(result.extra, /a.ts:8-10/);
  assert.match(result.extra, /````\n```hello\n````/);
  assert.match(result.extra, /全局要求[\s\S]*本轮要求/);
});

test('补写说明范围按 annot 任务传给后端，合并选择并保留缺失和过期条件',()=>{
 const items=[{kind:'annot',id:'a',label:'补写 f',payload:{fnIds:['f']}},{kind:'annot',id:'b',label:'补写缺失',payload:{allMissing:true}},{kind:'annot',id:'c',label:'过期',payload:{stale:true,fnIds:['f','g']}}];
 assert.deepEqual(promptOptions(items,'','').annotate,{fnIds:['f','g'],allMissing:true,stale:true});
});
