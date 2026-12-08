import {agentIdentity} from '../ui/avatarModel.ts';
import type { LoopIssue, LoopState, SmallPr } from '../api';
const colors = ['var(--purple)', 'var(--draft)', 'var(--accent)', 'var(--amber)', 'var(--green)', 'var(--ai)'];
export const issueColor = (id: number): string => colors[Math.abs(id - 1) % colors.length];
export const reviewReady = (p: Pick<SmallPr, 'status'|'blocked'|'checkFindings'|'comments'>): boolean => p.status === 'open' && !p.blocked && p.checkFindings === 0 && p.comments.every(c => c.resolved);
export interface IssueEvent {at:number; text:string; prId?:string;agent?:string|null;actor?:string}
export function prCommitCount(s: LoopState, p: Pick<SmallPr,'head'|'baseCommit'>): number | null {
 const commits=new Map(s.graph.commits.map(c=>[c.sha,c]));
 const excluded=new Set<string>(), bases=[p.baseCommit];
 while(bases.length){const sha=bases.pop()!;if(excluded.has(sha))continue;excluded.add(sha);bases.push(...(commits.get(sha)?.parents ?? []));}
 const seen=new Set<string>(), heads=[p.head];
 while(heads.length){const sha=heads.pop()!;if(excluded.has(sha)||seen.has(sha))continue;const c=commits.get(sha);if(!c)return null;seen.add(sha);heads.push(...c.parents);}
 return seen.size;
}
export function issueEvents(i: LoopIssue, s: LoopState): IssueEvent[] {
 const events: IssueEvent[] = [{at:i.created,text:'创建 issue'}];
 const commit = (sha:string|null) => s.graph.commits.find(c=>c.sha===sha);
 for(const p of s.prs.filter(p=>p.issueId===i.id)) {
  events.push({at:p.created,text:`${agentIdentity(p.agent).label} 提交 PR ${p.id} · ${p.title}`,prId:p.id,agent:p.agent ?? null});
  for(const c of p.comments) { events.push({at:c.at,text:`${p.status==='changes_requested' && !c.resolved?'打回':'评论'} PR ${p.id} · ${c.text}`,prId:p.id}); for(const r of c.replies ?? []) events.push({at:r.at,text:`${agentIdentity(r.agent).label} 回复 · ${r.text}`,prId:p.id,agent:r.agent ?? null}); }
  const merged=commit(p.mergedSha); if(merged) events.push({at:merged.time,text:`你 合并了 PR ${p.id} 进 feat`,actor:'user',prId:p.id});
 }
 const ancestry=new Set<string>(), pending=[i.featHead];
 while(pending.length){const sha=pending.pop();if(!sha || ancestry.has(sha))continue;ancestry.add(sha);pending.push(...(commit(sha)?.parents ?? []));}
 for(const c of s.graph.commits) if(c.actor==='vibec' && ancestry.has(c.sha) && c.subject===`同步主干最新提交进 ${i.branch}`) events.push({at:c.time,text:`vibec ${c.subject}`,actor:'vibec',agent:'vibec'});
 for(const p of s.prs.filter(p=>p.issueId===i.id && p.checkFindings!=null)) events.push({at:p.created,text:`vibec 自动检查 PR ${p.id} · ${p.checkFindings===0?'通过':`${p.checkFindings} 项待处理`}`,prId:p.id,actor:'vibec',agent:'vibec'});
 const uat=s.uats.find(u=>u.issueId===i.id), report=uat?.report;
 if(report) events.push({at:report.submittedAt,text:`提交验收报告 · ${report.verdict==='pass'?'通过':'不通过'}`});
 if(report && uat?.valid===false) events.push({at:Math.max(report.submittedAt,commit(i.featHead ?? null)?.time ?? report.submittedAt),text:'vibec 已使旧 UAT 报告失效 · 请按当前提交重新验收',actor:'vibec',agent:'vibec'});
 const final=commit(i.mergedSha); if(final) events.push({at:final.time,text:'你 验收完成，合入 main',actor:'user'});
 return events.sort((a,b)=>a.at-b.at);
}
