// C 视图：模块分区画布的建模 + ELK 分层布局（含正交连线路由）
import ELK from "elkjs/lib/elk.bundled.js";
import type { Fn, GEdge, ProjectView } from "./api";

export interface Index {
  byId: Map<string, Fn>;
  byName: Map<string, Fn[]>;
  out: Map<string, GEdge[]>;
  inc: Map<string, GEdge[]>;
}

export function buildIndex(p: ProjectView): Index {
  const byId = new Map(p.functions.map((f) => [f.id, f]));
  const byName = new Map<string, Fn[]>();
  for (const f of p.functions) (byName.get(f.name) ?? byName.set(f.name, []).get(f.name)!).push(f);
  const out = new Map<string, GEdge[]>();
  const inc = new Map<string, GEdge[]>();
  for (const e of [...p.edges, ...p.flows]) {
    (out.get(e.from) ?? out.set(e.from, []).get(e.from)!).push(e);
    (inc.get(e.to) ?? inc.set(e.to, []).get(e.to)!).push(e);
  }
  return { byId, byName, out, inc };
}

/** 按名字找项目内函数：同文件优先，其次唯一 */
export function resolveName(ix: Index, name: string, fromFile?: string): Fn | undefined {
  const c = ix.byName.get(name);
  if (!c?.length) return undefined;
  return c.find((f) => f.file === fromFile) ?? (c.length === 1 ? c[0] : undefined);
}

// ---------- 配色 ----------

const PALETTE = ["#1d4ed8", "#6d3fb0", "#0f8a5f", "#b45309", "#0e7490", "#be185d", "#4d7c0f", "#9333ea"];
export function zoneColor(mod: string, all: string[]): string {
  if (mod === "." || mod === "src") return "#444";
  const i = all.filter((m) => m !== "." && m !== "src").indexOf(mod);
  return PALETTE[(i < 0 ? 0 : i) % PALETTE.length];
}

const NOISE_SEG = new Set(["src", "code", "inc", "include", "source", "sources", "lib"]);
export function zoneTitle(mod: string): string {
  if (mod === ".") return "根目录";
  const segs = mod.split("/").filter((s) => !NOISE_SEG.has(s.toLowerCase()));
  return segs.length ? segs.join(" / ") : mod;
}

// ---------- 建模 ----------

export interface VarNode {
  key: string; // "g:name" | "m:Class::field"
  name: string;
  ty: string;
  writers: string[];
  readers: string[];
}

export interface ZoneGraph {
  modules: string[];
  visible: Map<string, string[]>; // module → 可见函数 id
  hidden: Map<string, number>; // module → 隐藏数量
  vars: VarNode[];
  edges: ZEdge[];
}

export interface ZEdge {
  id: string;
  from: string;
  to: string;
  kind: "call" | "spawn" | "write" | "read" | "flow";
  label?: string;
  dim?: boolean; // 经过隐藏函数的压缩边
}

