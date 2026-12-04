// 三种视图的节点/边构建 + ELK 自动布局
import ELK from "elkjs/lib/elk.bundled.js";
import { MarkerType, type Edge, type Node } from "@xyflow/react";
import type { Fn, GEdge, ProjectView } from "./api";

export type ViewSpec =
  | { mode: "threads" }
  | { mode: "call"; focus: string; depth: number }
  | { mode: "file"; file: string };

export type Role = "focus" | "normal" | "ghost" | "thread" | "spawner";

export interface CardData extends Record<string, unknown> {
  fn: Fn;
  role: Role;
  syncs?: string[];
  groupSize?: number;
}

export type CardNode = Node<CardData, "card">;

export const viewKey = (v: ViewSpec) =>
  v.mode === "threads" ? "threads" : v.mode === "call" ? `call:${v.focus}:${v.depth}` : `file:${v.file}`;

const MAX_NODES = 90;

export interface Index {
  byId: Map<string, Fn>;
  out: Map<string, GEdge[]>;
  inc: Map<string, GEdge[]>;
}

export function buildIndex(p: ProjectView): Index {
  const byId = new Map(p.functions.map((f) => [f.id, f]));
  const out = new Map<string, GEdge[]>();
  const inc = new Map<string, GEdge[]>();
  for (const e of [...p.edges, ...p.flows]) {
    (out.get(e.from) ?? out.set(e.from, []).get(e.from)!).push(e);
    (inc.get(e.to) ?? inc.set(e.to, []).get(e.to)!).push(e);
  }
  return { byId, out, inc };
}

interface Built {
  nodes: { id: string; data: CardData }[];
  edges: GEdge[];
}

function threadsView(p: ProjectView, ix: Index): Built {
  const tm = p.threadMap;
  const ids = new Set([...tm.roots, ...tm.spawners]);
  const nodes = [...ids]
    .filter((id) => ix.byId.has(id))
    .map((id) => ({
      id,
      data: {
        fn: ix.byId.get(id)!,
        role: (tm.roots.includes(id) ? "thread" : "spawner") as Role,
        syncs: tm.sync[id] ?? [],
        groupSize: tm.groups[id]?.length,
      },
    }));
  const flows = p.flows.filter((e) => ids.has(e.from) && ids.has(e.to));
  return { nodes, edges: [...tm.edges, ...flows] };
}

function callView(p: ProjectView, ix: Index, focus: string, depth: number): Built {
  const role = new Map<string, Role>([[focus, "focus"]]);
  let frontier = [focus];
  for (let d = 0; d < depth && role.size < MAX_NODES; d++) {
    const next: string[] = [];
    for (const id of frontier) {
      for (const e of ix.out.get(id) ?? []) {
        if (e.kind === "flow") continue;
        if (!role.has(e.to) && role.size < MAX_NODES) {
          role.set(e.to, d + 1 === depth ? "ghost" : "normal");
          next.push(e.to);
        }
      }
    }
    frontier = next;
  }
  for (const e of ix.inc.get(focus) ?? []) {
    if (!role.has(e.from) && role.size < MAX_NODES) role.set(e.from, "ghost");
  }
  // 末层但自己也有说明的，升级为普通卡片
  for (const [id, r] of role) {
    if (r === "ghost" && ix.byId.get(id)?.annotation && depth > 1) role.set(id, "normal");
  }
  return pick(p, ix, role);
}

function fileView(p: ProjectView, ix: Index, file: string): Built {
  const role = new Map<string, Role>();
  const local = p.functions.filter((f) => f.file === file);
  for (const f of local) role.set(f.id, "normal");
  for (const f of local)
    for (const e of ix.out.get(f.id) ?? [])
      if (!role.has(e.to) && role.size < MAX_NODES * 2) role.set(e.to, "ghost");
  return pick(p, ix, role);
}

function pick(p: ProjectView, ix: Index, role: Map<string, Role>): Built {
  const nodes = [...role].filter(([id]) => ix.byId.has(id)).map(([id, r]) => ({ id, data: { fn: ix.byId.get(id)!, role: r } }));
  const edges = [...p.edges, ...p.flows].filter((e) => role.has(e.from) && role.has(e.to) && !(role.get(e.from) === "ghost" && role.get(e.to) === "ghost"));
  return { nodes, edges };
}

export function build(p: ProjectView, ix: Index, v: ViewSpec): Built {
  if (v.mode === "threads") return threadsView(p, ix);
  if (v.mode === "call") return callView(p, ix, v.focus, v.depth);
  return fileView(p, ix, v.file);
}

// ---------- 尺寸估算与布局 ----------

const W: Record<Role, number> = { focus: 320, normal: 300, thread: 300, spawner: 240, ghost: 230 };

