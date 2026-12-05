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
import { api, shortName, type Answer, type ChangeKind, type Fn, type ProjectView, type Sticky } from "./api";
import { answerStatus } from "./answers";
import type { Index } from "./graph";
import { CARD_W, PER_ROW, buildLanes, placeLanes, type LEdge, type Size } from "./lanes";
import ContextMenu, { type MenuState } from "./ContextMenu";

// ---------- 节点 ----------

type HeadData = { title: string; sub: string; from?: string; color: string; root: string; hidden: number; expanded: boolean; onToggle: (r: string) => void };
/** 线程入口卡片自带列标题，拖动时标题跟着走 */
type CardData = { fn: Fn; color: string; entry: boolean; detail: boolean; via?: string[]; note?: string; answer?: Answer; head?: HeadData; change?: { kind: ChangeKind; reviewed: boolean }; calm?: boolean };
type StickyData = { s: Sticky; onChange: (s: Sticky | null) => void };
type AnyNode = Node<CardData, "card"> | Node<StickyData, "sticky">;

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
    <div className={`pcard st-${fn.status} ${selected ? "selected" : ""} ${data.entry ? "entry" : ""} ${data.change ? "chg-" + data.change.kind : ""} ${data.calm ? "calm" : ""}`} style={data.entry ? { borderTopColor: data.color } : undefined}>
      <Handle id="t" type="target" position={Position.Top} style={{ left: 40 }} />
      <Handle id="l" type="target" position={Position.Left} />
      <Handle id="r" type="source" position={Position.Right} />
      <Handle id="bl" type="source" position={Position.Bottom} style={{ left: 16 }} />
      <Handle id="b" type="source" position={Position.Bottom} />
      <div className="pcard-n">
        {shortName(fn)}
        {fn.isLoop && <span className="ptag">循环</span>}
        {fn.status === "stale" && <span className="ptag red">待重读</span>}
        {data.change && (
          <span className={`ptag chg ${data.change.reviewed ? "ok" : ""}`}>
            {data.change.kind === "added" ? "新增" : "修改"}
            {data.change.reviewed && " · 已审"}
          </span>
        )}
      </div>
      {a ? <div className="pcard-s">{a.summary}</div> : <div className="pcard-s empty">尚无白话说明</div>}
      {data.detail && a && a.steps.length > 0 && (
        <ol className="pcard-steps">
          {a.steps.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ol>
      )}
      {a?.note && (
        <div className="pcard-w" title={a.note}>
          ⚠ {firstClause(a.note)}
          {data.answer ? <span className="qb-mark" title={answerStatus(fn, data.answer)}>✓</span> : !!a.choices?.length && <span className="qb-mark">待回答</span>}
        </div>
      )}
      {data.note && <div className="pcard-note">✎ {data.note}</div>}
      {data.via && <div className="pcard-via">经 {data.via.join(" → ")}</div>}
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

const nodeTypes = { card: CardNode, sticky: StickyNode };

// ---------- 边：只走横竖 ----------

type OData = { kind: LEdge["kind"]; label?: string; title?: string; boot?: boolean; lane?: number; active?: boolean; faded?: boolean };

const COLOR = { tree: "#3f3b35", spawn: "#047857", flow: "#b91c1c" };

function OrthoEdge(p: EdgeProps<Edge<OData>>) {
  const d = p.data!;
  const { sourceX: sx, sourceY: sy, targetX: tx, targetY: ty } = p;
  let path: string, lx: number, ly: number;
  if (d.kind === "tree") {
    path = `M${sx},${sy} V${ty} H${tx}`;
    lx = sx;
    ly = (sy + ty) / 2;
  } else if (d.boot) {
    const my = sy + 26;
    path = `M${sx},${sy} V${my} H${tx} V${ty}`;
    lx = (sx + tx) / 2;
    ly = my;
  } else if (Math.abs(sy - ty) < 4) {
    path = `M${sx},${sy} H${tx}`;
    lx = (sx + tx) / 2;
    ly = sy - 11;
  } else {
    // 在源卡片右侧的空隙里拐弯；同一列出发的多条线错开一点
    const mx = tx > sx ? Math.min(sx + 22 + (d.lane ?? 0) * 14, tx - 60) : sx + 30;
    path = `M${sx},${sy} H${mx} V${ty} H${tx}`;
    // 标签放在进入目标卡片前的那段横线上方
    lx = (mx + tx) / 2;
    ly = ty - 11;
  }
  const c = COLOR[d.kind];
  return (
    <>
      <BaseEdge
        id={p.id}
        path={path}
        markerEnd={p.markerEnd}
        style={{ stroke: c, strokeWidth: (d.kind === "spawn" ? 2 : 1.4) + (d.active ? 1 : 0), strokeDasharray: d.kind === "flow" ? "6 4" : undefined, opacity: d.faded ? 0.12 : 1, transition: "opacity .15s" }}
      />
      {d.label && !d.faded && (
        <EdgeLabelRenderer>
          <div className={`pedge-l k-${d.kind}`} title={d.title} style={{ transform: `translate(-50%,-50%) translate(${lx}px,${ly}px)` }}>
            {d.label}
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
  return { width: CARD_W, height: h };
}

// ---------- 画布 ----------

interface Props {
  answers?: Record<string, Answer>;
  onOpenFile?: (rel: string, line: number) => void;
  project: ProjectView;
  ix: Index;
  selected: string | null;
  notes: Record<string, string>;
  stickies: Sticky[];
  onStickies: (s: Sticky[]) => void;
  /** git 审阅中：改动过的函数 */
  changed?: Map<string, { kind: ChangeKind; reviewed: boolean }>;
  onSelect: (id: string | null) => void;
  onOpen: (id: string) => void;
}

const VIEW = "lanes";

function Inner({ project, ix, selected, notes, stickies, changed, onStickies, onSelect, onOpen, onOpenFile, answers }: Props) {
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [panning, setPanning] = useState(false);
  const [rightPressed, setRightPressed] = useState(false);
  const rightDown = useRef<{ x: number; y: number; id: string | null; moved: boolean } | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [detail, setDetail] = useState(false);
  const [showVars, setShowVars] = useState(false);
  const [nodes, setNodes, onNodesChange] = useNodesState<AnyNode>([]);
  const rf = useReactFlow<AnyNode>();
  const clearSelection = () => { setNodes(ns => ns.map(n => n.selected ? { ...n, selected: false } : n)); onSelect(null); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !(e.target as HTMLElement).closest("input, textarea, [contenteditable=true]")) clearSelection();
    };
    const stop = () => { rightDown.current = null; setPanning(false); setRightPressed(false); };
    window.addEventListener("keydown", key); window.addEventListener("pointerup", stop); window.addEventListener("pointercancel", stop); window.addEventListener("blur", stop);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("pointerup", stop); window.removeEventListener("pointercancel", stop); window.removeEventListener("blur", stop); };
  }, [onSelect, setNodes]);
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
  const pinned = useMemo(() => new Set([...Object.keys(notes), ...(changed?.keys() ?? []), ...(selected ? [selected] : [])]), [notes, changed, selected]);
  const model = useMemo(() => buildLanes(project, ix, expanded, pinned), [project, ix, expanded, pinned]);
  const viaOf = (id: string) => model.lanes[model.laneOf.get(id) ?? -1]?.via.get(id);

  const stickyChange = (id: string) => (s: Sticky | null) => onStickies(s ? stickies.map((x) => (x.id === id ? s : x)) : stickies.filter((x) => x.id !== id));

  // 结构或尺寸变化 → 重新排
  useEffect(() => {
    const size = (id: string) => measured.current.get(id) ?? estimate(ix.byId.get(id)!, detail, notes[id], viaOf(id));
    const lay = placeLanes(model, size);
    const ns: AnyNode[] = [];
    for (const l of model.lanes)
      for (const id of l.visible) {
        const sp = saved[id];
        ns.push({
          id,
          type: "card",
          position: sp ? { x: sp[0], y: sp[1] } : lay.pos.get(id)!,
          data: {
            fn: ix.byId.get(id)!,
            color: l.color,
            entry: id === l.root,
            detail,
            via: l.via.get(id),
            note: notes[id],
            answer: answers?.[id],
            change: changed?.get(id),
            calm: !!changed && !changed.has(id),
            head:
              id === l.root && id !== model.boot
                ? { title: l.title, sub: l.sub, from: l.from && l.from !== model.boot ? shortName(ix.byId.get(l.from)!) : undefined, color: l.color, root: l.root, hidden: l.hidden, expanded: expanded.has(l.root), onToggle: toggle }
                : undefined,
          },
          selected: id === selected,
        } as AnyNode);
      }
    // 不属于现有线程的定位目标临时展示在右侧，切换选择后随之收起。
    if (selected && ix.byId.has(selected) && !ns.some(n => n.id === selected)) {
      const x = Math.max(0, ...ns.map(n => n.position.x)) + CARD_W + 100;
      ns.push({ id: selected, type: "card", position: { x, y: 80 }, selected: true, data: { fn: ix.byId.get(selected)!, color: "#777", entry: false, detail, note: notes[selected], answer: answers?.[selected], change: changed?.get(selected) } });
    }
    for (const s of stickies) ns.push({ id: "sticky:" + s.id, type: "sticky", position: { x: s.x, y: s.y }, data: { s, onChange: stickyChange(s.id) }, dragHandle: ".sticky-h" } as AnyNode);
    setNodes(previous => {
      const selection = new Map(previous.map(n => [n.id, n.selected]));
      return ns.map(n => ({ ...n, selected: selection.get(n.id) ?? n.selected }));
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [model, detail, notes, stickies, saved, pass, changed, answers]);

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
    const laneIdx = new Map<string, number>();
    // 行号：线程多到换行时，跨行的线平时不画，选中两端之一才出现
    const nonBoot = model.lanes.filter((l) => l.root !== model.boot).map((l) => l.root);
    const rowOf = (id: string) => {
      if (id === model.boot) return 0;
      const i = nonBoot.indexOf(model.lanes[model.laneOf.get(id) ?? -1]?.root);
      return i < 0 ? 0 : Math.floor(i / PER_ROW);
    };
    return model.edges.map((e) => {
      const active = !!selected && (e.from === selected || e.to === selected);
      const far = e.kind !== "tree" && rowOf(e.from) !== rowOf(e.to);
      // 同一列发出的跨列线依次错开
      let lane = 0;
      if (e.kind !== "tree" && !e.boot) {
        const k = String(model.laneOf.get(e.from));
        lane = laneIdx.get(k) ?? 0;
        laneIdx.set(k, lane + 1);
      }
      const [sh, th] = e.kind === "tree" ? ["bl", "l"] : e.boot ? ["b", "t"] : ["r", "l"];
      return {
        id: e.id,
        source: e.from,
        target: e.to,
        sourceHandle: sh,
        targetHandle: th,
        type: "ortho",
        markerEnd: { type: MarkerType.ArrowClosed, color: COLOR[e.kind], width: 14, height: 14 },
        data: { kind: e.kind, label: e.label, title: e.title, boot: e.boot, lane, active, faded: !!selected && !active },
        zIndex: e.kind === "tree" ? 0 : 1,
        hidden: far && !active,
      };
    });
  }, [model, selected]);

  useEffect(() => {
    setNodes((ns) => ns.map((n) => (n.type !== "card" || n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected, setNodes]);

  // 从别处（Git 面板、侧栏）选中的卡片不在视野里：平移过去
  useEffect(() => {
    if (!selected) return;
    const n = rf.getNode(selected);
    const el = document.querySelector(".react-flow")?.getBoundingClientRect();
    if (!n || !el || n.type !== "card") return;
    const { x, y, zoom } = rf.getViewport();
    const w = n.measured?.width ?? CARD_W, h = n.measured?.height ?? 100;
    const sx = n.position.x * zoom + x, sy = n.position.y * zoom + y;
    const inside = sx >= 0 && sy >= 0 && sx + w * zoom <= el.width && sy + h * zoom <= el.height;
    if (!inside) rf.setCenter(n.position.x + w / 2, n.position.y + h / 2, { zoom: Math.max(zoom, 0.8), duration: 350 });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, nodes, initialized]);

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

  // 初次只铺满第一行（线程很多时整张图太小看不清）
  const firstRow = () => {
    const lanes = model.lanes.filter((l) => l.root !== model.boot).slice(0, PER_ROW);
    return [...(model.boot ? [model.boot] : []), ...lanes.flatMap((l) => l.visible)].map((id) => ({ id }));
  };

  const reset = () => {
    setSaved({});
    api.saveLayout(VIEW, {}).catch(console.error);
    requestAnimationFrame(() => rf.fitView({ padding: 0.08, duration: 250, maxZoom: 1, nodes: firstRow() }));
  };

  const addStickyAt = (point?: { x: number; y: number }) => {
    const el = document.querySelector(".canvas")?.getBoundingClientRect();
    const c = rf.screenToFlowPosition(point ?? { x: (el?.left ?? 0) + (el?.width ?? 800) / 2 - 100, y: (el?.top ?? 0) + 80 });
    onStickies([...stickies, { id: crypto.randomUUID(), x: Math.round(c.x), y: Math.round(c.y), text: "" }]);
  };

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
            { label: "打开源码", disabled: !onOpenFile, onClick: () => onOpenFile?.(f.file, f.line) },
            { label: "看逻辑", onClick: () => onOpen(n.id) },
          ] });
        } else if (!n) setMenu({ x: e.clientX, y: e.clientY, items: [
          { label: "新建便签", onClick: () => addStickyAt({ x: e.clientX, y: e.clientY }) },
          { label: "适应视图", onClick: () => { void rf.fitView({ padding: 0.08, duration: 250 }); } },
          { label: "重置此视图布局", onClick: reset },
        ] });
      }}>
    <ReactFlow
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(e, n) => { if (n.type === "card" && !e.shiftKey && !e.ctrlKey && !e.metaKey && rf.getNodes().filter(n => n.selected).length <= 1) onSelect(n.id); }}
      onNodeDoubleClick={(_, n) => n.type === "card" && onOpen(n.id)}
      onPaneClick={clearSelection}
      onNodeDragStop={persist}
      onSelectionDragStop={(_, moved) => { if (moved.length) persist(_, moved[0], moved); }}
      panOnDrag={[1, 2]}
      nodesDraggable={!rightPressed}
      selectionOnDrag
      selectionMode={SelectionMode.Partial}
      selectionKeyCode={null}
      deleteKeyCode={null}
      nodesConnectable={false}
      edgesFocusable={false}
      elevateNodesOnSelect={false}
      zoomOnDoubleClick={false}
      minZoom={0.1}
      maxZoom={2}
    >
      <Background variant={BackgroundVariant.Dots} gap={24} size={1} color="#e2dccf" />
      <Controls showInteractive={false} position="bottom-left" />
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
                {model.vars.map((v) => (
                  <tr key={v.key} className={selected === v.key ? "on" : ""} onClick={() => onSelect(v.key)} title={`${v.ty} ${v.name}`}>
                    <td>{v.name}</td>
                    {v.cells.map((c, i) => (
                      <td key={i} className={`c-${c}`}>
                        {c === "w" ? "写" : c === "r" ? "读" : ""}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Panel>
      )}
      <Panel position="bottom-right" className="plegend">
        <div><i className="lg2 t" />调用（从上往下）</div>
        <div><i className="lg2 s" />开线程</div>
        <div><i className="lg2 f" />叫醒 / 传数据</div>
        <label>
          <input type="checkbox" checked={detail} onChange={(e) => setDetail(e.target.checked)} /> 卡片显示步骤
        </label>
        <div className="plegend-b">
          <button onClick={() => addStickyAt()}>+ 便签</button>
          <button onClick={reset} disabled={!Object.keys(saved).length} title="清除拖动过的位置">
            重排
          </button>
        </div>
      </Panel>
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