export function buildZones(p: ProjectView, ix: Index, expanded: Set<string>): ZoneGraph {
  const spawners = new Set(p.edges.filter((e) => e.kind === "spawn").map((e) => e.from));
  const important = (f: Fn) => f.threadEntry || spawners.has(f.id) || !!f.annotation || f.name === "main";
  const modulesAll = [...new Set(p.functions.map((f) => f.module))].sort();
  const vis = new Set<string>();
  const visible = new Map<string, string[]>();
  const hidden = new Map<string, number>();
  for (const m of modulesAll) {
    const fs = p.functions.filter((f) => f.module === m);
    const show = fs.filter((f) => expanded.has(m) || important(f));
    if (show.length) visible.set(m, show.map((f) => f.id));
    show.forEach((f) => vis.add(f.id));
    if (fs.length > show.length || expanded.has(m)) hidden.set(m, fs.length - show.length);
  }
  // 整个模块都没有重要函数：仍显示为一个空区块（只有 +N）
  for (const m of modulesAll) if (!visible.has(m)) visible.set(m, []);

  // 调用边：穿过隐藏函数压缩
  const edges: ZEdge[] = [];
  const seen = new Set<string>();
  const push = (e: ZEdge) => {
    const k = `${e.kind}|${e.from}|${e.to}`;
    if (seen.has(k) || e.from === e.to) return;
    seen.add(k);
    edges.push({ ...e, id: k });
  };
  for (const a of vis) {
    const stack: { id: string; via: string[]; spawn: boolean }[] = [{ id: a, via: [], spawn: false }];
    const visited = new Set([a]);
    while (stack.length) {
      const cur = stack.pop()!;
      for (const e of ix.out.get(cur.id) ?? []) {
        if (e.kind !== "call" && e.kind !== "spawn") continue;
        if (visited.has(e.to)) continue;
        visited.add(e.to);
        const spawn = cur.spawn || e.kind === "spawn";
        if (vis.has(e.to)) {
          const via = cur.via.map((id) => ix.byId.get(id)?.name ?? "").filter(Boolean);
          push({ id: "", from: a, to: e.to, kind: spawn ? "spawn" : "call", label: via.length ? `经 ${via.join(" → ")}` : undefined, dim: via.length > 0 });
        } else if (cur.via.length < 3) {
          stack.push({ id: e.to, via: [...cur.via, e.to], spawn });
        }
      }
    }
  }
  // AI 数据流
  for (const e of p.flows) if (vis.has(e.from) && vis.has(e.to)) push({ id: "", from: e.from, to: e.to, kind: "flow", label: e.label });

  // 共享变量胶囊：被 ≥2 个可见函数用到，且有人写
  const globalsByName = new Map(p.globals.map((g) => [g.name, g]));
  const syncFields = new Map<string, string>(); // "Class::field" → type
  for (const c of p.classes) for (const fd of c.fields) if (fd.sync) syncFields.set(`${c.name}::${fd.name}`, fd.ty);
  const use = new Map<string, { name: string; ty: string; w: Set<string>; r: Set<string> }>();
  const touch = (key: string, name: string, ty: string, fid: string, write: boolean) => {
    const u = use.get(key) ?? use.set(key, { name, ty, w: new Set(), r: new Set() }).get(key)!;
    (write ? u.w : u.r).add(fid);
  };
  for (const id of vis) {
    const f = ix.byId.get(id)!;
    for (const g of f.globals) {
      const gi = globalsByName.get(g);
      if (!gi || gi.isConst) continue;
      touch(`g:${g}`, g, gi.ty, id, f.writes.includes(g));
    }
    if (f.class)
      for (const fd of f.fields) {
        const ty = syncFields.get(`${f.class}::${fd}`);
        if (ty) touch(`m:${f.class}::${fd}`, fd, ty, id, f.writes.includes(fd));
      }
  }
  const vars: VarNode[] = [];
  for (const [key, u] of use) {
    for (const w of u.w) u.r.delete(w);
    if (u.w.size + u.r.size < 2 || u.w.size === 0) continue;
    vars.push({ key, name: u.name, ty: u.ty, writers: [...u.w], readers: [...u.r] });
    for (const w of u.w) push({ id: "", from: w, to: key, kind: "write" });
    for (const r of u.r) push({ id: "", from: key, to: r, kind: "read" });
  }
  // 区块顺序：从 main 所在区块出发，沿调用/启动线程 BFS；用于布局时决定上下顺序
  const modOf = (id: string) => ix.byId.get(id)?.module;
  const start = p.functions.find((f) => f.name === "main")?.module ?? p.functions.find((f) => f.threadEntry)?.module;
  const ordered: string[] = [];
  if (start && visible.has(start)) {
    const q = [start];
    const seenM = new Set(q);
    while (q.length) {
      const m = q.shift()!;
      ordered.push(m);
      for (const e of edges)
        if ((e.kind === "call" || e.kind === "spawn") && modOf(e.from) === m) {
          const n = modOf(e.to);
          if (n && !seenM.has(n) && visible.has(n)) (seenM.add(n), q.push(n));
        }
    }
  }
  for (const m of visible.keys()) if (!ordered.includes(m)) ordered.push(m);
  return { modules: ordered, visible, hidden, vars, edges };
}

// ---------- 布局 ----------

