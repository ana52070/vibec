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
  label?: string;
  title?: string;
  /** 从顶部启动卡片扇出 */
  boot?: boolean;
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
    if (seenE.has(id) || e.from === e.to) return;
    seenE.add(id);
    edges.push({ ...e, id });
  };
  // 列内：树形连线
  lanes.forEach((l) => {
    const vis = new Set(l.visible);
    for (const v of l.visible) {
      if (v === l.root) continue;
      let a = parentOf.get(v);
      while (a && !vis.has(a)) a = parentOf.get(a);
      push({ from: a ?? l.root, to: v, kind: "tree" });
    }
  });
  // 跨列：启动线程
  for (const e of p.edges) {
    if (e.kind !== "spawn" || !rootSet.has(e.to)) continue;
    const a = repr(e.from);
    if (!a || laneOf.get(a) === laneOf.get(e.to)) continue;
    push({ from: a, to: e.to, kind: "spawn", label: a === boot ? undefined : "开线程", boot: a === boot });
    const tl = lanes[laneOf.get(e.to) ?? -1];
    if (tl && !tl.from) tl.from = a;
  }
  // 跨列：AI 登记的数据流 / 唤醒
  for (const e of p.flows) {
    const a = repr(e.from), b = repr(e.to);
    if (!a || !b || laneOf.get(a) === laneOf.get(b)) continue;
    const label = e.label ?? "";
    const text = label.includes("：") ? label.split("：").slice(1).join("：") : label;
    push({ from: a, to: b, kind: "flow", label: text.length > 12 ? text.slice(0, 12) + "…" : text, title: label });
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
