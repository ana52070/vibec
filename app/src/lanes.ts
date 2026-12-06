// 线程分列画布的建模与布局：每个线程一列，列内按调用顺序从上往下，只挑少量关键卡片
import { shortName, type Fn, type ProjectView } from "./api";
import type { Index } from "./graph";

export interface Lane {
  root: string;
  title: string;
  sub: string;
  color: string;
  /** 归属这一列的全部函数（调用树先序） */
  members: string[];
  /** 画在画布上的卡片（先序） */
  visible: string[];
  hidden: number;
  /** 可见卡片的缩进层级 */
  depth: Map<string, number>;
  /** 可见卡片 → 中间被折叠的函数名 */
  via: Map<string, string[]>;
  /** 由哪张卡片开出的线程 */
  from?: string;
}

export interface LEdge {
  id: string;
  from: string;
  to: string;
  kind: "tree" | "spawn" | "flow";
  /** 信息来源：fact = 解析出的确定性事实，ai = AI 推断登记 */
  source?: "fact" | "ai";
  label?: string;
  title?: string;
  /** 从顶部启动卡片扇出 */
  boot?: boolean;
  /** 合并前的完整数据流，供端点聚焦与悬浮详情使用。 */
  members?: LEdge[];
}

export interface VarRow {
  key: string;
  name: string;
  ty: string;
  /** 每列（boot 在最前，如果有）："w" 写（含读）/ "r" 只读 / "" 不碰 */
  cells: ("w" | "r" | "")[];
}

export interface LaneModel {
  boot: string | null;
  lanes: Lane[];
  laneOf: Map<string, number>;
  edges: LEdge[];
  vars: VarRow[];
}

const PALETTE = ["#c2410c", "#5b21b6", "#047857", "#0e7490", "#be185d", "#4d7c0f", "#1d4ed8", "#a16207"];

/** 线程标题：取入口函数说明冒号前的部分，比如“网页服务线程：……” → “网页服务线程” */
function laneTitle(f: Fn): string {
  const s = f.annotation?.summary ?? "";
  const head = s.split(/[：:]/)[0].trim();
  if (head && head.length <= 14 && head !== s) return head;
  if (f.name === "main") return "主线程";
  return shortName(f);
}

