import type { ChangedFn, DiffHunk, LoopIssue, SmallPr, UatEntry } from '../api';

export type DiffLine = { type: ' ' | '+' | '-'; text: string; oldLine?: number; line?: number };
export function diffLines(old: string | null, next: string | null, oldStart = 1, start = 1): DiffLine[] {
  const a = old === null ? [] : old.split('\n'), b = next === null ? [] : next.split('\n');
  const out: DiffLine[] = [];
  let i = 0, j = 0;
  if (a.length * b.length > 4_000_000) {
    return [...a.map((text, k) => ({ type: '-' as const, text, oldLine: oldStart + k })), ...b.map((text, k) => ({ type: '+' as const, text, line: start + k }))];
  }
  const dp = Array.from({ length: a.length + 1 }, () => new Uint32Array(b.length + 1));
  for (let x = a.length - 1; x >= 0; x--) for (let y = b.length - 1; y >= 0; y--) dp[x][y] = a[x] === b[y] ? dp[x + 1][y + 1] + 1 : Math.max(dp[x + 1][y], dp[x][y + 1]);
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) out.push({ type: ' ', text: a[i], oldLine: oldStart + i++, line: start + j++ });
    else if (i < a.length && (j === b.length || dp[i + 1][j] >= dp[i][j + 1])) out.push({ type: '-', text: a[i], oldLine: oldStart + i++ });
    else out.push({ type: '+', text: b[j], line: start + j++ });
  }
  return out;
}

export function hunkLines(hunk: DiffHunk): DiffLine[] {
  const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(hunk.header);
  let oldLine = Number(match?.[1] ?? 1), line = Number(match?.[2] ?? 1);
  return hunk.lines.filter(s => /^[ +\-]/.test(s)).map(s => {
    const type = s[0] as DiffLine['type'];
    return { type, text: s.slice(1), ...(type !== '+' ? { oldLine: oldLine++ } : {}), ...(type !== '-' ? { line: line++ } : {}) };
  });
}

export function otherHunks(hunks: DiffHunk[], functions: Pick<ChangedFn, 'oldLine' | 'line' | 'old' | 'new'>[]): DiffHunk[] {
  const inside = (n: number | undefined, start: number | null, text: string | null) => n !== undefined && start !== null && text !== null && n >= start && n < start + text.split('\n').length;
  return hunks.filter(h => hunkLines(h).some(l => l.type !== ' ' && !functions.some(f => l.type === '-' ? inside(l.oldLine, f.oldLine, f.old) : inside(l.line, f.line, f.new))));
}

// 合并契约以一个栈顶为目标；分叉栈分别审阅，不把旁支混入 expectedHeads。
export function stackFor<T extends Pick<SmallPr, 'id' | 'stackOn' | 'status'>>(prs: T[], id: string): T[] {
  const selected = prs.find(p => p.id === id);
  if (!selected) return [];
  const chain: T[] = [selected], seen = new Set([id]);
  let p = selected;
  while (p.stackOn) {
    const parent = prs.find(x => x.id === p.stackOn);
    if (!parent || seen.has(parent.id)) break;
    chain.unshift(parent); seen.add(parent.id); p = parent;
  }
  p = selected;
  while (true) {
    const children = prs.filter(x => x.stackOn === p.id && !seen.has(x.id) && x.status !== 'merged');
    if (children.length !== 1) break;
    p = children[0]; chain.push(p); seen.add(p.id);
  }
  return chain;
}

export function finalMergeReason(issue: Pick<LoopIssue, 'status' | 'needsSync' | 'featHead'>, prs: Pick<SmallPr, 'status'>[], uat?: Pick<UatEntry, 'valid' | 'report'>): string {
  if (issue.status === 'closed') return '已完成';
  if (issue.status === 'cancelled') return '已取消';
  if (issue.needsSync) return '需先同步主干';
  if (!prs.length || prs.some(p => p.status !== 'merged')) return '需先合并全部小 PR';
  if (!uat?.report) return '需先提交通过的验收报告';
  if (!uat.valid || uat.report.commit !== issue.featHead) return '报告已失效，需复测';
  if (uat.report.verdict !== 'pass') return '验收不过，需修复后复测';
  return '';
}
export function diffStats(lines: DiffLine[]): { added: number; deleted: number } {
  let added = 0;
  let deleted = 0;
  for (const l of lines) {
    if (l.type === '+') added++;
    else if (l.type === '-') deleted++;
  }
  return { added, deleted };
}

