import {
  Background,
  BackgroundVariant,
  BaseEdge,
  Controls,
  EdgeLabelRenderer,
  Handle,
  MarkerType,
  Panel,
  Position,
  ReactFlow,
  ReactFlowProvider,
  getSmoothStepPath,
  useNodesInitialized,
  useNodesState,
  useReactFlow,
  type Edge,
  type EdgeProps,
  type Node,
  type NodeProps,
} from "@xyflow/react";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { api, shortName, type Fn, type ProjectView } from "./api";
import { ZONE_PREFIX, buildZones, layoutZones, zoneColor, zoneTitle, type Index, type Size, type VarNode, type ZEdge } from "./zones";

// ---------- 节点 ----------

type ZoneData = { mod: string; title: string; color: string; hidden: number; expanded: boolean; onToggle: (m: string) => void };
type CardData = { fn: Fn; color: string; detail: boolean };
type VarData = { v: VarNode };
type AnyNode = Node<ZoneData, "zone"> | Node<CardData, "card"> | Node<VarData, "var">;

const ZoneNode = memo(({ data }: NodeProps<Node<ZoneData, "zone">>) => (
  <div className="zone" style={{ background: data.color + "12", borderColor: data.color + "55" }}>
    <div className="zone-h">
      <span className="zone-t" style={{ background: data.color }}>{data.title}</span>
      <span className="zone-path">{data.mod === "." ? "" : data.mod}</span>
      {(data.hidden > 0 || data.expanded) && (
        <button className="zone-more" onClick={(e) => (e.stopPropagation(), data.onToggle(data.mod))}>
          {data.expanded ? "收起" : `+${data.hidden} 个函数`}
        </button>
      )}
    </div>
  </div>
));

const CardNode = memo(({ data, selected }: NodeProps<Node<CardData, "card">>) => {
  const { fn } = data;
  const a = fn.annotation;
  const isThread = fn.threadEntry || fn.name === "main";
  return (
    <div className={`zcard st-${fn.status} ${selected ? "selected" : ""} ${isThread ? "is-thread" : ""}`} style={isThread ? { borderLeftColor: data.color } : undefined}>
      <Handle id="l" type="target" position={Position.Left} />
      <Handle id="t" type="target" position={Position.Top} />
      <Handle id="b" type="source" position={Position.Bottom} />
      <div className="zcard-h">
        <span className="zcard-n">{shortName(fn)}</span>
        {fn.name === "main" ? <span className="ztag" style={{ color: data.color }}>主线程</span> : fn.threadEntry && <span className="ztag" style={{ color: data.color }}>{/Handler$/.test(fn.name) ? "中断" : "线程"}</span>}
        {fn.isLoop && <span className="ztag dim">循环</span>}
        {fn.status === "stale" && <span className="ztag red">待重读</span>}
      </div>
      {a ? (
        <>
          <div className="zcard-s">{a.summary}</div>
          {data.detail && a.steps.length > 0 && (
            <ol className="zcard-steps">
              {a.steps.map((s, i) => (
                <li key={i}>
                  <b>{i + 1}</b>
                  <span>{s}</span>
                </li>
              ))}
            </ol>
          )}
          {a.note && (data.detail ? <div className="zcard-w">⚠ {a.note}</div> : <div className="zcard-wi" title={a.note}>⚠ 有注意事项</div>)}
        </>
      ) : (
        <div className="zcard-empty">尚无白话说明</div>
      )}
      <Handle id="r" type="source" position={Position.Right} />
    </div>
  );
});

const VarNodeC = memo(({ data, selected }: NodeProps<Node<VarData, "var">>) => (
  <div className={`zvar ${selected ? "selected" : ""}`} title={`${data.v.ty} ${data.v.name}`}>
    <Handle id="t" type="target" position={Position.Top} />
    <span className="zvar-n">{data.v.name}</span>
    <span className="zvar-t">{data.v.ty}</span>
    <Handle id="b" type="source" position={Position.Bottom} />
  </div>
));

