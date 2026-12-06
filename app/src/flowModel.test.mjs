import { test } from 'node:test';
import assert from 'node:assert/strict';
import { issueProgress, issueStep, unresolvedCommentCount, awaitingUatCount, defaultPromptSelection, canMergeFinal, mergeFinalDisabledReason, treeBadgeForCommit } from './flow.ts';

const issue = (over={}) => ({ id:1, title:'t', body:'', status:'open', branch:'feat/1-x', base:'main', created:0, finalSummary:'', featHead:'abc1234', uat:null, ...over });
const pr = (over={}) => ({ id:'pr1', issueId:1, branch:'pr/1-a', title:'p', sections:{what:'',why:'',principle:'',impact:'',verify:''}, status:'open', stackOn:null, created:0, mergedSha:null, comments:[], diff:[], checkFindings:null, ...over });
const cmt = (over={}) => ({ id:'c1', author:'me', fnName:'', line:null, text:'x', at:0, resolved:false, ...over });

test('issueProgress counts', () => {
  const prs=[pr({status:'open'}), pr({id:'2',status:'merged'}), pr({id:'3',status:'changes_requested', comments:[cmt(),cmt({id:'c2',resolved:true})]})];
  const p=issueProgress(issue(), prs);
  assert.equal(p.open,1); assert.equal(p.merged,1); assert.equal(p.changes,1); assert.equal(p.unresolved,1);
});
test('issueStep transitions', () => {
  assert.equal(issueStep(issue(), []), '等 AI 交活');
  assert.equal(issueStep(issue(), [pr()]), '待审');
  assert.equal(issueStep(issue({status:'awaiting_uat'}), [pr({status:'merged'})]), '待 UAT');
  assert.equal(issueStep(issue({status:'closed'}), []), '已关闭');
});
test('counts and prompt defaults', () => {
  const state={ issues:[issue(), issue({id:2,status:'awaiting_uat'})], prs:[pr({comments:[cmt()]}), pr({id:'x',comments:[cmt({resolved:true})]})] };
  assert.equal(unresolvedCommentCount(state.prs),1);
  assert.equal(awaitingUatCount(state.issues),1);
  const d=defaultPromptSelection(state);
  assert.deepEqual(d.issueIds,[1]); assert.deepEqual(d.commentPrIds,['pr1']);
});
test('canMergeFinal gating', () => {
  assert.equal(canMergeFinal(issue()), false);
  assert.match(mergeFinalDisabledReason(issue()), /尚无/);
  const ok=issue({uat:{tutorial:[], report:{commit:'abc',verdict:'pass',submittedAt:0,steps:[]}, valid:true}});
  assert.equal(canMergeFinal(ok), true); assert.equal(mergeFinalDisabledReason(ok),'');
  const stale=issue({uat:{tutorial:[], report:{commit:'abc',verdict:'pass',submittedAt:0,steps:[]}, valid:false}});
  assert.equal(canMergeFinal(stale), false); assert.match(mergeFinalDisabledReason(stale), /失效/);
});
test('treeBadge', () => {
  const state={ isRepo:true, currentBranch:'main', mainHead:'', issues:[issue({status:'closed'})], prs:[], graph:{commits:[], branches:[{name:'feat/1-x', head:'abc1234ffff', kind:'feat', issueId:1, prId:null}]} };
  assert.equal(treeBadgeForCommit('abc1234ffff', state), 'uat-pass');
  assert.equal(treeBadgeForCommit('zzz', state), null);
});