export function isVibecDataPath(path: string): boolean {
  const normalized = path.replace(/\\/g, '/').replace(/^\.\//, '');
  return normalized === '.vibec' || normalized.startsWith('.vibec/');
}

export function defaultPromptIssues(issues: Pick<LoopIssue, 'id' | 'status' | 'needsTutorial'>[], uats: Pick<UatEntry, 'issueId' | 'report'>[]): number[] {
  return issues.filter(i => i.status !== 'closed' && i.status !== 'cancelled' && (i.status === 'in_progress' || i.status === 'awaiting_sync' || i.needsTutorial || uats.some(u => u.issueId === i.id && u.report?.verdict === 'fail'))).map(i => i.id);
}

export function sortIssuesLatestFirst<T extends { id: number }>(issues: readonly T[]): T[] {
  return [...issues].sort((a, b) => b.id - a.id);
}


/** 按用户需要处理的事项组织收件箱。 */
export function inboxGroups(state: { issues: LoopIssue[]; prs: SmallPr[] }) {
  type Item = { kind: 'pr'; prId: string } | { kind: 'issue' | 'final'; issueId: number };
  const groups: { label: string; items: Item[] }[] = [
    { label: '待审 PR', items: [] }, { label: '打回与冲突', items: [] },
    { label: '待验收', items: [] }, { label: '等 AI', items: [] },
  ];
  for (const issue of state.issues) {
    if (issue.status === 'closed' || issue.status === 'cancelled') continue;
    if (issue.syncConflict) { groups[1].items.push({ kind: 'issue', issueId: issue.id }); continue; }
    const prs = state.prs.filter(p => p.issueId === issue.id);
    const pending = prs.filter(p => p.status !== 'merged');
    if (pending.length) {
      for (const pr of pending) groups[pr.blocked || pr.status === 'changes_requested' ? 1 : 0].items.push({ kind: 'pr', prId: pr.id });
    } else if (issue.status === 'awaiting_uat' || (prs.length && !issue.needsSync && !issue.needsTutorial)) {
      groups[2].items.push({ kind: 'final', issueId: issue.id });
    } else groups[3].items.push({ kind: 'issue', issueId: issue.id });
  }
  return groups;
}

export interface SidebarActionItem {
  key: string;
  kind: 'pr' | 'final' | 'issue';
  issueId: number;
  prId?: string;
  title: string;
  subtitle: string;
  badge: string;
  tone: 'accent' | 'red' | 'amber' | 'muted';
  route: { page: 'pr'; prId: string } | { page: 'final'; issueId: number } | { page: 'issue'; issueId: number };
}

export interface SidebarActiveIssue {
  issue: LoopIssue;
  pendingPrs: SmallPr[];
}

export interface SidebarSections {
  todo: SidebarActionItem[];
  active: SidebarActiveIssue[];
  archived: LoopIssue[];
}

/** 生成任务页左侧 3 分区收件箱数据：待我处理（直达 PR/验收）、进行中的 Issue（下挂未合并 PR）、已完成归档。 */
export function sidebarSections(state: { issues: LoopIssue[]; prs: SmallPr[] }): SidebarSections {
  const groups = inboxGroups(state);
  const todo: SidebarActionItem[] = [];
  for (const group of groups.slice(0, 3)) {
    for (const item of group.items) {
      if (item.kind === 'pr') {
        const pr = state.prs.find(p => p.id === item.prId);
        if (!pr) continue;
        const blockedOrReturned = pr.blocked || pr.status === 'changes_requested';
        todo.push({
          key: `pr:${pr.id}`,
          kind: 'pr',
          issueId: pr.issueId,
          prId: pr.id,
          title: `PR ${pr.id}${pr.title ? ` · ${pr.title}` : ''}`,
          subtitle: `#${pr.issueId}`,
          badge: pr.status === 'changes_requested' ? '已打回' : pr.blocked ? '被阻塞' : '待审',
          tone: blockedOrReturned ? 'red' : 'accent',
          route: { page: 'pr', prId: pr.id },
        });
      } else if (item.kind === 'final') {
        const issue = state.issues.find(i => i.id === item.issueId);
        if (!issue) continue;
        todo.push({
          key: `final:${issue.id}`,
          kind: 'final',
          issueId: issue.id,
          title: `#${issue.id}${issue.title ? ` ${issue.title}` : ''}`,
          subtitle: '待 UAT 验收',
          badge: '待验收',
          tone: 'amber',
          route: { page: 'final', issueId: issue.id },
        });
      } else {
        const issue = state.issues.find(i => i.id === item.issueId);
        if (!issue) continue;
        todo.push({
          key: `conflict:${issue.id}`,
          kind: 'issue',
          issueId: issue.id,
          title: `#${issue.id}${issue.title ? ` ${issue.title}` : ''}`,
          subtitle: '同步主干冲突',
          badge: '同步冲突',
          tone: 'red',
          route: { page: 'final', issueId: issue.id },
        });
      }
    }
  }
  const active: SidebarActiveIssue[] = [];
  const archived: LoopIssue[] = [];
  for (const issue of state.issues) {
    if (issue.status === 'closed' || issue.status === 'cancelled') archived.push(issue);
    else active.push({ issue, pendingPrs: state.prs.filter(p => p.issueId === issue.id && p.status !== 'merged') });
  }
  return { todo, active, archived };
}
