import { MI } from "./menuIcons";
import { useSettings } from './settings';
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
  SelectionMode,
  useNodesInitialized,
  useNodesState,
  useReactFlow,
  type Edge,
  type EdgeProps,
  type Node,
  type NodeProps,
} from "@xyflow/react";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { api, shortName, type Answer, type ChangeKind, type Finding, type Fn, type OwnershipEntry, type ProjectView, type Sticky } from "./api";
import { OwnershipBadge } from "./Ownership";
import { answerStatus } from "./answers";
import { FindingBadge } from "./Findings";
import { varConflictInfo } from "./findingsModel";
import type { Index } from "./graph";
import { CARD_W, buildLanes, mergeFlowEdges, placeLanes, roundedPath, routeFlow, type LEdge, type Point, type RouteBox, type Size } from "./lanes";
import ContextMenu, { type MenuState } from "./ContextMenu";
import { activeRequest, type Request, type RequestPatch } from './requests';
import { AI_FLOW_TOOLTIP, AiBadge, SourceLegend } from "./SourceBadge";
import { CardStaleHints } from "./StaleHints";

// ---------- 节点 ----------

type HeadData = { title: string; sub: string; from?: string; color: string; root: string; hidden: number; expanded: boolean; onToggle: (r: string) => void };
/** 线程入口卡片自带列标题，拖动时标题跟着走 */
type CardData = { fn: Fn; color: string; entry: boolean; detail: boolean; via?: string[]; note?: string; answer?: Answer; ownership?: OwnershipEntry; head?: HeadData; change?: { kind: ChangeKind; reviewed: boolean }; calm?: boolean; flowCount?: number; requestCount?: number; specChanged?: boolean; findings?: Finding[] };
type StickyData = { s: Sticky; onChange: (s: Sticky | null) => void };
type DraftData = { request: Request; onEdit: () => void; onDelete: () => void };
type AnyNode = Node<CardData, "card"> | Node<StickyData, "sticky"> | Node<DraftData, 'draft'>;

const LaneHead = ({ data }: { data: HeadData }) => (
  <div className="lhead">
    <div className="lhead-t" style={{ color: data.color }}>
      {data.title}
      {(data.hidden > 0 || data.expanded) && (
        <button className="lhead-more nodrag" onClick={(e) => (e.stopPropagation(), data.onToggle(data.root))}>
          {data.expanded ? "收起" : `+${data.hidden}`}
        </button>
      )}
    </div>
    <div className="lhead-s">
      {data.sub}
      {data.from && <> · 由 {data.from} 开出</>}
    </div>
  </div>
);

/** 注意事项只取第一句，完整内容在悬停提示和右栏里 */
const firstClause = (s: string) => {
  const c = s.split(/[，。；;,]/)[0];
  return c.length > 24 ? c.slice(0, 24) + "…" : c;
};