export function buildLanes(p: ProjectView, ix: Index, expanded: Set<string>, pinned: Set<string>, cardsPerLane = 4): LaneModel {
  const roots = p.threadMap.roots.filter((r) => ix.byId.has(r) && !ix.byId.get(r)!.library);
  const rootSet = new Set(roots);
  const calls = (id: string) => (ix.out.get(id) ?? []).filter((e) => e.kind === "call" && !ix.byId.get(e.to)?.library).map((e) => e.to);

  // 每个线程根出发的 BFS 距离（不穿过别的线程根）
  const dist = new Map<string, Map<string, number>>();
  for (const r of roots) {
    const d = new Map([[r, 0]]);
    const q = [r];
    while (q.length) {
      const x = q.shift()!;
      for (const y of calls(x)) if (!rootSet.has(y) && !d.has(y)) (d.set(y, d.get(x)! + 1), q.push(y));
    }
    dist.set(r, d);
  }

  // 函数归属：离哪个线程根最近就归哪个根
  const owner = new Map<string, string>();
  for (const f of p.functions.filter(f => !f.library)) {
    let best: string | undefined, bd = Infinity;
    for (const r of roots) {
      const d = dist.get(r)!.get(f.id);
      if (d !== undefined && d < bd) (bd = d), (best = r);
    }
    if (best) owner.set(f.id, best);
  }

  // 列顺序：从 main 出发，沿“启动线程”广度优先（只看归属本线程的函数开出的线程）
  const spawnsOf = (r: string) => {
    const d = dist.get(r)!;
    const out: string[] = [];
    for (const m of [...d.keys()].filter((m) => owner.get(m) === r).sort((a, b) => d.get(a)! - d.get(b)!))
      for (const e of ix.out.get(m) ?? []) if (e.kind === "spawn" && rootSet.has(e.to) && !out.includes(e.to)) out.push(e.to);
    return out;
  };
  const main = roots.find((r) => ix.byId.get(r)!.name === "main");
  const order: string[] = [];
  const q = main ? [main] : [];
  const seenR = new Set(q);
  const visit = () => {
    while (q.length) {
      const r = q.shift()!;
      order.push(r);
      for (const t of spawnsOf(r)) if (!seenR.has(t)) (seenR.add(t), q.push(t));
    }
  };
  visit();
  for (const r of roots)
    if (!seenR.has(r)) {
      seenR.add(r);
      q.push(r);
      visit();
    }

  const laneOf = new Map<string, number>();
  for (const [f, r] of owner) laneOf.set(f, order.indexOf(r));

  const spawners = new Set(p.edges.filter((e) => e.kind === "spawn").map((e) => e.from));
  const flowEnds = new Set(p.flows.flatMap((e) => [e.from, e.to]));
  const parentOf = new Map<string, string>();

  const lanes: Lane[] = order.map((r, li) => {
    // 列内调用树：只走归属本列的函数
    const kids = new Map<string, string[]>();
    const seen = new Set([r]);
    const bq = [r];
    while (bq.length) {
      const x = bq.shift()!;
      for (const y of calls(x))
        if (!seen.has(y) && laneOf.get(y) === li) {
          seen.add(y);
          parentOf.set(y, x);
          (kids.get(x) ?? kids.set(x, []).get(x)!).push(y);
          bq.push(y);
        }
    }
    const members: string[] = [];
    const pre = (x: string) => {
      members.push(x);
      for (const k of kids.get(x) ?? []) pre(k);
    };
    pre(r);

    let visible: string[];
    if (expanded.has(r)) visible = members;
    else {
      const must = new Set(members.filter((m) => m === r || spawners.has(m) || flowEnds.has(m) || pinned.has(m)));
      for (const m of members) {
        if (must.size >= cardsPerLane) break;
        if (ix.byId.get(m)!.annotation) must.add(m);
      }
      visible = members.filter((m) => must.has(m));
    }
    const vis = new Set(visible);
    const depth = new Map<string, number>([[r, 0]]);
    const via = new Map<string, string[]>();
    for (const v of visible) {
      if (v === r) continue;
      const skipped: string[] = [];
      let a = parentOf.get(v);
      while (a && !vis.has(a)) {
        skipped.unshift(ix.byId.get(a)!.name);
        a = parentOf.get(a);
      }
      depth.set(v, Math.min(3, (depth.get(a ?? r) ?? 0) + 1));
      if (skipped.length) via.set(v, skipped);
    }
    const f = ix.byId.get(r)!;
    return {
      root: r,
      title: laneTitle(f),
      sub: `${shortName(f)} · ${f.module === "." ? "根目录" : f.module}`,
      color: f.name === "main" ? "#57534e" : PALETTE[li % PALETTE.length],
      members,
      visible,
      hidden: members.length - visible.length,
      depth,
      via,
    };
  });

  // main 只有自己一张卡：画成顶部的启动卡，不占一列
  let boot: string | null = null;
  if (main && lanes[0]?.root === main && lanes[0].visible.length === 1) boot = main;

  // 卡片代表：不可见的函数用它最近的可见祖先代替
  const repr = (id: string): string | undefined => {
    const li = laneOf.get(id);
    if (li === undefined) return undefined;
    const vis = new Set(lanes[li].visible);
    let x: string | undefined = id;
    while (x && !vis.has(x)) x = parentOf.get(x);
    return x;
  };

  const edges: LEdge[] = [];
  const seenE = new Set<string>();
  const push = (e: Omit<LEdge, "id">) => {
    const id = `${e.kind}|${e.from}|${e.to}`;
    if ((e.kind !== "flow" && seenE.has(id)) || e.from === e.to) return;
    seenE.add(id);
    edges.push({ ...e, id: e.kind === "flow" ? `${id}|${edges.length}` : id });
  };
  // 列内：树形连线
  lanes.forEach((l) => {
    const vis = new Set(l.visible);
    for (const v of l.visible) {
      if (v === l.root) continue;
      let a = parentOf.get(v);
      while (a && !vis.has(a)) a = parentOf.get(a);
      push({ from: a ?? l.root, to: v, kind: "tree", source: "fact" });
    }
  });
  // 跨列：启动线程
  for (const e of p.edges) {
    if (e.kind !== "spawn" || !rootSet.has(e.to)) continue;
    const a = repr(e.from);
    if (!a || laneOf.get(a) === laneOf.get(e.to)) continue;
    push({ from: a, to: e.to, kind: "spawn", source: "fact", label: a === boot ? undefined : "开线程", boot: a === boot });
    const tl = lanes[laneOf.get(e.to) ?? -1];
    if (tl && !tl.from) tl.from = a;
  }
  // 跨列：AI 登记的数据流 / 唤醒
  for (const e of p.flows) {
    const a = repr(e.from), b = repr(e.to);
    if (!a || !b || laneOf.get(a) === laneOf.get(b)) continue;
    const label = e.label ?? "";
    const text = label.includes("：") ? label.split("：").slice(1).join("：") : label;
    push({ from: a, to: b, kind: "flow", source: "ai", label: text.length > 12 ? text.slice(0, 12) + "…" : text, title: label });
  }

  // 共享变量矩阵
  const cols = lanes.length;
  const globals = new Map(p.globals.filter((g) => !g.isConst).map((g) => [g.name, g]));
  const sync = new Map<string, string>();
  for (const c of p.classes) for (const fd of c.fields) if (fd.sync) sync.set(`${c.name}::${fd.name}`, fd.ty);
  const rows = new Map<string, VarRow>();
  const mark = (key: string, name: string, ty: string, li: number, w: boolean) => {
    const r = rows.get(key) ?? rows.set(key, { key, name, ty, cells: Array(cols).fill("") }).get(key)!;
    if (w) r.cells[li] = "w";
    else if (!r.cells[li]) r.cells[li] = "r";
  };
  for (const f of p.functions.filter(f => !f.library)) {
    const li = laneOf.get(f.id);
    if (li === undefined) continue;
    for (const g of f.globals) {
      const gi = globals.get(g);
      if (gi) mark(`g:${g}`, g, gi.ty, li, f.writes.includes(g));
    }
    if (f.class)
      for (const fd of f.fields) {
        const ty = sync.get(`${f.class}::${fd}`);
        if (ty) mark(`m:${f.class}::${fd}`, fd, ty, li, f.writes.includes(fd));
      }
  }
  const vars = [...rows.values()].filter((r) => r.cells.filter(Boolean).length >= 2 && r.cells.includes("w"));
  vars.sort((a, b) => b.cells.filter((c) => c === "w").length - a.cells.filter((c) => c === "w").length);

  return { boot, lanes, laneOf, edges, vars };
}

