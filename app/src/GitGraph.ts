export interface GraphSegment { from: number; to: number; color: number; half: "top" | "bottom" }
export interface GraphLane { lane: number; color: number }
export interface GraphRow { lane: number; color: number; segments: GraphSegment[]; bottom: GraphLane[] }

/** 输入按拓扑顺序由新到旧；空列复用，活跃列不平移，展开区可直接延续 bottom。 */
export function layoutGitGraph(commits: readonly { sha: string; parents: readonly string[] }[]): { rows: GraphRow[]; width: number } {
  const visible = new Set(commits.map(c => c.sha));
  const active: ({ sha: string; color: number } | null)[] = [];
  let nextColor = 0;
  let width = 1;
  const vacant = () => {
    const free = active.indexOf(null);
    return free < 0 ? active.length : free;
  };
  const rows = commits.map(commit => {
    let lane = active.findIndex(l => l?.sha === commit.sha);
    const incoming = lane >= 0;
    if (!incoming) {
      lane = vacant();
      active[lane] = { sha: commit.sha, color: nextColor++ };
    }
    const color = active[lane]!.color;
    const segments: GraphSegment[] = [];
    active.forEach((l, i) => {
      if (l && (i !== lane || incoming)) segments.push({ from: i, to: i, color: l.color, half: "top" });
      if (l && i !== lane) segments.push({ from: i, to: i, color: l.color, half: "bottom" });
    });
    active[lane] = null;
    const parents = [...new Set(commit.parents)].filter(p => visible.has(p));
    parents.forEach((sha, i) => {
      let target = active.findIndex(l => l?.sha === sha);
      if (target < 0) {
        target = i === 0 && active[lane] === null ? lane : vacant();
        active[target] = { sha, color: i === 0 ? color : nextColor++ };
      }
      segments.push({ from: lane, to: target, color: active[target]!.color, half: "bottom" });
    });
    width = Math.max(width, lane + 1, active.length);
    while (active.length && active[active.length - 1] === null) active.pop();
    const bottom = active.flatMap((l, i) => l ? [{ lane: i, color: l.color }] : []);
    return { lane, color, segments, bottom };
  });
  return { rows, width };
}
