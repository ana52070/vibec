// 竖向 Git 树的数据模型：车道布局 + 提交归属（main / 某个 issue）+ 每行的状态胶囊。
// 纯函数，不依赖 React，便于测试。
import type { GraphCommit, LoopState } from '../api';

export type TreeSelection = { kind: 'issue' | 'final'; issueId: number } | { kind: 'pr'; prId: string };
export type Owner = { kind: 'main' } | { kind: 'issue'; issueId: number } | { kind: 'other' };
export type PillTone = 'main' | 'active' | 'good' | 'bad' | 'muted' | 'purple';
export interface RowPill { text: string; tone: PillTone; select?: TreeSelection; title?: string }
export interface TreeSegment { issueId?: number; from: number; to: number; half: 'top' | 'bottom'; tone: PillTone }
export interface TreeRow {
  commit: GraphCommit;
  lane: number;
  segments: TreeSegment[];
  owner: Owner;
  /** 节点颜色（按提交归属） */
  tone: PillTone;
  /** 节点形状：普通提交 / 小 PR / 最终合并 */
  node: 'commit' | 'pr' | 'final';
  pills: RowPill[];
  /** 点击整行时选中什么 */
  select: TreeSelection | null;
  alert: boolean;
  uat: boolean;
}
export interface TreeModel { rows: TreeRow[]; width: number }

export const GRAPH_PAD = 14;
export const GRAPH_LANE = 20;
export const GRAPH_MIN_WIDTH = 52;
export const graphWidth = (lanes: number): number =>
  Math.max(GRAPH_MIN_WIDTH, GRAPH_PAD * 2 + Math.max(0, lanes - 1) * GRAPH_LANE);