// ---------- 布局 ----------

export interface Size {
  width: number;
  height: number;
}
export const CARD_W = 300;
const INDENT = 26;
const LANE_GAP = 150;
const V_GAP = 34;
/** 入口卡片上方的列标题高度（标题是入口卡片的一部分） */
const HEAD_H = 50;
/** 线程太多时换行：每行最多几列 */
export const PER_ROW = 5;

/** 全部模式按有向线程对合并；保留原始端点和每条文字。 */
export function mergeFlowEdges(edges: LEdge[], laneOf: Map<string, number>): LEdge[] {
  const groups = new Map<string, LEdge>();
  const result: LEdge[] = [];
  for (const e of edges) {
    if (e.kind !== "flow") { result.push(e); continue; }
    const key = `${laneOf.get(e.from) ?? e.from}|${laneOf.get(e.to) ?? e.to}`;
    const group = groups.get(key);
    if (group) group.members!.push(e);
    else {
      const merged = { ...e, id: `flow-group|${key}`, members: [e] };
      groups.set(key, merged);
      result.push(merged);
    }
  }
  for (const group of groups.values()) {
    const members = group.members!;
    group.label = (members[0].label || "数据流") + (members.length > 1 ? ` 等 ${members.length} 条` : "");
    group.title = members.map((e, i) => `${i + 1}. ${e.title || e.label || "数据流"}`).join("\n");
  }
  return result;
}