const nodeTypes = { zone: ZoneNode, card: CardNode, var: VarNodeC };

// ---------- 边 ----------

type RouteData = { kind: ZEdge["kind"]; label?: string; dim?: boolean; points?: { x: number; y: number }[] | null; active?: boolean; faded?: boolean; soft?: boolean };

const STYLE: Record<ZEdge["kind"], { stroke: string; width: number; dash?: string }> = {
  call: { stroke: "#111", width: 1.3 },
  spawn: { stroke: "#1d4ed8", width: 2.4 },
  write: { stroke: "#d62828", width: 1.5, dash: "6 4" },
  read: { stroke: "#d62828", width: 1.3, dash: "2 3" },
  flow: { stroke: "#1d4ed8", width: 1.5, dash: "7 4" },
};

function RouteEdge(p: EdgeProps<Edge<RouteData>>) {
  const d = p.data!;
  let path: string;
  let lx: number, ly: number;
  if (d.points && d.points.length >= 2) {
    const pts = d.points;
    path = `M${pts[0].x},${pts[0].y}` + pts.slice(1).map((q) => ` L${q.x},${q.y}`).join("");
    // 标签放在最长一段的中点
    let best = 0, bi = 0;
    for (let i = 0; i < pts.length - 1; i++) {
      const len = Math.abs(pts[i + 1].x - pts[i].x) + Math.abs(pts[i + 1].y - pts[i].y);
      if (len > best) (best = len), (bi = i);
    }
    lx = (pts[bi].x + pts[bi + 1].x) / 2;
    ly = (pts[bi].y + pts[bi + 1].y) / 2;
  } else {
    [path, lx, ly] = getSmoothStepPath({ sourceX: p.sourceX, sourceY: p.sourceY, targetX: p.targetX, targetY: p.targetY, sourcePosition: p.sourcePosition, targetPosition: p.targetPosition, borderRadius: 6 });
  }
  const s = STYLE[d.kind];
  const color = d.dim && d.kind === "call" ? "#9a9a9a" : s.stroke;
  return (
    <>
      <BaseEdge
        id={p.id}
        path={path}
        markerEnd={p.markerEnd}
        style={{ stroke: color, strokeWidth: d.active ? s.width + 1.2 : s.width, strokeDasharray: d.dim && d.kind === "call" ? "4 3" : s.dash, opacity: d.faded ? 0.1 : d.soft ? 0.35 : 1, transition: "opacity .15s" }}
      />
      {d.label && !d.faded && (
        <EdgeLabelRenderer>
          <div className={`zedge-l k-${d.kind}`} style={{ transform: `translate(-50%,-50%) translate(${lx}px,${ly}px)` }}>
            {d.label}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}

const edgeTypes = { route: RouteEdge };

// ---------- 尺寸估算 ----------

const lines = (s: string, per: number) => Math.max(1, Math.ceil([...s].reduce((n, ch) => n + (ch.charCodeAt(0) > 255 ? 1 : 0.55), 0) / per));
function estimateCard(f: Fn, detail: boolean): Size {
  let h = 42;
  const a = f.annotation;
  if (a) {
    h += 22 * lines(a.summary, 18) + 8;
    if (detail) for (const s of a.steps) h += 19 * lines(s, 17);
    if (a.note) h += detail ? 18 * lines(a.note, 19) + 14 : 22;
  } else h += 26;
  return { width: 290, height: h };
}

// ---------- 画布 ----------

interface Props {
  project: ProjectView;
  ix: Index;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onOpen: (id: string) => void;
}

const VIEW = "zones";

function Inner({ project, ix, selected, onSelect, onOpen }: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [detail, setDetail] = useState(false);
  const [nodes, setNodes, onNodesChange] = useNodesState<AnyNode>([]);
  const [baseEdges, setBaseEdges] = useState<Edge<RouteData>[]>([]);
  const [moved, setMoved] = useState<Set<string>>(new Set());
  const rf = useReactFlow<AnyNode>();
  const initialized = useNodesInitialized();
  const gen = useRef(0);
  const measured = useRef(-1);
  const fitted = useRef(false);
  const [saved, setSaved] = useState<Record<string, [number, number]>>(() => project.layout.views[VIEW] ?? {});

  const toggle = (m: string) =>
    setExpanded((s) => {
      const n = new Set(s);
      if (n.has(m)) n.delete(m);
      else n.add(m);
      return n;
    });

  const model = useMemo(() => ({ ...buildZones(project, ix, expanded), detail }), [project, ix, expanded, detail]);
  const modulesAll = useMemo(() => [...new Set(project.functions.map((f) => f.module))].sort(), [project]);
  const parentOf = useMemo(() => {
    const m = new Map<string, string>();
    for (const [mod, ids] of model.visible) for (const id of ids) m.set(id, ZONE_PREFIX + mod);
    return m;
  }, [model]);

  const apply = (lay: Awaited<ReturnType<typeof layoutZones>>, keepSaved: Record<string, [number, number]>) => {
    const ns: AnyNode[] = [];
    for (const mod of model.modules) {
      const id = ZONE_PREFIX + mod;
      const sz = lay.zoneSize.get(id) ?? { width: 220, height: 60 };
      const sp = keepSaved[id];
      ns.push({
        id,
        type: "zone",
        position: sp ? { x: sp[0], y: sp[1] } : lay.pos.get(id) ?? { x: 0, y: 0 },
        style: { width: sz.width, height: sz.height },
        data: { mod, title: zoneTitle(mod), color: zoneColor(mod, modulesAll), hidden: model.hidden.get(mod) ?? 0, expanded: expanded.has(mod), onToggle: toggle },
        zIndex: -1,
        selectable: false,
      } as AnyNode);
      for (const fid of model.visible.get(mod)!) {
        const f = ix.byId.get(fid)!;
        ns.push({ id: fid, type: "card", parentId: id, extent: "parent", position: lay.pos.get(fid) ?? { x: 20, y: 50 }, data: { fn: f, color: zoneColor(mod, modulesAll), detail }, selected: fid === selected } as AnyNode);
      }
    }
    for (const v of model.vars) {
      const sp = keepSaved[v.key];
      ns.push({ id: v.key, type: "var", position: sp ? { x: sp[0], y: sp[1] } : lay.pos.get(v.key) ?? { x: 0, y: 0 }, data: { v }, selected: v.key === selected } as AnyNode);
    }
    setNodes(ns);
    setMoved(new Set(Object.keys(keepSaved)));
    setBaseEdges(
      model.edges.map((e) => ({
        id: e.id,
        source: e.from,
        target: e.to,
        sourceHandle: "b",
        targetHandle: "t",
        type: "route",
        markerEnd: e.kind === "read" || e.kind === "write" || e.kind === "call" || e.kind === "spawn" || e.kind === "flow" ? { type: MarkerType.ArrowClosed, color: e.dim && e.kind === "call" ? "#9a9a9a" : STYLE[e.kind].stroke, width: 14, height: 14 } : undefined,
        data: { kind: e.kind, label: e.kind === "spawn" ? "启动线程" : e.label, dim: e.dim, points: lay.routes.get(e.id) ?? null },
        zIndex: e.kind === "spawn" ? 2 : 1,
      })),
    );
  };

  // 第一轮：估算尺寸
  useEffect(() => {
    let cancel = false;
    const g = ++gen.current;
    const sizes = new Map<string, Size>();
    for (const ids of model.visible.values()) for (const id of ids) sizes.set(id, estimateCard(ix.byId.get(id)!, detail));
    for (const v of model.vars) sizes.set(v.key, { width: Math.max(120, v.name.length * 8 + 40), height: 46 });
    layoutZones(model, sizes).then((lay) => {
      if (cancel) return;
      apply(lay, saved);
      measured.current = -g;
    });
    return () => {
      cancel = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [model]);

  // 第二轮：真实尺寸
  useEffect(() => {
    if (!initialized || measured.current !== -gen.current) return;
    const g = gen.current;
    measured.current = g;
    const sizes = new Map<string, Size>();
    for (const n of rf.getNodes()) if (n.type !== "zone" && n.measured?.width) sizes.set(n.id, { width: n.measured.width, height: n.measured.height ?? 100 });
    layoutZones(model, sizes).then((lay) => {
      if (gen.current !== g) return;
      apply(lay, saved);
      if (!fitted.current) {
        fitted.current = true;
        requestAnimationFrame(() => rf.fitView({ padding: 0.06, duration: 250, maxZoom: 1 }));
      }
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialized, nodes.length]);

  // 选中高亮：相关边加粗，其余变淡
  const edges = useMemo(() => {
    const touchedMoved = (id: string) => moved.has(id) || moved.has(parentOf.get(id) ?? "");
    const sel = selected;
    return baseEdges.map((e) => {
      const active = !!sel && (e.source === sel || e.target === sel);
      const rw = e.data!.kind === "read" || e.data!.kind === "write";
      return {
        ...e,
        data: { ...e.data!, points: touchedMoved(e.source) || touchedMoved(e.target) ? null : e.data!.points, active, faded: sel ? !active : false, soft: !sel && rw },
      };
    });
  }, [baseEdges, moved, parentOf, selected]);

  useEffect(() => {
    setNodes((ns) => ns.map((n) => (n.type === "zone" || n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected, setNodes]);

  const persist = (_: unknown, node: AnyNode) => {
    const top = node.parentId ?? node.id;
    const positions: Record<string, [number, number]> = { ...saved };
    for (const n of rf.getNodes()) if (!n.parentId) positions[n.id] = [Math.round(n.position.x), Math.round(n.position.y)];
    setSaved(positions);
    setMoved((m) => new Set([...m, top, node.id]));
    api.saveLayout(VIEW, positions).catch(console.error);
  };

  const reset = () => {
    setSaved({});
    api.saveLayout(VIEW, {}).catch(console.error);
    const sizes = new Map<string, Size>();
    for (const n of rf.getNodes()) if (n.type !== "zone" && n.measured?.width) sizes.set(n.id, { width: n.measured.width, height: n.measured.height ?? 100 });
    layoutZones(model, sizes).then((lay) => {
      apply(lay, {});
      requestAnimationFrame(() => rf.fitView({ padding: 0.06, duration: 250, maxZoom: 1 }));
    });
  };

  return (
    <ReactFlow
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(_, n) => n.type !== "zone" && onSelect(n.id)}
      onNodeDoubleClick={(_, n) => n.type === "card" && onOpen(n.id)}
      onPaneClick={() => onSelect(null)}
      onNodeDragStop={persist}
      nodesConnectable={false}
      edgesFocusable={false}
      elevateNodesOnSelect={false}
      minZoom={0.08}
      maxZoom={2}
    >
      <Background variant={BackgroundVariant.Dots} gap={24} size={1} color="#d8d8d4" />
      <Controls showInteractive={false} position="bottom-left" />
      <Panel position="bottom-right" className="legend">
        <div><i className="lg lg-call" />调用</div>
        <div><i className="lg lg-guess" />经过折叠的函数</div>
        <div><i className="lg lg-spawn" />启动线程</div>
        <div><i className="lg lg-write" />写变量 →</div>
        <div><i className="lg lg-read" />→ 读变量</div>
        <div><i className="lg lg-flow" />AI 推断数据流</div>
        <label className="lg-opt">
          <input type="checkbox" checked={detail} onChange={(e) => setDetail(e.target.checked)} /> 卡片显示步骤
        </label>
        <button className="btn-text" onClick={reset}>{Object.keys(saved).length ? "重置布局 ·已固定" : "重新布局"}</button>
      </Panel>
    </ReactFlow>
  );
}

export default function ZoneCanvas(p: Props) {
  return (
    <ReactFlowProvider>
      <Inner {...p} />
    </ReactFlowProvider>
  );
}
