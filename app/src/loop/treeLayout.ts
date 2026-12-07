import type { GraphCommit, LoopState } from '../api';

export type TreeSelection = { kind: 'issue' | 'final'; issueId: number } | { kind: 'pr'; prId: string };
export interface TreeNode { id: string; x: number; y: number; kind: 'commit' | 'pr' | 'final'; sha: string; subject: string; time: number; issueId?: number; prId?: string; alert?: boolean; uat?: boolean }
export interface TreeBranch { issueId: number; lane: number; y: number; startX: number; endX: number; path: string; closed: boolean; cancelled: boolean; label: { x: number; y: number; text: string } }
export interface TreeLayout { width: number; height: number; mainY: number; mainPath: string; nodes: TreeNode[]; branches: TreeBranch[]; pending: { prId: string; issueId: number; path: string }[] }

/** 父提交先于子提交；不依赖时钟，兼容时间戳倒退和删除后的分支。 */
export function layoutTree(state: LoopState): TreeLayout {
  const bySha = new Map(state.graph.commits.map(c => [c.sha, c]));
  const ordered: GraphCommit[] = [], seen = new Set<string>();
  const visit = (sha: string) => { if (seen.has(sha)) return; seen.add(sha); const c = bySha.get(sha); if (!c) return; c.parents.forEach(visit); ordered.push(c); };
  [...state.graph.commits].reverse().forEach(c => visit(c.sha));
  const xs = new Map<string, number>();
  let nextX = 64;
  for (const c of ordered) {
    const forks = state.issues.filter(i => i.mergedSha === c.sha);
    const x = Math.max(nextX, ...forks.map(i => (xs.get(i.forkCommit) ?? 64) + 128));
    xs.set(c.sha, x); nextX = x + 64;
  }
  const main = new Set<string>(); let cursor = state.mainHead ?? state.graph.branches.find(b => b.kind === 'main')?.head;
  while (cursor && !main.has(cursor)) { main.add(cursor); cursor = bySha.get(cursor)?.parents[0]; }
  const LANE = 44, mainY = 112, nodes: TreeNode[] = [], branches: TreeBranch[] = [], pending: TreeLayout['pending'] = [];
  const node = (sha: string, x: number, y: number, kind: TreeNode['kind'], extra: Partial<TreeNode> = {}) => {
    const c = bySha.get(sha); nodes.push({ id: `${kind}:${extra.prId ?? `${extra.issueId ?? 'main'}:${sha}`}`, x, y, kind, sha, subject: c?.subject ?? '', time: c?.time ?? 0, ...extra });
  };
  ordered.filter(c => main.has(c.sha)).forEach(c => node(c.sha, xs.get(c.sha)!, mainY, 'commit'));
  const ends: number[] = [];
  const issues = [...state.issues].sort((a, b) => (xs.get(a.forkCommit) ?? 64) - (xs.get(b.forkCommit) ?? 64) || a.created - b.created || a.id - b.id);
  for (const issue of issues) {
    const prs = state.prs.filter(p => p.issueId === issue.id);
    const startX = xs.get(issue.forkCommit) ?? 64;
    const closed = !!issue.mergedSha;
    const branchHead = issue.featHead ?? state.graph.branches.find(b => b.issueId === issue.id && b.kind === 'feat')?.head;
    const endX = closed ? Math.max(startX + 128, xs.get(issue.mergedSha!) ?? startX + 192) : Math.max(startX + 224, xs.get(branchHead ?? '') ?? 0, ...prs.map(p => xs.get(p.mergedSha ?? '') ?? 0)) + prs.filter(p => p.status !== 'merged').length * 36;
    let lane = ends.findIndex(end => end + 24 < startX); if (lane < 0) lane = ends.length;
    ends[lane] = closed || issue.status === 'cancelled' ? endX : Infinity;
    const y = mainY + (lane + 1) * LANE, bend = Math.min(48, (endX - startX) / 3);
    const path = `M ${startX} ${mainY} C ${startX + bend} ${mainY} ${startX} ${y} ${startX + bend} ${y} L ${endX - (closed ? bend : 0)} ${y}` + (closed ? ` C ${endX} ${y} ${endX - bend} ${mainY} ${endX} ${mainY}` : '');
    branches.push({ issueId: issue.id, lane, y, startX, endX, path, closed, cancelled: issue.status === 'cancelled', label: { x: startX + bend + 8, y: y - 9, text: `#${issue.id} ${issue.title}` } });
    const owned = new Set<string>();
    const walk = (sha: string) => { if (owned.has(sha) || main.has(sha) || sha === issue.forkCommit) return; owned.add(sha); bySha.get(sha)?.parents.forEach(walk); };
    if (branchHead) walk(branchHead);
    if (issue.mergedSha) { const c = bySha.get(issue.mergedSha); c?.parents.slice(1).forEach(walk); }
    const merged = new Set(prs.map(p => p.mergedSha).filter(Boolean));
    owned.forEach(sha => { if (!merged.has(sha) && xs.has(sha)) node(sha, xs.get(sha)!, y, 'commit', { issueId: issue.id }); });
    let pendingIndex = 0;
    prs.forEach(pr => {
      const alert = pr.status === 'changes_requested' || pr.comments.some(c => !c.resolved);
      if (pr.status === 'merged') node(pr.mergedSha ?? '', xs.get(pr.mergedSha ?? '') ?? startX + 64, y, 'pr', { issueId: issue.id, prId: pr.id, alert });
      else {
        const x = endX - pendingIndex++ * 36, py = y + 20;
        pending.push({ prId: pr.id, issueId: issue.id, path: `M ${x - 28} ${y} C ${x - 10} ${y} ${x - 18} ${py} ${x} ${py}` });
        node(pr.head ?? '', x, py, 'pr', { issueId: issue.id, prId: pr.id, alert });
      }
    });
    if (closed) node(issue.mergedSha!, endX, mainY, 'final', { issueId: issue.id, uat: state.uats.some(u => u.issueId === issue.id && u.valid && u.report?.verdict === 'pass') });
  }
  const width = Math.max(480, ...nodes.map(n => n.x + 64), ...branches.map(b => b.endX + 80));
  return { width, height: Math.max(280, mainY + (ends.length + 2) * LANE), mainY, mainPath: `M 32 ${mainY} H ${width - 32}`, nodes, branches, pending };
}