const textLines = (s: string, perLine: number) => Math.max(1, Math.ceil([...s].reduce((n, ch) => n + (ch.charCodeAt(0) > 255 ? 1 : 0.55), 0) / perLine));

export function estimateSize(d: CardData): { width: number; height: number } {
  const width = W[d.role];
  if (d.role === "ghost") return { width, height: 58 + (d.fn.annotation ? 18 * textLines(d.fn.annotation.summary, 16) : 0) };
  const per = Math.floor((width - 24) / 13);
  let h = 78;
  const a = d.fn.annotation;
  if (a && (d.role === "thread" || d.role === "spawner")) h += 20 * textLines(a.summary, per);
  else if (a) {
    h += 20 * textLines(a.summary, per);
    for (const s of a.steps) h += 18 * textLines(s, per - 2);
    if (a.note) h += 18 * textLines(a.note, per);
  } else h += 36;
  if (d.syncs?.length) h += 22 + 16 * Math.min(d.syncs.length, 6);
  return { width, height: h };
}

const elk = new ELK();

export async function layout(
  built: Built,
  sizes: Map<string, { width: number; height: number }>,
): Promise<Map<string, { x: number; y: number }>> {
  const ids = new Set(built.nodes.map((n) => n.id));
  const graph = {
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "RIGHT",
      "elk.spacing.nodeNode": "36",
      "elk.layered.spacing.nodeNodeBetweenLayers": "90",
      "elk.layered.nodePlacement.strategy": "BRANDES_KOEPF",
      "elk.layered.crossingMinimization.strategy": "LAYER_SWEEP",
      "elk.separateConnectedComponents": "true",
      "elk.spacing.componentComponent": "60",
    },
    children: built.nodes.map((n) => ({ id: n.id, ...(sizes.get(n.id) ?? estimateSize(n.data)) })),
    // 共享对象/AI 数据流不参与分层，避免把图拉乱
    edges: built.edges
      .filter((e) => (e.kind === "call" || e.kind === "spawn") && e.from !== e.to && ids.has(e.from) && ids.has(e.to))
      .map((e, i) => ({ id: `e${i}`, sources: [e.from], targets: [e.to] })),
  };
  const res = await elk.layout(graph);
  return new Map((res.children ?? []).map((c) => [c.id, { x: c.x ?? 0, y: c.y ?? 0 }]));
}

// ---------- 边样式 ----------

const INK = "#111";
const RED = "#d62828";
const BLUE = "#1d4ed8";

/** 共享对象很多时只显示前两个，完整列表看卡片 */
const shortLabel = (l?: string) => {
  const parts = (l ?? "").split(", ").filter(Boolean);
  return parts.length > 2 ? `${parts.slice(0, 2).join(", ")} 等 ${parts.length} 个` : l;
};

export function toFlowEdges(edges: GEdge[]): Edge[] {
  const seen = new Set<string>();
  const out: Edge[] = [];
  for (const e of edges) {
    if (e.from === e.to) continue;
    const id = `${e.kind}|${e.from}|${e.to}`;
    if (seen.has(id)) continue;
    seen.add(id);
    const base: Edge = { id, source: e.from, target: e.to, type: "smoothstep" };
    switch (e.kind) {
      case "call":
        out.push({
          ...base,
          style: { stroke: e.inferred ? "#999" : INK, strokeWidth: 1, strokeDasharray: e.inferred ? "4 3" : undefined },
          markerEnd: { type: MarkerType.ArrowClosed, color: e.inferred ? "#999" : INK, width: 14, height: 14 },
          label: e.label,
        });
        break;
      case "spawn":
        out.push({
          ...base,
          style: { stroke: BLUE, strokeWidth: 2.2 },
          markerEnd: { type: MarkerType.ArrowClosed, color: BLUE, width: 14, height: 14 },
          label: "启动线程",
          labelStyle: { fill: BLUE, fontWeight: 700, fontSize: 10.5 },
          labelBgStyle: { fill: "#fff" },
        });
        break;
      case "shared":
        out.push({
          ...base,
          type: "default",
          style: { stroke: RED, strokeWidth: 1.2, strokeDasharray: "5 4" },
          label: shortLabel(e.label),
          labelStyle: { fill: RED, fontSize: 10.5, fontFamily: "var(--mono)" },
          labelBgStyle: { fill: "#fff" },
          zIndex: -1,
        });
        break;
      case "flow":
        out.push({
          ...base,
          type: "default",
          animated: true,
          style: { stroke: BLUE, strokeWidth: 1.4, strokeDasharray: "6 4" },
          markerEnd: { type: MarkerType.ArrowClosed, color: BLUE, width: 14, height: 14 },
          label: e.label,
          labelStyle: { fill: BLUE, fontSize: 10.5 },
          labelBgStyle: { fill: "#fff" },
        });
        break;
    }
  }
  return out;
}