export type Point = { x: number; y: number };
export type RouteBox = Point & Size;

/** 将正交折线转为带二次曲线圆角的 SVG 路径。 */
export function roundedPath(points: Point[], radius = 10): string {
  if (!points.length) return "";
  let path = `M${points[0].x},${points[0].y}`;
  for (let i = 1; i < points.length - 1; i++) {
    const a = points[i - 1], b = points[i], c = points[i + 1];
    const ab = Math.hypot(b.x - a.x, b.y - a.y), bc = Math.hypot(c.x - b.x, c.y - b.y);
    if (!ab || !bc) continue;
    const r = Math.min(radius, ab / 2, bc / 2);
    path += ` L${b.x + (a.x - b.x) * r / ab},${b.y + (a.y - b.y) * r / ab} Q${b.x},${b.y} ${b.x + (c.x - b.x) * r / bc},${b.y + (c.y - b.y) * r / bc}`;
  }
  const last = points[points.length - 1];
  return `${path} L${last.x},${last.y}`;
}

/** 优先使用列间通道；被卡片阻挡时在卡片外沿的可见网格上寻找最短正交路径。 */
export function routeFlow(start: Point, end: Point, boxes: RouteBox[], channel: number, sourceSide: number, targetSide: number, offset = 0): Point[] {
  const gap = 18 + offset;
  const a = { x: start.x + sourceSide * gap, y: start.y };
  const b = { x: end.x + targetSide * gap, y: end.y };
  const clear = (p: Point, q: Point) => !boxes.some(r => p.x === q.x
    ? p.x > r.x - 8 && p.x < r.x + r.width + 8 && Math.max(p.y, q.y) > r.y - 8 && Math.min(p.y, q.y) < r.y + r.height + 8
    : p.y > r.y - 8 && p.y < r.y + r.height + 8 && Math.max(p.x, q.x) > r.x - 8 && Math.min(p.x, q.x) < r.x + r.width + 8);
  const compact = (ps: Point[]) => ps.filter((p, i) => !i || p.x !== ps[i - 1].x || p.y !== ps[i - 1].y)
    .filter((p, i, all) => !i || i === all.length - 1 || !(all[i - 1].x === p.x && p.x === all[i + 1].x || all[i - 1].y === p.y && p.y === all[i + 1].y));
  const direct = [a, { x: channel, y: a.y }, { x: channel, y: b.y }, b];
  if (direct.slice(1).every((p, i) => clear(direct[i], p))) return compact([start, ...direct, end]);
  const xs = [...new Set([a.x, b.x, channel, ...boxes.flatMap(r => [r.x - gap, r.x + r.width + gap])])].sort((x, y) => x - y);
  const ys = [...new Set([a.y, b.y, ...boxes.flatMap(r => [r.y - gap, r.y + r.height + gap])])].sort((x, y) => x - y);
  const width = xs.length;
  const source = ys.indexOf(a.y) * width + xs.indexOf(a.x), target = ys.indexOf(b.y) * width + xs.indexOf(b.x);
  const point = (id: number): Point => ({ x: xs[id % width], y: ys[Math.floor(id / width)] });
  // 状态含进入方向，转弯增加成本，避免锯齿。
  const costs = new Map<number, number>([[source * 3, 0]]), previous = new Map<number, number>();
  const open = new Set([source * 3]);
  let finish: number | undefined;
  while (open.size) {
    let state = -1, score = Infinity;
    for (const key of open) {
      const p = point(Math.floor(key / 3));
      const f = costs.get(key)! + Math.abs(p.x - b.x) + Math.abs(p.y - b.y);
      if (f < score) { score = f; state = key; }
    }
    open.delete(state);
    const id = Math.floor(state / 3), direction = state % 3, p = point(id);
    if (id === target) { finish = state; break; }
    const col = id % width, row = Math.floor(id / width);
    const next = [col > 0 ? id - 1 : -1, col < width - 1 ? id + 1 : -1, row > 0 ? id - width : -1, row < ys.length - 1 ? id + width : -1];
    for (const n of next) {
      if (n < 0) continue;
      const q = point(n);
      if (!clear(p, q)) continue;
      const axis = p.y === q.y ? 1 : 2, key = n * 3 + axis;
      const cost = costs.get(state)! + Math.abs(q.x - p.x) + Math.abs(q.y - p.y) + (direction && direction !== axis ? 28 : 0);
      if (cost >= (costs.get(key) ?? Infinity)) continue;
      costs.set(key, cost); previous.set(key, state); open.add(key);
    }
  }
  // 卡片相互覆盖、端口被遮挡时，仍保留贴边的出口。
  if (finish === undefined) return compact([start, ...direct, end]);
  const middle: Point[] = [];
  for (let state: number | undefined = finish; state !== undefined; state = previous.get(state)) middle.push(point(Math.floor(state / 3)));
  return compact([start, ...middle.reverse(), end]);
}