const CardNode = memo(({ data, selected }: NodeProps<Node<CardData, "card">>) => {
  const { fn } = data;
  const a = fn.annotation;
  return (
    <>
    {data.head && <LaneHead data={data.head} />}
    <div className={`pcard st-${fn.status} ${selected ? "selected" : ""} ${data.entry ? "entry" : ""} ${data.change ? "chg-" + data.change.kind : ""} ${data.change ? data.change.reviewed ? "reviewed-card" : "unreviewed-card" : ""} ${data.calm ? "calm" : ""}`} style={data.entry ? { borderTopColor: data.color } : undefined}>
      <Handle id="plan-in" type="target" position={Position.Left} className="request-handle request-in" />
      <Handle id="plan-out" type="source" position={Position.Right} className="request-handle" />
      <Handle id="t" type="target" position={Position.Top} style={{ left: 40 }} />
      <Handle id="l" type="target" position={Position.Left} />
      <Handle id="tr" type="target" position={Position.Right} />
      <Handle id="sl" type="source" position={Position.Left} />
      <Handle id="r" type="source" position={Position.Right} />
      <Handle id="bl" type="source" position={Position.Bottom} style={{ left: 16 }} />
      <Handle id="b" type="source" position={Position.Bottom} />
      <div className="pcard-n">
        <OwnershipBadge fn={fn} entry={data.ownership} />
        {shortName(fn)}
        <FindingBadge findings={data.findings} />
        {!!data.flowCount && <span className="pcard-flow" title={`有 ${data.flowCount} 条 AI 登记的数据流（非解析事实），悬停或选中卡片查看`}>AI 数据流 {data.flowCount}</span>}
        {fn.isLoop && <span className="ptag">循环</span>}
        {fn.status === "stale" && <span className="ptag red">待重读</span>}
        {data.change && (
          <span className={`ptag chg ${data.change.reviewed ? "ok" : ""}`}>
            {data.change.kind === "added" ? "新增" : "修改"}
            {data.change.reviewed ? " · 已审" : " · 未审"}
          </span>
        )}
      </div>
      {!!data.requestCount && <div className="request-marks"><span className="request-tag">待改 {data.requestCount}</span>{data.specChanged && <span className="request-tag">规格已改</span>}</div>}
      {a ? <div className="pcard-s src-ai-block"><AiBadge />{a.summary}</div> : <div className="pcard-s empty">尚无白话说明</div>}
      {data.detail && a && a.steps.length > 0 && (
        <ol className="pcard-steps src-ai-block">
          {a.steps.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ol>
      )}
      {a?.note && (
        <div className="pcard-w" title={`AI 提醒（仅供参考）：${a.note}`}>
          <AiBadge /> ⚠ {firstClause(a.note)}
          {data.answer ? <span className="qb-mark" title={answerStatus(fn, data.answer)}>✓</span> : !!a.choices?.length && <span className="qb-mark">待回答</span>}
        </div>
      )}
      {data.note && <div className="pcard-note">✎ {data.note}</div>}
      {data.via && <div className="pcard-via">经 {data.via.join(" → ")}</div>}
      <CardStaleHints fn={fn} />
    </div>
    </>
  );
});

const StickyNode = memo(({ data }: NodeProps<Node<StickyData, "sticky">>) => {
  const [text, setText] = useState(data.s.text);
  useEffect(() => setText(data.s.text), [data.s.text]);
  return (
    <div className="sticky">
      <div className="sticky-h">
        <span>便签</span>
        <button className="nodrag" title="删除便签" onClick={() => data.onChange(null)}>
          ×
        </button>
      </div>
      <textarea
        className="nodrag nowheel"
        value={text}
        placeholder="写点什么…"
        onChange={(e) => setText(e.target.value)}
        onBlur={() => text !== data.s.text && data.onChange({ ...data.s, text })}
      />
    </div>
  );
});

const DraftNode = memo(({ data }: NodeProps<Node<DraftData, 'draft'>>) => <div className="request-draft">
  <Handle id="plan-in" type="target" position={Position.Left} className="request-handle request-in" />
  <Handle id="plan-out" type="source" position={Position.Right} className="request-handle" />
  <div className="request-tag">{data.request.kind === 'new_thread' ? '线程草稿' : '函数草稿'} · {data.request.status === 'draft' ? '待发送' : '已发送'}</div>
  <strong>{data.request.name || '由 AI 命名'}</strong><p>{data.request.text}</p>
  <div className="request-actions"><button className="nodrag" onClick={data.onEdit}>编辑</button><button className="nodrag" onClick={data.onDelete}>删除</button></div>
</div>);
const nodeTypes = { card: CardNode, sticky: StickyNode, draft: DraftNode };

// ---------- 边：只走横竖 ----------

type OData = { kind: LEdge["kind"]; label?: string; count?: number; title?: string; boot?: boolean; lane?: number; active?: boolean; faded?: boolean; boxes?: RouteBox[]; channel?: number; sourceSide?: number; targetSide?: number; labelAt?: Point; dragging?: boolean; bus?: number };

const COLOR = { tree: "#3f3b35", spawn: "#047857", flow: "#7a6d8a" };

function OrthoEdge(p: EdgeProps<Edge<OData>>) {
  const d = p.data!;
  const { sourceX: sx, sourceY: sy, targetX: tx, targetY: ty } = p;
  let path: string, lx: number, ly: number;
  if (d.kind === "flow") {
    path = roundedPath(routeFlow({ x: sx, y: sy }, { x: tx, y: ty }, d.boxes ?? [], d.channel ?? (sx + tx) / 2, d.sourceSide ?? 1, d.targetSide ?? -1, (d.lane ?? 0) * 2));
    lx = d.labelAt?.x ?? (sx + tx) / 2;
    ly = d.labelAt?.y ?? (sy + ty) / 2;
  } else if (d.kind === "tree") {
    path = roundedPath([{ x: sx, y: sy }, { x: sx, y: ty }, { x: tx, y: ty }]);
    lx = sx;
    ly = (sy + ty) / 2;
  } else if (d.boot) {
    const my = sy + 26;
    path = roundedPath([{ x: sx, y: sy }, { x: sx, y: my }, { x: tx, y: my }, { x: tx, y: ty }]);
    lx = (sx + tx) / 2;
    ly = my;
  } else if (d.bus !== undefined) {
    // 开线程线：中间隔着别的卡片时，从卡片上方的总线绕过去（多条线共用同一段总线）
    const ax = sx + 14, bx = tx - 16;
    path = roundedPath([{ x: sx, y: sy }, { x: ax, y: sy }, { x: ax, y: d.bus }, { x: bx, y: d.bus }, { x: bx, y: ty }, { x: tx, y: ty }]);
    lx = (bx + tx) / 2 - 30;
    ly = d.bus - 10;
  } else if (Math.abs(sy - ty) < 4) {
    path = `M${sx},${sy} H${tx}`;
    lx = (sx + tx) / 2;
    ly = sy - 11;
  } else {
    // 在源卡片右侧的空隙里拐弯；同一列出发的多条线错开一点
    const mx = tx > sx ? Math.min(sx + 22 + (d.lane ?? 0) * 14, tx - 60) : sx + 30;
    path = roundedPath([{ x: sx, y: sy }, { x: mx, y: sy }, { x: mx, y: ty }, { x: tx, y: ty }]);
    // 标签放在进入目标卡片前的那段横线上方
    lx = (mx + tx) / 2;
    ly = ty - 11;
  }
  const c = COLOR[d.kind];
  return (
    <>
      <g>
      {d.title && <title>{d.title}</title>}
      <BaseEdge
        id={p.id}
        path={path}
        markerEnd={p.markerEnd}
        style={{
          stroke: c,
          strokeWidth: (d.kind === "spawn" ? 2 : d.kind === "flow" ? 1.6 : 1.4) + (d.active ? 1 : 0),
          strokeDasharray: d.kind === "flow" ? "2 4" : undefined,
          strokeLinecap: d.kind === "flow" ? "round" : undefined,
          opacity: d.faded ? 0.12 : 1,
          transition: "opacity .15s",
        }}
      />
      </g>
      {d.label && !d.faded && !d.dragging && (
        <EdgeLabelRenderer>
          <div className={`pedge-l nodrag nopan k-${d.kind}`} title={d.title} style={{ transform: `translate(-50%,-50%) translate(${lx}px,${ly}px)` }}>
            {d.kind === "flow" && <span className="pedge-ai">AI：</span>}
            <span className="pedge-text">{d.label}</span>
            {!!d.count && d.count > 1 && <span className="pedge-count">等 {d.count} 条</span>}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}

const edgeTypes = { ortho: OrthoEdge };

// ---------- 尺寸估算（第一轮用，第二轮换成实测） ----------

const textLines = (s: string, per: number) => Math.max(1, Math.ceil([...s].reduce((n, ch) => n + (ch.charCodeAt(0) > 255 ? 1 : 0.55), 0) / per));
function estimate(f: Fn, detail: boolean, note?: string, via?: string[]): Size {
  const a = f.annotation;
  let h = 36 + 22 * textLines(a?.summary ?? "尚无白话说明", 17);
  if (a?.note) h += detail ? 18 * textLines(a.note, 20) + 6 : 22;
  if (detail && a) for (const s of a.steps) h += 20 * textLines(s, 18);
  if (note) h += 20 * textLines(note, 18) + 10;
  if (via) h += 20;
  if (f.suspect?.length || f.indirect?.length) h += 22;
  return { width: CARD_W, height: h };
}

// ---------- 画布 ----------

interface Props {
  requests: Request[];
  onEditRequest: (seed: Partial<Request> & Pick<Request, 'kind'>) => void;
  onPatchRequests: (patches: RequestPatch[]) => void;
  answers?: Record<string, Answer>;
  onOpenFile?: (rel: string, line: number) => void;
  project: ProjectView;
  ix: Index;
  selected: string | null;
  notes: Record<string, string>;
  stickies: Sticky[];
  ownership?: Record<string, OwnershipEntry>;
  onStickies: (s: Sticky[]) => void;
  /** git 审阅中：改动过的函数 */
  changed?: Map<string, { kind: ChangeKind; reviewed: boolean }>;
  onSelect: (id: string | null) => void;
  onPaneClick?: () => void;
  onOpen: (id: string) => void;
}

const VIEW = "lanes";

function Inner({ project, ix, selected, notes, stickies, ownership, changed, onStickies, onSelect, onPaneClick, onOpen, onOpenFile, answers, requests, onEditRequest, onPatchRequests }: Props) {
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [panning, setPanning] = useState(false);
  const [rightPressed, setRightPressed] = useState(false);
  const rightDown = useRef<{ x: number; y: number; id: string | null; moved: boolean } | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const settings = useSettings();
  const perRow = settings['canvas.lanesPerRow'];
  const [detail, setDetail] = useState(settings['canvas.detail']);
  useEffect(() => setDetail(settings['canvas.detail']), [settings['canvas.detail']]);
  const [showVars, setShowVars] = useState(false);
  const [edgeMode, setEdgeMode] = useState<"simple" | "all">(() => {
    try { return localStorage.getItem("vibec.canvas.edgeMode") === "all" ? "all" : "simple"; }
    catch { return "simple"; }
  });
  const [hovered, setHovered] = useState<string | null>(null);
  useEffect(() => {
    try { localStorage.setItem("vibec.canvas.edgeMode", edgeMode); } catch { /* 存储不可用时本次会话仍可切换。 */ }
  }, [edgeMode]);
  const [nodes, setNodes, onNodesChange] = useNodesState<AnyNode>([]);
  const rf = useReactFlow<AnyNode>();
  const clearSelection = () => { setNodes(ns => ns.map(n => n.selected ? { ...n, selected: false } : n)); onSelect(null); onPaneClick?.(); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !(e.target as HTMLElement).closest("input, textarea, [contenteditable=true]")) clearSelection();
    };
    const stop = () => { rightDown.current = null; setPanning(false); setRightPressed(false); };
    window.addEventListener("keydown", key); window.addEventListener("pointerup", stop); window.addEventListener("pointercancel", stop); window.addEventListener("blur", stop);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("pointerup", stop); window.removeEventListener("pointercancel", stop); window.removeEventListener("blur", stop); };
  }, [onSelect, onPaneClick, setNodes]);
  const initialized = useNodesInitialized();
  const [saved, setSaved] = useState<Record<string, [number, number]>>(() => project.layout.views[VIEW] ?? {});
  const measured = useRef<Map<string, Size>>(new Map());
  const fitted = useRef(false);
  const [pass, setPass] = useState(0);

  const toggle = (r: string) =>
    setExpanded((s) => {
      const n = new Set(s);
      if (n.has(r)) n.delete(r);
      else n.add(r);
      return n;
    });

  // 编辑器定位的目标也要展开，保证折叠卡片能被选中并移入视野。
  const pinned = useMemo(() => new Set([...Object.keys(notes), ...(changed?.keys() ?? []), ...requests.filter(activeRequest).flatMap(r => [r.target, r.to, r.parent].filter((id): id is string => !!id)), ...(selected ? [selected] : [])]), [notes, changed, selected, requests]);
  const model = useMemo(() => buildLanes(project, ix, expanded, pinned, settings['canvas.cardsPerLane']), [project, ix, expanded, pinned, settings['canvas.cardsPerLane']]);
  const flowCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const e of model.edges) if (e.kind === "flow") {
      counts.set(e.from, (counts.get(e.from) ?? 0) + 1);
      counts.set(e.to, (counts.get(e.to) ?? 0) + 1);
    }
    return counts;
  }, [model]);
  const findingsByFn = useMemo(() => {
    const map = new Map<string, Finding[]>();
    for (const f of project.findings ?? []) {
      if (!f.function) continue;
      const list = map.get(f.function);
      if (list) list.push(f);
      else map.set(f.function, [f]);
    }
    return map;
  }, [project.findings]);
  const viaOf = (id: string) => model.lanes[model.laneOf.get(id) ?? -1]?.via.get(id);

  const stickyChange = (id: string) => (s: Sticky | null) => onStickies(s ? stickies.map((x) => (x.id === id ? s : x)) : stickies.filter((x) => x.id !== id));

  // 结构或尺寸变化 → 重新排
  useEffect(() => {
    const size = (id: string) => measured.current.get(id) ?? estimate(ix.byId.get(id)!, detail, notes[id], viaOf(id));
    const lay = placeLanes(model, size, perRow);
    const ns: AnyNode[] = [];
    for (const l of model.lanes)
      for (const id of l.visible) {
        const sp = saved[id];
        ns.push({
          id,
          type: "card",
          zIndex: 2,
          position: sp ? { x: sp[0], y: sp[1] } : lay.pos.get(id)!,
          data: {
            fn: ix.byId.get(id)!,
            requestCount: requests.filter(r => activeRequest(r) && (r.target === id || r.parent === id || r.to === id)).length,
            specChanged: requests.some(r => activeRequest(r) && r.kind === 'spec' && r.target === id),
            color: l.color,
            entry: id === l.root,
            detail,
            via: l.via.get(id),
            note: notes[id],
            answer: answers?.[id],
            ownership: ownership?.[id],
            change: changed?.get(id),
            calm: !!changed && !changed.has(id),
            flowCount: flowCounts.get(id),
            findings: findingsByFn.get(id),
            head:
              id === l.root && id !== model.boot
                ? { title: l.title, sub: l.sub, from: l.from && l.from !== model.boot ? shortName(ix.byId.get(l.from)!) : undefined, color: l.color, root: l.root, hidden: l.hidden, expanded: expanded.has(l.root), onToggle: toggle }
                : undefined,
          },
          selected: id === selected,
        } as AnyNode);
      }
    // 不属于现有线程的定位目标临时展示在右侧，切换选择后随之收起。
    if (selected && ix.byId.has(selected) && !ix.byId.get(selected)!.library && !ns.some(n => n.id === selected)) {
      const x = Math.max(0, ...ns.map(n => n.position.x)) + CARD_W + 100;
      ns.push({ id: selected, type: "card", zIndex: 2, position: { x, y: 80 }, selected: true, data: { fn: ix.byId.get(selected)!, color: "#777", entry: false, detail, note: notes[selected], answer: answers?.[selected], ownership: ownership?.[selected], change: changed?.get(selected), findings: findingsByFn.get(selected), requestCount: requests.filter(r => activeRequest(r) && (r.target === selected || r.parent === selected || r.to === selected)).length, specChanged: requests.some(r => activeRequest(r) && r.kind === 'spec' && r.target === selected) } });
    }
    for (const id of pinned) {
      const fn = ix.byId.get(id);
      if (!fn || fn.library || ns.some(n => n.id === id)) continue;
      const x = Math.max(0, ...ns.map(n => n.position.x)) + CARD_W + 60;
      ns.push({ id, type: 'card', zIndex: 2, position: saved[id] ? { x: saved[id][0], y: saved[id][1] } : { x, y: 80 }, data: { fn, color: '#777', entry: false, detail, note: notes[id], answer: answers?.[id], ownership: ownership?.[id], findings: findingsByFn.get(id), requestCount: requests.filter(r => activeRequest(r) && (r.target === id || r.parent === id || r.to === id)).length, specChanged: requests.some(r => activeRequest(r) && r.kind === 'spec' && r.target === id) } });
    }
    for (const s of stickies) ns.push({ id: "sticky:" + s.id, type: "sticky", position: { x: s.x, y: s.y }, data: { s, onChange: stickyChange(s.id) }, dragHandle: ".sticky-h" } as AnyNode);
    for (const r of requests.filter(r => activeRequest(r) && (r.kind === 'new_fn' || r.kind === 'new_thread'))) {
      const parent = ns.find(n => n.id === (r.parent || r.lane));
      ns.push({ id: r.id, type: 'draft', zIndex: 3, position: { x: r.x ?? parent?.position.x ?? 80, y: r.y ?? (parent ? parent.position.y + 180 : 80) }, selected: r.id === selected,
        data: { request: r, onEdit: () => onEditRequest(r), onDelete: () => onPatchRequests([{ id: r.id, status: 'dropped' }]) } });
    }
    setNodes(previous => {
      const selection = new Map(previous.map(n => [n.id, n.selected]));
      return ns.map(n => ({ ...n, selected: selection.get(n.id) ?? n.selected }));
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [model, detail, notes, stickies, saved, pass, changed, answers, ownership, perRow, requests, findingsByFn]);

  // 第一次渲染完拿到真实尺寸，再排一次
  useEffect(() => {
    if (!initialized) return;
    let changed = false;
    for (const n of rf.getNodes())
      if (n.type === "card" && n.measured?.height) {
        const old = measured.current.get(n.id);
        if (!old || Math.abs(old.height - n.measured.height) > 2) {
          measured.current.set(n.id, { width: n.measured.width ?? CARD_W, height: n.measured.height });
          changed = true;
        }
      }
    if (changed) setPass((x) => x + 1);
    else if (!fitted.current) {
      fitted.current = true;
      requestAnimationFrame(() => rf.fitView({ padding: 0.08, duration: 250, maxZoom: 1, nodes: firstRow() }));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialized, nodes]);

  // 切换“显示步骤”后尺寸作废
  useEffect(() => {
    measured.current.clear();
  }, [detail, notes]);

  const edges = useMemo<Edge<OData>[]>(() => {
    const selection = new Set(nodes.filter(n => n.selected && n.type === "card").map(n => n.id));
    if (selected) selection.add(selected);
    const focused = (id: string) => selection.has(id) || id === hovered;
    const nonBoot = model.lanes.filter(l => l.root !== model.boot).map(l => l.root);
    const rowOf = (id: string) => {
      if (id === model.boot) return 0;
      const i = nonBoot.indexOf(model.lanes[model.laneOf.get(id) ?? -1]?.root);
      return i < 0 ? 0 : Math.floor(i / perRow);
    };
    const rects = new Map<string, RouteBox>();
    for (const n of nodes) if (n.type === "card") {
      const head = n.data.head ? 50 : 0;
      const size = n.measured ?? measured.current.get(n.id) ?? estimate(n.data.fn, detail, n.data.note, n.data.via);
      rects.set(n.id, { x: n.position.x, y: n.position.y + head, width: size.width ?? CARD_W, height: (size.height ?? 100) - head });
    }
    const boxes = nodes.filter(n => n.type === "card").map(n => {
      const rect = rects.get(n.id)!;
      return { ...rect, y: n.position.y, height: rect.height + rect.y - n.position.y };
    });
    const laneBounds = model.lanes.map(l => {
      const rs = l.visible.map(id => rects.get(id)).filter((r): r is RouteBox => !!r);
      return { left: Math.min(...rs.map(r => r.x)), right: Math.max(...rs.map(r => r.x + r.width)) };
    });
    const sourceEdges = edgeMode === "all" ? mergeFlowEdges(model.edges, model.laneOf) : model.edges;
    const flowTrackCount = sourceEdges.filter(e => e.kind === "flow").length;
    const channels = new Map<string, number>();
    const labels: RouteBox[] = [];
    const dragging = nodes.some(n => n.dragging);
    const overlaps = (a: RouteBox, b: RouteBox) => a.x < b.x + b.width + 6 && a.x + a.width + 6 > b.x && a.y < b.y + b.height + 4 && a.y + a.height + 4 > b.y;
    return sourceEdges.map(group => {
      const members = group.members ?? [group];
      // 聚焦非代表卡片时，合并线切换到该真实端点，明细仍保留整个分组。
      const e = members.find(e => focused(e.from) || focused(e.to)) ?? group;
      const active = members.some(e => focused(e.from) || focused(e.to));
      const selectedEnd = members.some(e => selection.has(e.from) || selection.has(e.to));
      const far = e.kind !== "tree" && rowOf(e.from) !== rowOf(e.to);
      const hidden = far && !selectedEnd || e.kind === "flow" && edgeMode === "simple" && !active;
      let channel: number | undefined, labelAt: Point | undefined;
      let sourceSide = 1, targetSide = -1, lane = 0;
      const sr = rects.get(e.from), tr = rects.get(e.to);
      if (e.kind === "flow" && sr && tr) {
        sourceSide = tr.x + tr.width / 2 >= sr.x + sr.width / 2 ? 1 : -1;
        targetSide = -sourceSide;
        const li = model.laneOf.get(e.from)!, ti = model.laneOf.get(e.to)!;
        const bounds = laneBounds[li];
        const neighbor = laneBounds.map((b, i) => ({ ...b, i }))
          .filter(b => b.i !== li && model.lanes[b.i].root !== model.boot && rowOf(model.lanes[b.i].root) === rowOf(e.from))
          .filter(b => sourceSide > 0 ? b.left > bounds.left : b.left < bounds.left)
          .sort((a, b) => Math.abs(a.left - bounds.left) - Math.abs(b.left - bounds.left))[0];
        const left = sourceSide > 0 ? bounds.right : neighbor?.right ?? bounds.left - 150;
        const right = sourceSide > 0 ? neighbor?.left ?? bounds.right + 150 : bounds.left;
        const key = `${Math.min(li, neighbor?.i ?? ti)}|${Math.max(li, neighbor?.i ?? ti)}`;
        lane = channels.get(key) ?? 0;
        if (!hidden) channels.set(key, lane + 1);
        // 交替向通道两侧分配轨道，始终留出卡片边距。
        const step = Math.min(14, Math.max(0, right - left - 44) / (flowTrackCount + 1));
        const shift = (lane % 2 ? -1 : 1) * Math.ceil(lane / 2) * step;
        channel = (left + right) / 2 + shift;
        const start = { x: sourceSide > 0 ? sr.x + sr.width : sr.x, y: sr.y + sr.height / 2 };
        const end = { x: targetSide > 0 ? tr.x + tr.width : tr.x, y: tr.y + tr.height / 2 };
        if (!hidden && !dragging) {
          const points = routeFlow(start, end, boxes, channel, sourceSide, targetSide, lane * 2);
          const candidates = points.slice(1).map((p, i) => ({ x: (p.x + points[i].x) / 2, y: (p.y + points[i].y) / 2 - (p.y === points[i].y ? 12 : 0) }));
          // 标签在可见线段附近寻找空位，并与已经放好的标签保持间距。
          const preferred = { x: channel, y: (start.y + end.y) / 2 };
          candidates.unshift(preferred);
          for (let step = 1; step <= boxes.length * 4 + 8; step++) {
            candidates.push({ x: channel, y: preferred.y - step * 26 }, { x: channel, y: preferred.y + step * 26 });
          }
          const point = candidates.find(p => {
            const r = { x: p.x - 78, y: p.y - 11, width: 156, height: 22 };
            return ![...boxes, ...labels].some(b => overlaps(r, b));
          });
          if (point) { labelAt = point; labels.push({ x: point.x - 78, y: point.y - 11, width: 156, height: 22 }); }
        }
      }
      let bus: number | undefined;
      if (e.kind === "spawn" && !e.boot && sr && tr && !hidden) {
        const sx = sr.x + sr.width, tx = tr.x, y0 = Math.min(sr.y + sr.height / 2, tr.y + tr.height / 2), y1 = Math.max(sr.y + sr.height / 2, tr.y + tr.height / 2);
        const blocked = [...rects].some(([id, b]) => id !== e.from && id !== e.to && b.x < Math.max(sx, tx) && b.x + b.width > Math.min(sx, tx) && b.y - 4 < y1 && b.y + b.height + 4 > y0);
        if (blocked || tx < sx) bus = Math.min(...boxes.filter(b => b.x + b.width > Math.min(sr.x, tr.x) && b.x < Math.max(sr.x + sr.width, tr.x + tr.width) && b.y < Math.max(sr.y, tr.y) + 60).map(b => b.y), sr.y - 50, tr.y - 50) - 14;
      }
      const [sh, th] = e.kind === "tree" ? ["bl", "l"] : e.boot ? ["b", "t"] : e.kind === "flow" ? [sourceSide > 0 ? "r" : "sl", targetSide > 0 ? "tr" : "l"] : ["r", "l"];
      const title = e.kind === "flow" ? `${AI_FLOW_TOOLTIP}\n` + members.map((m, i) => `${i + 1}. ${shortName(ix.byId.get(m.from)!)} → ${shortName(ix.byId.get(m.to)!)}：${m.title || m.label || "数据流"}`).join("\n") : e.title;
      return {
        id: group.id, source: e.from, target: e.to, sourceHandle: sh, targetHandle: th, type: "ortho",
        markerEnd: { type: MarkerType.ArrowClosed, color: COLOR[e.kind], width: 14, height: 14 },
        data: { kind: e.kind, label: e.kind === "flow" ? labelAt ? members[0].label || "数据流" : undefined : group.label, count: members.length, title, boot: e.boot, lane, active, faded: selection.size > 0 && !active, boxes, channel, sourceSide, targetSide, labelAt, dragging, bus },
        zIndex: e.kind === "tree" ? 0 : 1, hidden,
      };
    });
  }, [model, selected, hovered, edgeMode, perRow, nodes, detail, ix]);

  useEffect(() => {
    setNodes((ns) => ns.map((n) => (n.type !== "card" || n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected, setNodes]);

  // 从别处（Git 面板、侧栏）选中的卡片不在视野里：平移过去
  useEffect(() => {
    if (!selected) return;
    if (nodes.some(n => n.dragging)) return;
    const n = rf.getNode(selected);
    const el = document.querySelector(".react-flow")?.getBoundingClientRect();
    if (!n || !el || (n.type !== "card" && n.type !== 'draft')) return;
    const { x, y, zoom } = rf.getViewport();
    const w = n.measured?.width ?? CARD_W, h = n.measured?.height ?? 100;
    const sx = n.position.x * zoom + x, sy = n.position.y * zoom + y;
    const inside = sx >= 0 && sy >= 0 && sx + w * zoom <= el.width && sy + h * zoom <= el.height;
    if (!inside) rf.setCenter(n.position.x + w / 2, n.position.y + h / 2, { zoom: Math.max(zoom, 0.8), duration: 350 });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, nodes, initialized]);

  // 固定拖动起点和集合，以总位移更新，避免祖先与后代重复移动。
  const drag = useRef<{ anchor: string; origins: Map<string, Point>; moving: Set<string> } | null>(null);
  const startDrag = (event: { altKey?: boolean }, node: AnyNode, moved: AnyNode[], singleNode = true) => {
    const native = moved.length ? moved : [node];
    const moving = new Set(event.altKey && singleNode ? [node.id] : native.map(n => n.id));
    if (!event.altKey) {
      const children = new Map<string, string[]>();
      for (const e of model.edges) if (e.kind === "tree" && model.laneOf.get(e.from) === model.laneOf.get(e.to)) {
        const ids = children.get(e.from) ?? [];
        ids.push(e.to);
        children.set(e.from, ids);
      }
      const queue = [...moving];
      for (let i = 0; i < queue.length; i++) for (const id of children.get(queue[i]) ?? []) {
        if (!moving.has(id)) { moving.add(id); queue.push(id); }
      }
    }
    const nativeIds = new Set(native.map(n => n.id));
    const origins = new Map(rf.getNodes().filter(n => moving.has(n.id) || nativeIds.has(n.id)).map(n => [n.id, { ...n.position }]));
    drag.current = { anchor: node.id, origins, moving };
  };

  const dragNodes = (node: AnyNode, current: AnyNode[]) => {
    const session = drag.current;
    if (!session) return current;
    const anchor = current.find(n => n.id === session.anchor) ?? node;
    const origin = session.origins.get(session.anchor)!;
    const dx = anchor.position.x - origin.x, dy = anchor.position.y - origin.y;
    return rf.getNodes().map(n => {
      const start = session.origins.get(n.id);
      if (!start) return n;
      const moving = session.moving.has(n.id);
      return { ...n, position: { x: start.x + (moving ? dx : 0), y: start.y + (moving ? dy : 0) }, dragging: moving && !!anchor.dragging };
    });
  };

  const updateDrag = (_: unknown, node: AnyNode, moved: AnyNode[]) => setNodes(dragNodes(node, moved));

  const persist = (_: unknown, node: AnyNode, moved: AnyNode[]) => {
    const all = moved?.length ? moved : [node];
    const stickyNodes = new Map(all.filter(n => n.type === "sticky").map(n => [n.id.slice(7), n]));
    if (stickyNodes.size) onStickies(stickies.map(s => {
      const n = stickyNodes.get(s.id);
      return n ? { ...s, x: Math.round(n.position.x), y: Math.round(n.position.y) } : s;
    }));
    const positions = { ...saved };
    for (const n of all) if (n.type === "card") positions[n.id] = [Math.round(n.position.x), Math.round(n.position.y)];
    if (all.some(n => n.type === "card")) { setSaved(positions); api.saveLayout(VIEW, positions).catch(console.error); }
  };

  const stopDrag = (event: unknown, node: AnyNode, moved: AnyNode[]) => {
    const session = drag.current;
    // 拖动选框会同时触发节点和选框回调，同一次拖动只保存一次。
    if (!session) return;
    const all = dragNodes(node, moved).map(n => session.origins.has(n.id) ? { ...n, dragging: false } : n);
    setNodes(all);
    const movedNodes = all.filter(n => session.moving.has(n.id));
    persist(event, node, movedNodes);
    persistDrafts(movedNodes);
    drag.current = null;
  };

  // 初次只铺满第一行（线程很多时整张图太小看不清）
  const firstRow = () => {
    const lanes = model.lanes.filter((l) => l.root !== model.boot).slice(0, perRow);
    return [...(model.boot ? [model.boot] : []), ...lanes.flatMap((l) => l.visible)].map((id) => ({ id }));
  };

  const reset = () => {
    setSaved({});
    api.saveLayout(VIEW, {}).catch(console.error);
    requestAnimationFrame(() => rf.fitView({ padding: 0.08, duration: 250, maxZoom: 1, nodes: firstRow() }));
  };

  const addStickyAt = (point?: { x: number; y: number }) => {
    const el = document.querySelector(".exm-canvas")?.getBoundingClientRect();
    const c = rf.screenToFlowPosition(point ?? { x: (el?.left ?? 0) + (el?.width ?? 800) / 2 - 100, y: (el?.top ?? 0) + 80 });
    onStickies([...stickies, { id: crypto.randomUUID(), x: Math.round(c.x), y: Math.round(c.y), text: "" }]);
  };

  const newDraft = (kind: 'new_fn' | 'new_thread', point: { x: number; y: number }, parent?: AnyNode) => {
    const c = parent ? { x: parent.position.x, y: parent.position.y + (parent.measured?.height ?? 140) + 50 } : rf.screenToFlowPosition(point);
    const lane = parent ? model.lanes[model.laneOf.get(parent.id) ?? -1]?.root : undefined;
    onEditRequest({ kind, parent: parent?.id, lane, x: Math.round(c.x), y: Math.round(c.y) });
  };
  const persistDrafts = (moved: AnyNode[]) => {
    const patches = moved.filter(n => n.type === 'draft').map(n => ({ id: n.id, x: Math.round(n.position.x), y: Math.round(n.position.y) }));
    if (patches.length) onPatchRequests(patches);
  };
  const planEdges: Edge[] = requests.filter(activeRequest).flatMap(r => {
    const source = r.kind === 'link' ? r.target : (r.kind === 'new_fn' || r.kind === 'new_thread') ? r.parent : null;
    const target = r.kind === 'link' ? r.to : r.id;
    if (!source || !target || !nodes.some(n => n.id === source) || !nodes.some(n => n.id === target)) return [];
    return [{ id: `plan:${r.id}`, source, target, sourceHandle: 'plan-out', targetHandle: 'plan-in', type: 'smoothstep', label: r.kind === 'link' ? `计划 · ${r.linkKind === 'notify' ? '通知或传数据' : '调用'}` : '计划', style: { stroke: '#7c3aed', strokeWidth: 2, strokeDasharray: '7 5' }, labelStyle: { fill: '#7c3aed', fontSize: 12 }, markerEnd: { type: MarkerType.ArrowClosed, color: '#7c3aed' } }];
  });

  const cols = model.lanes.map((l) => (l.root === model.boot ? "main" : l.title));

  return (
    <div className={`exm-canvas ${panning ? "exm-panning" : ""}`} onContextMenu={e => e.preventDefault()}
      onPointerDownCapture={e => {
        if (e.button !== 2 || (e.target as HTMLElement).closest(".cm, .react-flow__panel, textarea, input, button")) return;
        setMenu(null);
        // React Flow 给可拖节点加 nopan；右键期间释放节点平移拦截。
        setRightPressed(true);
        rightDown.current = { x: e.clientX, y: e.clientY, id: (e.target as HTMLElement).closest(".react-flow__node")?.getAttribute("data-id") ?? null, moved: false };
      }}
      onPointerMoveCapture={e => {
        const down = rightDown.current;
        if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) >= 4) { down.moved = true; setPanning(true); }
      }}
      onPointerUpCapture={e => {
        const down = rightDown.current;
        rightDown.current = null; setPanning(false); setRightPressed(false);
        if (e.button !== 2 || !down || down.moved || Math.hypot(e.clientX - down.x, e.clientY - down.y) >= 4) return;
        const n = down.id ? rf.getNode(down.id) : null;
        if (n?.type === "card") {
          const f = n.data.fn;
          setMenu({ x: e.clientX, y: e.clientY, items: [
            { label: '提问…', icon: MI.ask, onClick: () => onEditRequest({ kind: 'question', target: f.id }) },
            { label: "改这个函数…", icon: MI.edit, onClick: () => onEditRequest({ kind: 'modify', target: f.id }) },
            { label: "在下面新增调用的函数…", icon: MI.addChild, onClick: () => newDraft('new_fn', { x: e.clientX, y: e.clientY }, n) }, "-",
            { label: "打开源码", icon: MI.code, disabled: !onOpenFile, onClick: () => onOpenFile?.(f.file, f.line) },
            { label: "看逻辑", icon: MI.logic, onClick: () => onOpen(n.id) },
          ] });
        } else if (n?.type === 'draft') setMenu({ x: e.clientX, y: e.clientY, items: [
          { label: '编辑草稿…', icon: MI.edit, onClick: () => onEditRequest(n.data.request) },
          { label: '在下面新增调用的函数…', icon: MI.addChild, onClick: () => newDraft('new_fn', { x: e.clientX, y: e.clientY }, n) },
          "-", { label: '删除草稿', icon: MI.trash, onClick: () => onPatchRequests([{ id: n.id, status: 'dropped' }]) },
        ] });
        else if (!n) setMenu({ x: e.clientX, y: e.clientY, items: [
          { label: '提问…', icon: MI.ask, onClick: () => onEditRequest({ kind: 'question' }) },
          { label: '新增函数草稿…', icon: MI.plus, onClick: () => newDraft('new_fn', { x: e.clientX, y: e.clientY }) },
          { label: '新增线程草稿…', icon: MI.thread, onClick: () => newDraft('new_thread', { x: e.clientX, y: e.clientY }) },
          { label: "新建便签", icon: MI.sticky, onClick: () => addStickyAt({ x: e.clientX, y: e.clientY }) },
          "-", { label: "适应视图", icon: MI.fitView, onClick: () => { void rf.fitView({ padding: 0.08, duration: 250 }); } },
          { label: "重置此视图布局", icon: MI.refresh, onClick: reset },
        ] });
      }}>
    <ReactFlow
      nodes={nodes}
      edges={[...edges, ...planEdges]}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(e, n) => { if (n.type === "card" && !e.shiftKey && !e.ctrlKey && !e.metaKey && rf.getNodes().filter(n => n.selected).length <= 1) onSelect(n.id); }}
      onNodeDoubleClick={(_, n) => n.type === 'draft' ? onEditRequest(n.data.request) : n.type === "card" && onOpen(n.id)}
      onNodeMouseEnter={(_, n) => n.type === "card" && setHovered(n.id)}
      onNodeMouseLeave={() => setHovered(null)}
      onPaneClick={clearSelection}
      onNodeDragStart={startDrag}
      onNodeDrag={updateDrag}
      onNodeDragStop={stopDrag}
      onSelectionDragStart={(event, moved) => { if (moved.length) startDrag(event, moved[0], moved, false); }}
      onSelectionDrag={(event, moved) => { if (moved.length) updateDrag(event, moved[0], moved); }}
      onSelectionDragStop={(event, moved) => { if (moved.length) stopDrag(event, moved[0], moved); }}
      panOnDrag={[1, 2]}
      nodesDraggable={!rightPressed}
      selectionOnDrag
      selectionMode={SelectionMode.Partial}
      selectionKeyCode={null}
      deleteKeyCode={null}
      nodesConnectable
      onConnect={c => { if (c.source !== c.target) onEditRequest({ kind: 'link', target: c.source, to: c.target, linkKind: 'call' }); }}
      isValidConnection={c => c.source !== c.target && c.sourceHandle === 'plan-out' && c.targetHandle === 'plan-in'}
      edgesFocusable={false}
      elevateNodesOnSelect={false}
      zoomOnDoubleClick={false}
      minZoom={0.1}
      maxZoom={2}
    >
      <Background variant={BackgroundVariant.Dots} gap={24} size={1} color="var(--rule)" />
      <Controls showInteractive={false} position="bottom-left" />
      <Panel position="top-left" className="pedge-mode" role="group" aria-label="画布工具条">
        <span>连线</span>
        <button aria-pressed={edgeMode === "simple"} onClick={() => setEdgeMode("simple")}>精简</button>
        <button aria-pressed={edgeMode === "all"} onClick={() => setEdgeMode("all")}>全部</button>
        <label>
          <input type="checkbox" checked={detail} onChange={(e) => setDetail(e.target.checked)} /> 卡片显示步骤
        </label>
        <button onClick={() => addStickyAt()}>+ 便签</button>
        <button onClick={reset} disabled={!Object.keys(saved).length} title="清除拖动过的位置">重排</button>
        <SourceLegend />
      </Panel>
      {model.vars.length > 0 && (
        <Panel position="top-right" className="pvars">
          <div className="pvars-h" onClick={() => setShowVars((v) => !v)}>
            {showVars ? "▾" : "▸"} 共享变量 <span>{model.vars.length}</span>
          </div>
          {showVars && (
            <table>
              <thead>
                <tr>
                  <th />
                  {cols.map((c, i) => (
                    <th key={i} style={{ color: model.lanes[i].color }}>
                      {c.replace(/线程$/, "")}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {model.vars.map((v) => {
                  const conflict = varConflictInfo(v, project.findings, model.lanes);
                  return (
                    <tr key={v.key} className={`${selected === v.key ? "on" : ""} ${conflict.conflict ? "var-conflict" : ""}`} onClick={() => onSelect(v.key)} title={conflict.rowTitle}>
                      <td>{conflict.conflict && <span className="pvar-alert" aria-label="存在检查冲突">!</span>}{v.name}</td>
                      {v.cells.map((c, i) => (
                        <td key={i} className={`c-${c} ${conflict.cellTitles[i] ? "c-conflict" : ""}`} title={conflict.cellTitles[i]}>
                          {c === "w" ? "写" : c === "r" ? "读" : ""}
                        </td>
                      ))}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </Panel>
      )}
    </ReactFlow>
    {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    </div>
  );
}

export default function LaneCanvas(p: Props) {
  return (
    <ReactFlowProvider>
      <Inner {...p} />
    </ReactFlowProvider>
  );
}