export function buildTree(state: LoopState): TreeModel {
  const commits = state.graph.commits; // git log --topo-order：新 → 旧
  const bySha = new Map(commits.map(c => [c.sha, c]));

  // main：从主干 HEAD 沿第一父提交走到底
  const main = new Set<string>();
  let cursor = state.mainHead ?? state.graph.branches.find(b => b.kind === 'main')?.head ?? null;
  while (cursor && !main.has(cursor)) { main.add(cursor); cursor = bySha.get(cursor)?.parents[0] ?? null; }

  // issue：从 feat 头、名下 PR 头、最终合并的非第一父提交出发，回溯到 main 为止
  const ownerOf = new Map<string, number>();
  const claim = (sha: string | null | undefined, issueId: number) => {
    const stack = sha ? [sha] : [];
    while (stack.length) {
      const s = stack.pop()!;
      if (main.has(s) || ownerOf.has(s) || !bySha.has(s)) continue;
      ownerOf.set(s, issueId);
      stack.push(...bySha.get(s)!.parents);
    }
  };
  for (const issue of state.issues) {
    claim(issue.featHead, issue.id);
    for (const pr of state.prs.filter(p => p.issueId === issue.id)) claim(pr.head, issue.id);
    if (issue.mergedSha) bySha.get(issue.mergedSha)?.parents.slice(1).forEach(p => claim(p, issue.id));
  }
  const owner = (sha: string): Owner => main.has(sha) ? { kind: 'main' } : ownerOf.has(sha) ? { kind: 'issue', issueId: ownerOf.get(sha)! } : { kind: 'other' };

  const issueTone = (id: number): PillTone => {
    const i = state.issues.find(x => x.id === id);
    if (!i || i.status === 'cancelled') return 'muted';
    if (i.status === 'closed') return 'purple';
    return state.prs.some(p => p.issueId === id && (p.status === 'changes_requested' || p.blocked)) ? 'bad' : 'active';
  };
  const toneOf = (o: Owner): PillTone => o.kind === 'main' ? 'main' : o.kind === 'issue' ? issueTone(o.issueId) : 'muted';
  // 边的颜色：合并进来的边（非第一父）用被合并分支的颜色；第一父边用子提交的颜色
  const edgeTone = (child: string, parent: string, index: number): PillTone => toneOf(owner(index > 0 ? parent : child));

  // ---- 车道布局：空列复用，活跃列不平移；每条活跃车道记住“等待的父提交”和自己的颜色 ----
  const active: ({ sha: string; tone: PillTone; issueId?: number } | null)[] = [];
  const vacant = () => { const i = active.indexOf(null); return i < 0 ? active.length : i; };
  let width = 1;
  const layout = commits.map(commit => {
    let lane = active.findIndex(l => l?.sha === commit.sha);
    const incoming = lane >= 0;
    if (!incoming) { lane = vacant(); active[lane] = { sha: commit.sha, tone: toneOf(owner(commit.sha)), issueId: ownerOf.get(commit.sha) }; }
    const segments: TreeSegment[] = [];
    // 等着同一个父提交的其他车道（多个子提交指向它）在这里汇入
    active.forEach((l, i) => {
      if (!l) return;
      if (l.sha === commit.sha && i !== lane) { segments.push({ from: i, to: lane, half: 'top', tone: l.tone, issueId:l.issueId }); active[i] = null; return; }
      if (i !== lane || incoming) segments.push({ from: i, to: i, half: 'top', tone: l.tone, issueId:l.issueId });
      if (i !== lane) segments.push({ from: i, to: i, half: 'bottom', tone: l.tone, issueId:l.issueId });
    });
    active[lane] = null;
    const parents = [...new Set(commit.parents)].filter(p => bySha.has(p));
    parents.forEach((sha, i) => {
      const tone = edgeTone(commit.sha, sha, i);
      let target = active.findIndex(l => l?.sha === sha);
      if (target < 0) {
        target = i === 0 && active[lane] === null ? lane : vacant();
        active[target] = { sha, tone, issueId:ownerOf.get(i > 0 ? sha : commit.sha) };
      }
      segments.push({ from: lane, to: target, half: 'bottom', tone, issueId:ownerOf.get(i > 0 ? sha : commit.sha) });
    });
    width = Math.max(width, lane + 1, active.length);
    while (active.length && active[active.length - 1] === null) active.pop();
    return { lane, segments };
  });

  const prText = (status: string, blocked: boolean) => status === 'changes_requested' ? '已打回' : blocked ? '被阻塞' : status === 'merged' ? '已合并' : '待审';
  const rows: TreeRow[] = commits.map((commit, i) => {
    const pills: RowPill[] = [];
    let node: TreeRow['node'] = 'commit';
    let select: TreeSelection | null = null;
    let alert = false, uat = false;
    const own = owner(commit.sha);

    if (commit.sha === state.mainHead) pills.push({ text: state.graph.branches.find(b => b.kind === 'main')?.name ?? 'main', tone: 'main' });
    for (const issue of state.issues) {
      if (issue.mergedSha === commit.sha) {
        node = 'final';
        uat = state.uats.some(u => u.issueId === issue.id && u.valid && u.report?.verdict === 'pass');
        select = { kind: 'final', issueId: issue.id };
        pills.push({ text: `#${issue.id} 合并到主干${uat ? ' · UAT ✓' : ''}`, tone: 'purple', select, title: issue.title });
      }
      if (issue.featHead === commit.sha && issue.status !== 'closed' && issue.status !== 'cancelled') {
        const pending = state.prs.filter(p => p.issueId === issue.id && p.status !== 'merged').length;
        const merged = state.prs.filter(p => p.issueId === issue.id && p.status === 'merged').length;
        const word = issue.status === 'awaiting_uat' ? '待验收' : issue.status === 'awaiting_sync' ? '待同步主干' : pending ? `待审 ${pending}` : merged ? '进行中' : '等 AI 交活';
        const sel: TreeSelection = { kind: 'issue', issueId: issue.id };
        select ??= sel;
        pills.push({ text: `#${issue.id} ${issue.title} · ${word}`, tone: issueTone(issue.id), select: sel, title: issue.branch });
      }
    }
    for (const pr of state.prs) {
      const hit = pr.head === commit.sha || (pr.status === 'merged' && pr.mergedSha === commit.sha);
      if (!hit) continue;
      if (node === 'commit') node = 'pr';
      const open = pr.comments.filter(c => !c.resolved).length;
      if (pr.status === 'changes_requested' || open) alert = true;
      const sel: TreeSelection = { kind: 'pr', prId: pr.id };
      if (!select || select.kind === 'issue') select = sel;
      const tone: PillTone = pr.status === 'merged' ? 'good' : pr.status === 'changes_requested' || pr.blocked ? 'bad' : 'active';
      pills.push({ text: `PR ${pr.id} · ${prText(pr.status, pr.blocked)}${open ? ` · ${open} 条评论` : ''}`, tone, select: sel, title: pr.title });
    }
    if (!select && own.kind === 'issue') select = { kind: 'issue', issueId: own.issueId };
    return { commit, lane: layout[i].lane, segments: layout[i].segments, owner: own, tone: toneOf(own), node, pills, select, alert, uat };
  });

  return { rows, width };
}