export interface Placed {
  pos: Map<string, { x: number; y: number }>;
  /** 列头：x、y、宽、整列高度 */
  heads: { x: number; y: number; width: number; height: number }[];
}

export function placeLanes(m: LaneModel, size: (id: string) => Size, perRow = PER_ROW): Placed {
  const pos = new Map<string, { x: number; y: number }>();
  const heads: Placed["heads"] = [];
  const lanes = m.lanes.filter((l) => l.root !== m.boot);
  let top = 0;
  const widthOf = (l: Lane) => CARD_W + INDENT * Math.max(0, ...l.visible.map((v) => l.depth.get(v) ?? 0));
  if (m.boot) {
    // 启动卡放在它开出的那几列正上方
    const xs: number[] = [];
    let x0 = 0;
    for (const l of lanes.slice(0, perRow)) {
      if (m.edges.some((e) => e.boot && e.to === l.root)) xs.push(x0, x0 + CARD_W);
      x0 += widthOf(l) + LANE_GAP;
    }
    const mid = xs.length ? (Math.min(...xs) + Math.max(...xs)) / 2 : CARD_W / 2;
    pos.set(m.boot, { x: Math.max(0, mid - CARD_W / 2), y: 0 });
    top = size(m.boot).height + 60;
  }
  let x = 0;
  let rowBottom = top;
  lanes.forEach((l, i) => {
    if (i > 0 && i % perRow === 0) {
      x = 0;
      top = rowBottom + 70;
    }
    // 被同一行别的列开出来的线程：从开它的那张卡的高度开始，连线就是一条横线
    let y = top;
    for (const e of m.edges)
      if (e.kind === "spawn" && e.to === l.root && !e.boot) {
        const p = pos.get(e.from);
        // 让入口卡片的卡身和开它的那张卡对齐（标题在卡身上方）
        if (p && p.y >= top) y = Math.max(y, p.y - HEAD_H);
      }
    const startY = y + HEAD_H;
    for (const v of l.visible) {
      pos.set(v, { x: x + INDENT * (l.depth.get(v) ?? 0), y });
      y += size(v).height + V_GAP;
    }
    heads.push({ x, y: startY - HEAD_H, width: widthOf(l), height: y - startY + HEAD_H });
    rowBottom = Math.max(rowBottom, y);
    x += widthOf(l) + LANE_GAP;
  });
  return { pos, heads };
}