export interface Size {
  width: number;
  height: number;
}
export interface LaidOut {
  pos: Map<string, { x: number; y: number }>; // 子节点为相对父区块的坐标
  zoneSize: Map<string, Size>;
  routes: Map<string, { x: number; y: number }[]>; // 边 id → 绝对坐标折线
}

const elk = new ELK();
export const ZONE_PREFIX = "zone:";

/** 两级布局：先排每个区块内部（上→下），再把区块当整体排顶层（也是上→下，适合竖长的画布） */
export async function layoutZones(z: ZoneGraph, sizes: Map<string, Size>): Promise<LaidOut> {
  const zoneOf = new Map<string, string>();
  for (const [m, ids] of z.visible) for (const id of ids) zoneOf.set(id, ZONE_PREFIX + m);
  const pos = new Map<string, { x: number; y: number }>();
  const zoneSize = new Map<string, Size>();
  const PAD = { top: 48, side: 18, bottom: 18 };

  await Promise.all(
    z.modules.map(async (m) => {
      const id = ZONE_PREFIX + m;
      const ids = z.visible.get(m)!;
      if (!ids.length) {
        zoneSize.set(id, { width: 230, height: 44 });
        return;
      }
      const inner = new Set(ids);
      const g = {
        id,
        layoutOptions: {
          "elk.algorithm": "layered",
          "elk.direction": "DOWN",
          "elk.spacing.nodeNode": "22",
          "elk.layered.spacing.nodeNodeBetweenLayers": "34",
          "elk.separateConnectedComponents": "true",
          "elk.spacing.componentComponent": "26",
          "elk.aspectRatio": "1.2",
          "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
        },
        children: ids.map((cid) => ({ id: cid, ...(sizes.get(cid) ?? { width: 290, height: 90 }) })),
        edges: z.edges.filter((e) => inner.has(e.from) && inner.has(e.to) && e.kind !== "flow").map((e) => ({ id: e.id, sources: [e.from], targets: [e.to] })),
      };
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const r: any = await elk.layout(g as any);
      for (const c of r.children ?? []) pos.set(c.id, { x: c.x + PAD.side, y: c.y + PAD.top });
      zoneSize.set(id, { width: Math.max(230, r.width + PAD.side * 2), height: r.height + PAD.top + PAD.bottom });
    }),
  );

  // 顶层：区块 + 变量胶囊
  const top = (id: string) => zoneOf.get(id) ?? id;
  const seen = new Set<string>();
  const topEdges: { id: string; sources: string[]; targets: string[]; layoutOptions: Record<string, string> }[] = [];
  // 调用/启动线程决定上下顺序；读写变量、AI 数据流只是“顺便连上”
  const order = [...z.edges].sort((x, y) => Number(x.kind !== "call" && x.kind !== "spawn") - Number(y.kind !== "call" && y.kind !== "spawn"));
  for (const e of order) {
    const a = top(e.from), b = top(e.to);
    if (a === b) continue;
    const k = a + ">" + b;
    if (seen.has(k) || seen.has(b + ">" + a)) continue;
    seen.add(k);
    const strong = e.kind === "call" || e.kind === "spawn";
    topEdges.push({ id: "t" + topEdges.length, sources: [a], targets: [b], layoutOptions: { "elk.layered.priority.direction": strong ? "10" : "0" } });
  }
  const g = {
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "DOWN",
      "elk.spacing.nodeNode": "50",
      "elk.layered.spacing.nodeNodeBetweenLayers": "70",
      "elk.layered.nodePlacement.strategy": "NETWORK_SIMPLEX",
      "elk.separateConnectedComponents": "true",
      "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
    },
    children: [
      ...z.modules.map((m) => ({ id: ZONE_PREFIX + m, ...zoneSize.get(ZONE_PREFIX + m)! })),
      ...z.vars.map((v) => ({ id: v.key, ...(sizes.get(v.key) ?? { width: 150, height: 46 }) })),
    ],
    edges: topEdges,
  };
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const r: any = await elk.layout(g as any);
  for (const c of r.children ?? []) pos.set(c.id, { x: c.x, y: c.y });
  return { pos, zoneSize, routes: new Map() };
}
