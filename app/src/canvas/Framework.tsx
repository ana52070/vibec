import { memo, useCallback, useContext, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Background, BaseEdge, ConnectionMode, Handle, MarkerType, Panel, Position, ReactFlow, ReactFlowProvider, SelectionMode, useReactFlow, useNodesState, useUpdateNodeInternals, useViewportStore, type Connection, type Edge, type EdgeProps, type Node, type NodeChangeset, type NodeProps } from '@xyflow/react';
import { api, type Block, type Draft, type Fn, type LoopState, type ProjectView } from '../api';
import PrBadges from './PrBadges';
import { functionProgress, type FunctionPr } from './progress';
import { computeCallEdgePoints, roundedPath, type RouteBox, type RouteSide } from './routing';
import { duplicateFreeCardDraft, finishPositions, freeCardFromDrop, isPointInsidePane, RIGHT_PAN_THRESHOLD_PX, shouldOpenContextMenuAfterPan, snapAlignment, TOOLBAR_DRAG_THRESHOLD_PX, type AlignmentGuide, type Positions } from './interaction';
import { blockSteps, BOX_WIDTH, frameworkModel, functionSummary, orderedCallIds, FRAMEWORK_VIEW, entryLabel, type FrameworkFilter, type Step } from './frameworkModel';
import { createBlockLoader } from './blockLoader';
import './framework.css';
import FlowContents from './FlowContents';
import FreeCard, {type FreeCardNode} from './FreeCard';
import {layoutFlow, visibleFlowStep, type FlowLayout} from './flowLayout';
import {createCanvasHistory, type CanvasHistory} from './canvasHistory';
import {updateSetting, useSettings} from '../settings';
import { buildCallForest, DEFAULT_CARD_HEIGHT, protectedFunctionIds, instanceCallEdge, type ForestLayout } from './callTree';
import { createElkLayout } from './elkLayout';
import { createLayoutGate } from './layoutGate';
import { applyStepDrafts, callDraft, type ReconcileColor } from './draftModel';
import { autoSides, canConnectFreeLink, closestSide, edgeDash, EDGE_SIDES_VIEW, expandedStepBox, freeLinkSides, handleSide, readSides, reconnectedSides, SIDES, stepSourceHandle, stepTargetHandle, writeSides, type Side } from './edgeSides';
import { pageForFunction, pageProject, programPages, readPageState, type PageState } from './programPages';
import { resolveExpandCollisions } from './expandPush';
import { filterCanvasElements } from './hiddenCards';
import { HighlightContext, LodContext, lodForZoom, type HighlightState, type LodLevel } from './lod';
import ContextMenu, { type MenuState } from '../ContextMenu';
import { MI } from '../menuIcons';

const EMPTY_HIDDEN_IDS = new Set<string>();
const blockKey = (fn: Fn) => `${fn.id}:${fn.hash}`;
const loadBlocks = createBlockLoader(id => api.blocks(id));
export const loadFunctionBlocks = (root: string, fn: Fn) => loadBlocks(`${root}:${fn.id}:${fn.hash}`, fn.id);
const flattenSteps = (list: Step[]): Step[] => {
  const out: Step[] = [];
  const walk = (items: Step[]) => {
    for (const s of items) {
      out.push(s);
      if (s.children.length) walk(s.children);
    }
  };
  walk(list);
  return out;
};
export type FrameworkSelection = { kind: 'function'; fnId: string } | { kind: 'step'; fnId: string; step: Step } | { kind: 'variable'; name: string };
export interface FrameworkProps {
  onPositionsChange?: (positions: Positions) => void; editableDraftIds?: string[];
  draftIssueIds?: Record<string, number>;
  history?: CanvasHistory; onRemoveDrafts?: (ids: string[]) => void; archivedDrafts?: Draft[];
  drafts?: Draft[]; editing?: boolean; colors?: Record<string, ReconcileColor>; intents?: Record<string, string>; onDraft?: (d: Draft) => void; onNewFunction?: (fn: Fn, step: Step) => void; onAnnotate?: (id: string) => void;
  project: ProjectView; showAllFunctions?: boolean; focusIds?: string[]; readOnly?: boolean; thumbnail?: boolean; height?: number | string;
  pageKey?: string | null; onPageChange?: (key: string) => void;
  filter?: FrameworkFilter; loopState?: LoopState | null; selected?: string | null; selection?: FrameworkSelection | null;
  onReviewPageChange?: (key: string, before: PageState, next: PageState) => void;
  onReviewEdgeSidesChange?: (before: Record<string, [number, number]>, next: Record<string, [number, number]>) => void;
  highlightedIds?: ReadonlySet<string>; loadSnapshotBlocks?: (fn: Fn) => Promise<Block[]>;
  hiddenIds?: ReadonlySet<string>; onHideFunction?: (fnId: string) => void;
  onCreate?: (kind: 'new_thread' | 'new_var') => void;
  onSelect?: (selection: FrameworkSelection | null) => void; onOpenFull?: (id: string) => void;
  onExpandedToolsChange?: (ids: string[]) => void;
  toggleToolRef?: { current: ((id: string) => void) | null };
}
type FunctionData = {
  expanded: boolean; toggle: () => void; graph?: FlowLayout; toggleDeep: (id: string) => void;
  reference: boolean; jump: () => void; editing?: boolean; readOnly?: boolean; colorState?: ReconcileColor; intent?: string;
  fn: Fn; root: string; storageScope: string; color: string[]; creator?: string;
  steps?: Step[]; error?: string; prs?: FunctionPr[]; focus: boolean; thumbnail: boolean;
  load: () => void; pick: (step?: Step) => void; hover: (step?: Step | null) => void;
};
type FunctionNode = Node<FunctionData, 'function'>;
type AnyNode = FreeCardNode | FunctionNode;

const selectLod = (s: { transform: [number, number, number] }) => lodForZoom(s.transform[2]);
const ZoomLodWatcher = memo(({ onChange }: { onChange: (lod: LodLevel) => void }) => {
  const lod = useViewportStore(selectLod);
  useEffect(() => { onChange(lod); }, [lod, onChange]);
  return null;
});

const FunctionBox = memo(({ id, data: d, selected }: NodeProps<FunctionNode>) => {
  const lod = useContext(LodContext);
  const hl = useContext(HighlightContext);
  const isHighlighted = hl.activeIds.has(id) || hl.neighborIds.has(id);
  const isPicked = hl.pickedFnId === d.fn.id;
  const isSelected = !!(selected || isPicked);
  const effectiveLod: LodLevel = (isSelected || isHighlighted || d.expanded) && lod === 'minimal' ? 'compact' : lod;
  return (
    <div
      className={`fw-box ${d.expanded ? 'is-expanded' : ''} ${isSelected ? 'selected' : ''} ${d.focus ? 'focus' : ''} ${isHighlighted ? 'is-highlighted' : ''} ${d.colorState ? 'reconcile-' + d.colorState : ''}`}
      style={{ '--thread-bg': d.color[0], '--thread-border': d.color[1], width: d.graph ? d.graph.width + 32 : BOX_WIDTH } as CSSProperties}
      onClick={e => { e.stopPropagation(); d.pick(); }}
      onDoubleClick={e => { e.stopPropagation(); d.toggle(); }}
      onMouseEnter={d.thumbnail ? undefined : () => d.hover()}
      onMouseLeave={d.thumbnail ? undefined : () => d.hover(null)}
    >
      <Handle id="head" type="target" position={Position.Left} style={{ top: 20 }} isConnectable={false} />
      <Handle id="access" type="source" position={Position.Right} style={{ top: 20 }} isConnectable={false} />
      {SIDES.flatMap(side => (['source', 'target'] as const).map(type => (
        <Handle key={`${type}:${side}`} id={`${type}:${side}`} type={type} position={side as Position} className={`fw-port fw-port-${type}`} isConnectable={d.editing} />
      )))}
      {effectiveLod === 'minimal' ? (
        <div className="fw-lod-bars" aria-hidden="true">
          <span className="fw-lod-bar fw-lod-title" />
          <span className="fw-lod-bar fw-lod-sub" />
        </div>
      ) : (
        <>
          <div className="fw-header">
            <strong title={d.fn.name}>{d.fn.name}{!d.fn.name.endsWith(')') && '()'}</strong>
            {effectiveLod === 'full' && <div className="fw-badges nodrag nopan"><PrBadges prs={d.prs} /></div>}
            {effectiveLod === 'full' && !d.thumbnail && (
              <button className="fw-expand nodrag nopan" aria-label={`${d.expanded ? '收起' : '展开'} ${d.fn.name}`} aria-expanded={d.expanded} onClick={e => { e.stopPropagation(); d.toggle(); }}>
                {d.expanded ? '−' : '＋'}
              </button>
            )}
          </div>
          {effectiveLod === 'full' && d.intent && <div className="fw-intent-badge" title={d.intent}>{d.intent}</div>}
          <p className="fw-summary" title={d.fn.annotation?.summary}>{functionSummary(d.fn.annotation?.summary)}</p>
        </>
      )}
      {d.expanded && (d.graph
        ? <FlowContents graph={d.graph} pick={s => d.pick(s)} toggle={d.toggleDeep} editing={d.editing} marker={'flow-' + encodeURIComponent(d.fn.id).replaceAll('%', '_')} />
        : effectiveLod === 'full' && <button className="nodrag nopan" onClick={e => { e.stopPropagation(); d.load(); }}>{d.error ? '加载失败，重试' : '正在读取步骤…'}</button>
      )}
    </div>
  );
});

type CanvasRouteBox = RouteBox & { id: string };
type RouteData = { kind?: 'call' | 'then'; dragPreview?: boolean; points?: { x: number; y: number }[]; boxes: CanvasRouteBox[]; mode?: 'read' | 'write'; offset: number; highlight?: boolean; dimmedByFocus?: boolean; dim?: boolean; shared?: boolean; draft?: boolean };
const CallEdge = memo(function CallEdge(p: EdgeProps<Edge<RouteData>>) {
  const d = p.data!;
  const { source, target, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition } = p;
  const { boxes, offset, points, dragPreview } = d;
  const path = useMemo(() => roundedPath(
    points ?? computeCallEdgePoints(
      { x: sourceX, y: sourceY },
      { x: targetX, y: targetY },
      boxes, sourcePosition as RouteSide, targetPosition as RouteSide, offset, 1, dragPreview, [source, target],
    ), 6,
  ), [sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, boxes, offset, points, dragPreview, source, target]);
  const isThen = d.kind === 'then';
  const activeHighlight = !!(d.highlight || p.selected);
  const stroke = activeHighlight
    ? '#1d4ed8'
    : d.draft ? '#477dc0'
    : isThen ? '#9aa8b8'
    : '#8291a3';
  const opacity = activeHighlight
    ? 1
    : d.draft ? .95
    : d.dimmedByFocus ? .14
    : d.dim ? .25
    : d.shared ? .10
    : isThen ? .52 : .58;
  const strokeWidth = activeHighlight
    ? (isThen ? 2.4 : 2.8)
    : d.draft ? 1.8
    : (isThen ? 1.05 : 1.3);
  const strokeDasharray = edgeDash(d.kind);
  return (
    <BaseEdge
      id={p.id}
      path={path}
      markerEnd={p.markerEnd}
      style={{
        stroke,
        opacity,
        strokeWidth,
        strokeDasharray,
        ...(activeHighlight ? { filter: 'drop-shadow(0 0 3px rgba(29, 78, 216, 0.45))' } : {}),
      }}
    />
  );
});

const nodeTypes = { free: FreeCard, function: FunctionBox }, edgeTypes = { call: CallEdge };

function Inner(p: FrameworkProps) {
  const { project, readOnly = false } = p, thumbnail = p.thumbnail ?? (readOnly && !!p.focusIds), rf = useReactFlow<AnyNode>(), updateNodeInternals = useUpdateNodeInternals();
  const hiddenIds = p.hiddenIds ?? EMPTY_HIDDEN_IDS;
  const paginated = !p.showAllFunctions && !p.focusIds && !thumbnail;
  const pages = useMemo(() => paginated ? programPages(project) : [], [paginated, project]);
  const [internalPageKey, setInternalPageKey] = useState<string | null>(null);
  const activePage = useMemo(() => paginated ? (pages.find(pg => pg.key === (p.pageKey ?? internalPageKey)) ?? pages[0] ?? null) : null, [paginated, pages, p.pageKey, internalPageKey]);
  const pageKey = activePage?.key ?? null;
  const selectPage = (key: string) => { if (key === pageKey) return; if (p.onPageChange) p.onPageChange(key); else setInternalPageKey(key); };
  const prevPropSelected = useRef<string | null | undefined>(undefined);
  useEffect(() => {
    if (!paginated || !p.selected || p.selected === prevPropSelected.current) return;
    prevPropSelected.current = p.selected;
    if (activePage?.ids.has(p.selected)) return;
    const target = pageForFunction(pages, p.selected);
    if (target) selectPage(target.key);
  }, [paginated, p.selected, pages, activePage]);
  const activeProject = useMemo(() => activePage ? pageProject(project, activePage) : project, [project, activePage]);
  const initialPageState = useMemo(() => paginated && pageKey ? readPageState(project, pageKey) : { positions: {}, expanded: [], expandedTools: [] }, []);
  const frameRef = useRef<HTMLDivElement>(null);
  const newCardBtnRef = useRef<HTMLButtonElement>(null);
  const suppressNewCardClick = useRef(false);
  const [toolbarGhost, setToolbarGhost] = useState<{ left: number; top: number; w: number; h: number } | null>(null);
  const dupDrag = useRef<{ id: string; origin: { x: number; y: number }; target: { x: number; y: number }; draft: Draft } | null>(null);
  const [dupGhost, setDupGhost] = useState<{ x: number; y: number; w: number; h: number; text: string } | null>(null);
  const pan = useRef<{ pointer: number; x: number; y: number; viewport: { x: number; y: number; zoom: number }; moved: boolean } | null>(null);
  const suppressContextMenu = useRef(false);
  const comboPanned = useRef(false);
  const [cardMenu, setCardMenu] = useState<MenuState | null>(null);
  const progress = useMemo(() => functionProgress(p.loopState ?? null), [p.loopState]);
  const model = useMemo(() => frameworkModel(activeProject, { ...p.filter, focusIds: p.focusIds, touched: new Set(progress.keys()) }), [activeProject, p.filter, p.focusIds, progress]);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(initialPageState.expanded));
  const settings = useSettings();
  const [deepOpen, setDeepOpen] = useState<Set<string>>(new Set());
  const fitCanvas = () => rf.fitView({ padding: thumbnail ? .1 : { top: '28px', left: '30px', right: '70px', bottom: '28px' }, maxZoom: 1 });
  const [snap, setSnap] = useState(true), [dots, setDots] = useState(true), [foldTools, setFoldTools] = useState(false), [menu, setMenu] = useState<'settings' | 'help' | null>(null), [showArchived, setShowArchived] = useState(false);
  const [ready, setReady] = useState(false), [isConnecting, setIsConnecting] = useState(false);
  const [lod, setLod] = useState<LodLevel>('full');
  const [guides, setGuides] = useState<AlignmentGuide[]>([]);
  const ownHistory = useRef(createCanvasHistory()), history = p.history ?? ownHistory.current;
  const [, historyVersion] = useState(0);
  useEffect(() => history.subscribe(() => historyVersion(v => v + 1)), [history]);
  const [blocks, setBlocks] = useState<Record<string, Block[]>>({}), [errors, setErrors] = useState<Record<string, string>>({});
  const steps = useMemo(() => Object.fromEntries(activeProject.functions.filter(f => blocks[blockKey(f)] || f.hash === 'draft').map(f => {
    const drafts = (p.drafts ?? []).filter(d => d.fnId === f.id);
    const link = (ss: Step[]): Step[] => ss.map(s => ({ ...s, children: link(s.children), calls: [...s.calls, ...drafts.filter(d => d.kind === 'new_fn' && d.stepKey === s.id).map(d => String(d.meta?.targetId))] }));
    return [f.id, link(applyStepDrafts(blockSteps(f, blocks[blockKey(f)] ?? []), drafts))];
  })), [activeProject, blocks, p.drafts]);
  const flowGraphs = useMemo(() => Object.fromEntries([...expanded].filter(id => steps[id]).map(id => [id, layoutFlow(steps[id], deepOpen)])), [expanded, steps, deepOpen]);
  const [hover, setHover] = useState<FrameworkSelection | null>(null), [pin, setPin] = useState<FrameworkSelection | null>(null);
  useEffect(() => { if (p.selection !== undefined) setPin(p.selection); }, [p.selection]);
  const [nodes, setNodes, applyChanges] = useNodesState<AnyNode>([]), [saved, setSaved] = useState<Record<string, [number, number]>>(() => initialPageState.positions);
  const layoutGate = useRef(createLayoutGate());
  const savedRef = useRef(saved); savedRef.current = saved;
  const [edgeLayout, setEdgeLayout] = useState(() => project.layout.views[EDGE_SIDES_VIEW] ?? {}), edgeLayoutRef = useRef(edgeLayout);
  const [selectedEdge, setSelectedEdge] = useState<string | null>(null);
  const reconnecting = useRef<Edge | null>(null);
  const pendingConnection = useRef<{ source: string; target: string; sides: ReturnType<typeof readSides> } | null>(null);
  const drag = useRef(false), positionsRef = useRef<Positions>({ ...initialPageState.positions });
  const [dragRouting, setDragRouting] = useState<{ nodes: AnyNode[]; moving: Set<string> } | null>(null);
  // 拖动期间 React Flow 仍实时提供连线端点。固定障碍快照和端口，松手后统一按最终布局更新。
  const edgeNodes = dragRouting?.nodes ?? nodes;
  const pendingLayoutSave = useRef(false);
  const [layoutVersion, setLayoutVersion] = useState(0);
  const [heights, setHeights] = useState<Map<string, number>>(new Map());
  const onNodesChange = useCallback((changes: NodeChangeset<AnyNode>) => {
    const dup = dupDrag.current;
    if (dup) {
      for (const ch of [...changes.getForNode(dup.id)]) {
        if (ch.type === 'position') {
          if (ch.position) {
            dup.target = { ...ch.position };
            setDupGhost({ x: ch.position.x, y: ch.position.y, w: dup.draft.w ?? 280, h: dup.draft.h ?? 160, text: dup.draft.text ?? '' });
          }
          changes.remove(ch);
          changes.add({ ...ch, position: dup.origin });
        }
      }
    }
    applyChanges(changes);
  }, [applyChanges]);
  const saveChain = useRef(Promise.resolve()); const root = project.root;
  const nodeMap = useMemo(() => new Map(nodes.map(n => [n.id, n])), [nodes]);
  const nodeBox = (n: AnyNode): CanvasRouteBox => ({
    id: n.id,
    x: n.position.x,
    y: n.position.y,
    width: n.measured?.width ?? n.width ?? (n.type === 'free' ? Number(n.style?.width ?? 280) : BOX_WIDTH),
    height: n.measured?.height ?? n.height ?? n.initialHeight ?? DEFAULT_CARD_HEIGHT,
  });
  const saveEdgeLayout = (next: Record<string, [number, number]>) => {
    const before = edgeLayoutRef.current;
    edgeLayoutRef.current = next;
    setEdgeLayout(next);
    project.layout.views[EDGE_SIDES_VIEW] = next;
    if (p.onReviewEdgeSidesChange) {
      p.onReviewEdgeSidesChange(before, next);
      return;
    }
    if (p.onReviewPageChange) return;
    saveChain.current = saveChain.current.catch(() => {}).then(() => api.saveLayout(EDGE_SIDES_VIEW, next)).catch(e => setErrors(old => ({ ...old, layout: String(e) })));
  };
  const changeEdgeLayout = (next: Record<string, [number, number]>) => {
    const before = edgeLayoutRef.current;
    saveEdgeLayout(next);
    history.push({ undo: () => saveEdgeLayout(before), redo: () => saveEdgeLayout(next) });
  };
  const restoreEdge = (id: string) => changeEdgeLayout(writeSides(edgeLayoutRef.current, id, null));
  const connect = (c: Connection) => {
    if (readOnly || thumbnail || !p.onDraft) return;
    const from = nodeMap.get(c.source), to = nodeMap.get(c.target); if (!from || !to) return;
    if ((from.type === 'free' && !from.data.editing) || (to.type === 'free' && !to.data.editing)) return;
    if (from.type === 'free' || to.type === 'free' || c.sourceHandle?.startsWith('step-') || c.targetHandle?.startsWith('step-')) {
      const endpoint = (n: AnyNode, h: string | null | undefined) => h?.startsWith('step-') ? h.slice(h.indexOf(':') + 1) : n.type === 'function' ? n.data.fn.id : n.id;
      const a = endpoint(from, c.sourceHandle), b = endpoint(to, c.targetHandle);
      if (!canConnectFreeLink(p.drafts ?? [], a, b)) return;
      const fromSide = handleSide(c.sourceHandle), toSide = handleSide(c.targetHandle);
      p.onDraft({ id: crypto.randomUUID(), kind: 'free_link', from: a, to: b, ...(fromSide ? { fromSide } : {}), ...(toSide ? { toSide } : {}) });
      return;
    }
    const source = handleSide(c.sourceHandle), target = handleSide(c.targetHandle), d = from.type === 'function' && to.type === 'function' ? callDraft(activeProject, p.drafts ?? [], from.data.fn.id, to.data.fn.id, source, target) : null;
    if (d) { pendingConnection.current = { source: c.source, target: d.after!, sides: { source, target } }; p.onDraft(d); }
  };
  const reconnect = (edge: Edge, c: Connection) => { if (readOnly || thumbnail) return; const next = reconnectedSides(edge, c, readSides(edgeLayoutRef.current, edge.id)); if (next) changeEdgeLayout(writeSides(edgeLayoutRef.current, edge.id, next)); };
  const loadSnapshotBlocks = p.loadSnapshotBlocks;
  const read = useCallback((f: Fn) => { if (f.hash === 'draft') { setBlocks(old => ({ ...old, [blockKey(f)]: [] })); return; } setErrors(old => { if (!old[blockKey(f)]) return old; const next = { ...old }; delete next[blockKey(f)]; return next; }); (loadSnapshotBlocks ? loadSnapshotBlocks(f) : loadFunctionBlocks(root, f)).then(bs => setBlocks(old => ({ ...old, [blockKey(f)]: bs })), e => setErrors(old => ({ ...old, [blockKey(f)]: String(e) }))); }, [root, loadSnapshotBlocks]);
  useEffect(() => { for (const id of expanded) { const f = activeProject.functions.find(f => f.id === id); if (f && !blocks[blockKey(f)] && !errors[blockKey(f)]) read(f); } }, [expanded, activeProject, read]);
  // 预取调用者步骤，供顺序链排序使用。
  useEffect(() => {
    if (loadSnapshotBlocks) return;
    let cancelled = false, cursor = 0; const result: Record<string, Block[]> = {};
    const callers = new Set(model.calls.map(c => c.from));
    const queue = model.layoutFunctions.filter(f => callers.has(f.id) && f.hash !== 'draft');
    const worker = async () => { while (cursor < queue.length) { const f = queue[cursor++]; try { result[blockKey(f)] = await loadFunctionBlocks(root, f); } catch { /* 展开或详情加载时显示错误并允许重试 */ } if (cancelled) return; } };
    void Promise.all(Array.from({ length: Math.min(4, queue.length) }, worker)).then(() => { if (!cancelled && Object.keys(result).length) setBlocks(old => ({ ...old, ...result })); });
    return () => { cancelled = true; };
  }, [model, root, loadSnapshotBlocks]);
  const lastSelected = useRef<string | null>(null);
  const pick = useCallback((s: FrameworkSelection) => {
    if (s.kind !== 'variable') lastSelected.current = s.fnId;
    setPin(s);
    p.onSelect?.(s);
    if (thumbnail && s.kind !== 'variable') p.onOpenFull?.(s.fnId);
  }, [p.onSelect, thumbnail, p.onOpenFull]);
  const pickRef = useRef(pick); pickRef.current = pick;
  const [expandedTools, setExpandedTools] = useState<Set<string>>(() => new Set(initialPageState.expandedTools));
  const initialized = useRef(!!initialPageState.viewport), userView = useRef(!!initialPageState.viewport);
  const pendingViewport = useRef<{ x: number; y: number; zoom: number } | null>(initialPageState.viewport ?? null);
  const appliedPageKey = useRef<string>(paginated ? (pageKey ?? '') : '__unpaginated__');
  const persistPage = useCallback((patch: Partial<PageState>) => {
    if (!paginated || !pageKey || readOnly) return;
    const views = project.layout.views as unknown as Record<string, Record<string, PageState> | undefined>;
    const prevViews = views[FRAMEWORK_VIEW] ?? {};
    const current = readPageState(project, pageKey);
    const nextPage: PageState = {
      positions: patch.positions ?? current.positions,
      expanded: patch.expanded ?? current.expanded,
      expandedTools: patch.expandedTools ?? current.expandedTools,
      ...('viewport' in patch ? (patch.viewport ? { viewport: patch.viewport } : {}) : current.viewport ? { viewport: current.viewport } : {}),
    };
    const nextAll: Record<string, PageState> = { ...prevViews, [pageKey]: nextPage };
    views[FRAMEWORK_VIEW] = nextAll;
    if (p.onReviewPageChange) {
      p.onReviewPageChange(pageKey, current, nextPage);
      return;
    }
    saveChain.current = saveChain.current.catch(() => {}).then(() => api.saveLayout(FRAMEWORK_VIEW, nextAll)).catch(e => setErrors(old => ({ ...old, layout: String(e) })));
  }, [paginated, pageKey, readOnly, project, p.onReviewPageChange]);
  const persistPageRef = useRef(persistPage); persistPageRef.current = persistPage;
  const toggleTool = useCallback((id: string) => {
    setExpandedTools(old => {
      const next = new Set(old);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      persistPageRef.current({ expandedTools: [...next] });
      return next;
    });
  }, []);
  useEffect(() => { p.onExpandedToolsChange?.([...expandedTools]); }, [expandedTools, p.onExpandedToolsChange]);
  useEffect(() => {
    if (!p.toggleToolRef) return;
    p.toggleToolRef.current = toggleTool;
    return () => { if (p.toggleToolRef) p.toggleToolRef.current = null; };
  }, [toggleTool, p.toggleToolRef]);
  useEffect(() => {
    const nextToken = paginated ? (pageKey ?? '') : '__unpaginated__';
    if (appliedPageKey.current === nextToken) return;
    appliedPageKey.current = nextToken;
    const nextState = paginated && pageKey ? readPageState(project, pageKey) : { positions: {}, expanded: [], expandedTools: [] };
    savedRef.current = nextState.positions;
    setSaved(nextState.positions);
    positionsRef.current = { ...nextState.positions };
    setExpandedTools(new Set(nextState.expandedTools));
    setExpanded(new Set(nextState.expanded));
    setHeights(new Map());
    setLaid(null);
    setNodes([]);
    setDragRouting(null);
    setSelectedEdge(null);
    setCardMenu(null);
    setHover(null);
    setPin(null);
    pendingViewport.current = nextState.viewport ?? null;
    userView.current = !!nextState.viewport;
    initialized.current = !!nextState.viewport;
  }, [project, pageKey, paginated, setNodes]);
  const draftCallEdges = useMemo(() => (p.drafts ?? []).filter(d => d.kind === 'add_call' && d.fnId && d.after).map(d => ({ from: d.fnId!, to: d.after!, kind: 'call' as const, inferred: false })), [p.drafts]);
  const callOrder = useMemo(() => {
    const projectWithCalls = { functions: activeProject.functions, edges: [...activeProject.edges, ...draftCallEdges] };
    return Object.fromEntries(model.functions.map(f => [f.id, orderedCallIds(f.id, steps[f.id] ?? [], projectWithCalls)]));
  }, [model, steps, activeProject, draftCallEdges]);
  const forest = useMemo(() => {
    const protectedIds = protectedFunctionIds(
      [...progress.keys(), ...(p.focusIds ?? []), ...Object.keys(p.intents ?? {}), ...(thumbnail ? model.functions.map(f => f.id) : [])],
      [...(p.drafts ?? []), ...(p.loopState?.drafts ?? [])],
      p.loopState?.issues.flatMap(i => i.needs ?? []) ?? [],
    );
    const edges = [...activeProject.edges, ...draftCallEdges];
    const tree = buildCallForest({ ...activeProject, edges }, { visibleIds: new Set(model.functions.map(f => f.id)), protectedIds: foldTools ? protectedIds : new Set([...protectedIds, ...model.functions.map(f => f.id)]), expandedTools, callOrder, uniqueFunctions: true });
    tree.nodes.forEach(n => { n.width = BOX_WIDTH; });
    return tree;
  }, [activeProject, model, progress, p.focusIds, p.drafts, p.loopState, p.intents, expandedTools, callOrder, thumbnail, draftCallEdges, foldTools]);
  useEffect(() => {
    const pending = pendingConnection.current; if (!pending) return;
    const edge = instanceCallEdge(forest, pending.source, pending.target);
    if (edge) { pendingConnection.current = null; saveEdgeLayout(writeSides(edgeLayoutRef.current, edge.id, pending.sides)); }
  }, [forest]);
  const [laid, setLaid] = useState<ForestLayout | null>(null);
  const engine = useRef<ReturnType<typeof createElkLayout> | null>(null), layoutRequest = useRef(0);
  useEffect(() => { const instance = createElkLayout(); engine.current = instance; return () => { instance.dispose(); engine.current = null; }; }, []);
  const sizes = useMemo(() => Object.fromEntries(forest.nodes.map(n => [n.id, DEFAULT_CARD_HEIGHT])), [forest.nodes]);
  const actualSizes = useMemo(() => Object.fromEntries(forest.nodes.map(n => [n.id, { width: flowGraphs[n.fn.id] ? flowGraphs[n.fn.id].width + 32 : BOX_WIDTH, height: flowGraphs[n.fn.id] ? flowGraphs[n.fn.id].height + 104 : DEFAULT_CARD_HEIGHT }])), [forest, flowGraphs]);
  const layoutKey = useMemo(() => JSON.stringify([pageKey, forest.nodes.map(n => [n.id, n.width, sizes[n.id]]), forest.edges, layoutVersion]), [pageKey, forest, sizes, layoutVersion]);
  useEffect(() => {
    const version = ++layoutRequest.current;
    const timer = setTimeout(() => layoutGate.current.run(() => {
      if (!engine.current) return;
      void engine.current.layout(forest, sizes).then(result => {
        if (version !== layoutRequest.current) return;
        layoutGate.current.receive(() => {
          if (version !== layoutRequest.current) return;
          positionsRef.current = { ...result.positions, ...savedRef.current };
          setLaid(result);
          if (pendingLayoutSave.current) { pendingLayoutSave.current = false; savePositions([]); }
        });
      }, error => { if (version === layoutRequest.current) setErrors(old => ({ ...old, layout: String(error) })); });
    }), 60);
    return () => { clearTimeout(timer); layoutRequest.current++; };
  }, [layoutKey]);
  useEffect(() => {
    if (!laid) return;
    const visibleForestNodes = forest.nodes.filter(n => !hiddenIds.has(n.fn.id));
    const basePositions = Object.fromEntries(
      visibleForestNodes
        .map(n => [n.id, savedRef.current[n.id] ?? laid.positions[n.id]] as const)
        .filter((entry): entry is [string, [number, number]] => !!entry[1]),
    );
    const positions = resolveExpandCollisions(basePositions, actualSizes, new Set(visibleForestNodes.filter(n => expanded.has(n.fn.id)).map(n => n.id)));
    const byId = new Map(activeProject.functions.map(f => [f.id, f]));
    const spawnCreators = new Map<string, string[]>();
    for (const e of activeProject.edges) {
      if (e.kind !== 'spawn') continue;
      const name = byId.get(e.from)?.name;
      if (!name) continue;
      const list = spawnCreators.get(e.to) ?? [];
      list.push(name);
      spawnCreators.set(e.to, list);
    }
    const fresh: AnyNode[] = visibleForestNodes.filter(n => positions[n.id]).map(instance => {
      const f = instance.fn;
      const [x, y] = positions[instance.id], owner = model.colors.has(instance.tree) ? instance.tree : 'other';
      return {
        id: instance.id, type: 'function', position: { x, y }, width: actualSizes[instance.id]?.width, initialWidth: actualSizes[instance.id]?.width, initialHeight: actualSizes[instance.id]?.height,
        style: { opacity: p.filter?.threads?.length && !p.filter.threads.some(r => r === f.id || project.threadMap.groups[r]?.includes(f.id)) ? .25 : 1 },
        data: {
          expanded: expanded.has(f.id), graph: flowGraphs[f.id],
          toggle: () => { if (thumbnail) return; const next = new Set(expanded); if (next.has(f.id)) next.delete(f.id); else { next.add(f.id); if (!steps[f.id]) read(f); } setExpanded(next); persistPage({ expanded: [...next] }); },
          toggleDeep: id => setDeepOpen(old => { const next = new Set(old); if (next.has(id)) next.delete(id); else next.add(id); return next; }),
          reference: instance.reference,
          jump: () => { const n = rf.getNode(instance.primaryId); if (n) void rf.setViewport({ x: 60 - n.position.x * .9, y: 80 - n.position.y * .9, zoom: .9 }, { duration: 240 }); },
          editing: !readOnly && !thumbnail && !!p.onDraft, readOnly, colorState: p.colors?.[f.id], intent: p.intents?.[f.id],
          fn: f, storageScope: project.root, root: entryLabel(byId.get(owner), activeProject.functions), color: model.colors.get(owner)!,
          creator: (spawnCreators.get(f.id) ?? []).join('、'),
          steps: steps[f.id], error: errors[blockKey(f)], prs: progress.get(f.id),
          focus: p.highlightedIds?.has(f.id) ?? !!p.focusIds?.includes(f.id), thumbnail,
          load: () => read(f),
          pick: (step?: Step) => pickRef.current(step ? { kind: 'step', fnId: f.id, step } : { kind: 'function', fnId: f.id }),
          hover: (step?: Step | null) => setHover(step === null ? null : step ? { kind: 'step', fnId: f.id, step } : { kind: 'function', fnId: f.id }),
        },
      };
    });

    for (const d of (thumbnail ? [] : [...(p.drafts ?? []), ...(showArchived ? p.archivedDrafts ?? [] : [])]).filter(d => d.kind === 'free_card')) {
      const archived = !!(p.archivedDrafts ?? []).some(a => a.id === d.id);
      const editable = !readOnly && !thumbnail && !archived && (!p.editableDraftIds || p.editableDraftIds.includes(d.id));
      fresh.push({
        id: d.id, type: 'free', position: { x: d.x ?? 0, y: d.y ?? 0 }, style: { width: d.w ?? 280, height: d.h ?? 160 }, width: d.w ?? 280, height: d.h ?? 160, draggable: editable,
        data: { draft: d, editing: editable, archived, issueId: p.draftIssueIds?.[d.id], save: d => p.onDraft?.(d) },
      });
    }
    setNodes(old => {
      const oldMap = new Map(old.map(x => [x.id, x]));
      return fresh.map(n => {
        const previous = oldMap.get(n.id);
        if (!previous) return n;
        const sizeChanged =
          previous.width !== n.width ||
          (previous.type === 'function' && n.type === 'function' && previous.data.expanded !== n.data.expanded);
        return {
          ...previous,
          ...n,
          position: drag.current ? previous.position : n.position,
          selected: previous.selected,
          ...(sizeChanged ? {} : { measured: previous.measured }),
        };
      });
    });
    setReady(true);
  }, [laid, forest, actualSizes, layoutVersion, model, activeProject, steps, errors, saved, progress, p.highlightedIds, p.focusIds, read, readOnly, heights, p.editing, p.colors, p.intents, p.onDraft, p.drafts, p.filter, expanded, flowGraphs, showArchived, p.archivedDrafts, p.editableDraftIds, p.draftIssueIds, persistPage, hiddenIds, thumbnail, rf]);

  const expandedHandleKey = forest.nodes
    .filter(n => !hiddenIds.has(n.fn.id))
    .map(n => `${n.id}:${expanded.has(n.fn.id)}:${actualSizes[n.id]?.width ?? BOX_WIDTH}`)
    .join('|');
  useEffect(() => {
    const ids = forest.nodes.filter(n => !hiddenIds.has(n.fn.id)).map(n => n.id);
    if (!ids.length) return;
    const raf = requestAnimationFrame(() => updateNodeInternals(ids));
    return () => cancelAnimationFrame(raf);
  }, [expandedHandleKey, deepOpen, hiddenIds, updateNodeInternals]);

  useEffect(() => {
    setHeights(old => {
      const changed = nodes.filter(n => n.type === 'function' && n.measured?.height && old.get(n.id) !== n.measured.height);
      if (!changed.length) return old;
      const next = new Map(old); changed.forEach(n => next.set(n.id, n.measured!.height!));
      return next;
    });
  }, [nodes]);
  // 框架图定位：只改变视口，不改变用户布局。
  useEffect(() => {
    if (!p.selected) { lastSelected.current = null; return; }
    if (p.selected !== lastSelected.current) {
      const n = nodes.find(n => n.type === 'function' && n.data.fn.id === p.selected);
      if (n) {
        lastSelected.current = p.selected;
        userView.current = true;
        pendingViewport.current = null;
        void rf.setViewport({ x: 48 - n.position.x * .9, y: 64 - n.position.y * .9, zoom: .9 }, { duration: 200 });
      }
    }
  }, [p.selected, nodes, rf]);
  useEffect(() => {
    if (!nodes.length || !pendingViewport.current) return;
    const vp = pendingViewport.current;
    pendingViewport.current = null;
    void rf.setViewport(vp);
  }, [laid, nodes.length, rf]);
  const geometry = useMemo(
    () => edgeNodes.map(n => `${n.id}:${n.position.x}:${n.position.y}:${n.measured?.height ?? n.initialHeight}`).join('|'),
    [edgeNodes],
  );
  useEffect(() => { p.onPositionsChange?.(Object.fromEntries(edgeNodes.filter(n => n.type === 'function').map(n => [n.data.fn.id, [n.position.x, n.position.y]]))); }, [geometry, p.onPositionsChange]);
  useEffect(() => {
    if (!nodes.length || pendingViewport.current || (userView.current && !thumbnail)) return;
    const timer = setTimeout(() => { initialized.current = true; void rf.fitView({ padding: paginated && pages.length > 0 && !thumbnail ? { top: '28px', left: '6%', right: '6%', bottom: '52px' } : .1, maxZoom: thumbnail ? .8 : 1 }); }, 220);
    return () => clearTimeout(timer);
  }, [geometry, thumbnail, rf, paginated, pages.length]);
  const relayout = () => {
    if (drag.current) return;
    saveEdgeLayout({});
    userView.current = false;
    pendingViewport.current = null;
    positionsRef.current = {};
    pendingLayoutSave.current = true;
    setLayoutVersion(v => v + 1);
    setSaved({});
    savedRef.current = {};
    initialized.current = false;
    persistPage({ positions: {}, viewport: undefined });
  };
  const savePositions = (dragged: AnyNode[]) => {
    const next = finishPositions(savedRef.current, dragged);
    positionsRef.current = finishPositions(positionsRef.current, dragged);
    savedRef.current = next; setSaved(next);
    persistPage({ positions: next });
  };
  const dragBefore = useRef<Positions>({});
  const startNodeDrag = (event: MouseEvent | TouchEvent, node: AnyNode, group: AnyNode[]) => {
    setCardMenu(null);
    userView.current = true;
    drag.current = true;
    setDragRouting({ nodes, moving: new Set((group.length ? group : [node]).map(item => item.id)) });
    dragBefore.current = { ...savedRef.current, ...Object.fromEntries(nodes.map(n => [n.id, [n.position.x, n.position.y] as [number, number]])) };
    layoutGate.current.freeze();
    setHover(null);
    const ev = event as unknown as { ctrlKey?: boolean; button?: number };
    if (ev.ctrlKey && ev.button !== 2 && node.type === 'free' && node.data.editing) {
      dupDrag.current = { id: node.id, origin: { ...node.position }, target: { ...node.position }, draft: node.data.draft };
    } else {
      dupDrag.current = null;
      setDupGhost(null);
    }
  };
  const updateGuides = (next: AlignmentGuide[]) => {
    setGuides(previous => previous.length === next.length && previous.every((guide, i) => {
      const other = next[i];
      return guide.axis === other.axis && guide.value === other.value && guide.from === other.from && guide.to === other.to;
    }) ? previous : next);
  };
  const alignNode = (_: unknown, node: AnyNode, group: AnyNode[]) => {
    const box = (n: AnyNode) => ({ id: n.id, ...n.position, width: n.measured?.width ?? n.width ?? BOX_WIDTH, height: n.measured?.height ?? n.height ?? DEFAULT_CARD_HEIGHT });
    if (dupDrag.current) {
      const dup = dupDrag.current;
      const w = dup.draft.w ?? 280, h = dup.draft.h ?? 160;
      if (snap) {
        const result = snapAlignment({ id: '__dup__', x: dup.target.x, y: dup.target.y, width: w, height: h }, nodes.map(box), rf.getZoom());
        updateGuides(result.guides);
        dup.target = { ...result.position };
      }
      setDupGhost({ x: dup.target.x, y: dup.target.y, w, h, text: dup.draft.text ?? '' });
      return;
    }
    if (!snap) return; const ids = new Set((group.length ? group : [node]).map(n => n.id));
    const result = snapAlignment(box(node), nodes.filter(n => !ids.has(n.id)).map(box), rf.getZoom()); updateGuides(result.guides);
    const dx = result.position.x - node.position.x, dy = result.position.y - node.position.y;
    if (dx === 0 && dy === 0) return;
    const updates = new Map((group.length ? group : [node]).map(n => [n.id, { x: n.position.x + dx, y: n.position.y + dy }]));
    setNodes(old => old.map(n => updates.has(n.id) ? { ...n, position: updates.get(n.id)! } : n));
  };
  const restorePositions = (pos: Positions) => { savedRef.current = pos; positionsRef.current = { ...positionsRef.current, ...pos }; setSaved(pos); setNodes(old => old.map(n => pos[n.id] ? { ...n, position: { x: pos[n.id][0], y: pos[n.id][1] } } : n)); persistPage({ positions: pos }); };
  const finishNodeDrag = (_: unknown, node: AnyNode, dragged: AnyNode[]) => {
    if (dupDrag.current) {
      const dup = dupDrag.current;
      dupDrag.current = null;
      setDupGhost(null);
      setGuides([]);
      drag.current = false;
      setDragRouting(null);
      layoutGate.current.release();
      const created = duplicateFreeCardDraft(dup.draft, dup.target, crypto.randomUUID());
      if (created) p.onDraft?.(created);
      return;
    }
    const ids = new Set((dragged.length ? dragged : [node]).map(n => n.id)); const final = rf.getNodes().filter(n => ids.has(n.id));
    history.begin();
    const functions = final.filter(n => n.type !== 'free');
    if (functions.length) {
      const before = p.onReviewPageChange
        ? { ...savedRef.current, ...Object.fromEntries(functions.map(n => [n.id, dragBefore.current[n.id]])) }
        : dragBefore.current;
      savePositions(functions);
      const after = { ...savedRef.current };
      history.push({ undo: () => restorePositions(before), redo: () => restorePositions(after) });
    }
    for (const n of final) if (n.type === 'free' && n.data.editing) p.onDraft?.({ ...n.data.draft, x: n.position.x, y: n.position.y });
    history.end(); setGuides([]); drag.current = false; setDragRouting(null); layoutGate.current.release();
  };
  const routeBoxes = useMemo(() => edgeNodes.map(nodeBox), [edgeNodes]);
  const movingIds = dragRouting?.moving;
  const stationaryBoxes = useMemo(
    () => movingIds ? routeBoxes.filter(box => !movingIds.has(box.id)) : routeBoxes,
    [movingIds, routeBoxes],
  );

  // 将边的拓扑与路由计算从悬停/点选/拖动高亮状态解耦，避免每次高亮变化重跑寻路。
  const baseEdges = useMemo(() => {
    const result: (Edge<RouteData> & { callerFnId?: string })[] = [], byId = new Map(edgeNodes.map(n => [n.id, n]));
    const treeOf = new Map(forest.nodes.map(n => [n.id, n.tree]));
    const pushCall = (e: typeof forest.edges[number]) => {
      const { from, to, id, kind = 'call' } = e;
      const source = byId.get(from), targetNode = byId.get(to);
      if (source?.type !== 'function' || targetNode?.type !== 'function') return;
      const manual = readSides(edgeLayout, id), automatic = autoSides(nodeBox(source), nodeBox(targetNode));
      const sourceSide = manual.source ?? automatic.source, targetSide = manual.target ?? automatic.target;
      const manualRoute = !!manual.source || !!manual.target;
      const originalSource = laid?.positions[from], originalTarget = laid?.positions[to];
      const moved = !!originalSource && !!originalTarget && (source.position.x !== originalSource[0] || source.position.y !== originalSource[1] || targetNode.position.x !== originalTarget[0] || targetNode.position.y !== originalTarget[1]);
      const sameTree = treeOf.get(from) === treeOf.get(to);
      const naturalStraight = kind === 'then'
        ? (automatic.source === 'bottom' && automatic.target === 'top')
        : (automatic.source === 'right' && automatic.target === 'left');
      const useDefaultPorts = !manualRoute && !moved && sameTree && naturalStraight;
      const callerFnId = e.callerFnId ?? source.data.fn.id;
      const draft = !!e.draft || !!p.drafts?.some(d => d.kind === 'add_call' && d.fnId === callerFnId && d.after === targetNode.data.fn.id);
      const isThen = kind === 'then';
      const defaultSourceHandle = isThen ? 'source:bottom' : 'access';
      const defaultTargetHandle = isThen ? 'target:top' : 'head';
      result.push({
        id, source: from, target: to, callerFnId,
        sourceHandle: useDefaultPorts ? defaultSourceHandle : `source:${sourceSide}`,
        targetHandle: useDefaultPorts ? defaultTargetHandle : `target:${targetSide}`,
        type: 'call', reconnectable: !readOnly && !thumbnail,
        data: { kind, dragPreview: false, boxes: routeBoxes, offset: 0, draft, dim: !!p.filter?.threads?.length && !p.filter.threads.some(r => r === source.data.fn.id || project.threadMap.groups[r]?.includes(source.data.fn.id)) },
      });
    };
    forest.edges.forEach(pushCall);

    // 展开后，调用虚线落在对应步骤（包括左向/右向出口）；兄弟顺序实线继续保留。
    const allCallEdges = [...activeProject.edges, ...draftCallEdges];
    for (const from of edgeNodes) if (from.type === 'function' && expanded.has(from.data.fn.id)) {
      const caller = from.data.fn, graph = flowGraphs[caller.id]; if (!graph) continue;
      const seenTargets = new Set<string>();
      for (const call of allCallEdges) {
        if (call.kind !== 'call' || call.from !== caller.id || seenTargets.has(call.to)) continue;
        seenTargets.add(call.to);
        const target = edgeNodes.find(n => n.type === 'function' && n.data.fn.id === call.to);
        if (!target || target.type !== 'function') continue;
        const targetNames = new Set([target.data.fn.id, target.data.fn.name, target.data.fn.qual]);
        let step = graph.items.find(i => i.step?.calls.some(name => targetNames.has(name)));
        if (!step) {
          const matchedStep = flattenSteps(steps[caller.id] ?? []).find(s => s.calls.some(name => targetNames.has(name)));
          if (matchedStep) step = visibleFlowStep(graph, matchedStep.id);
        }
        if (!step) continue;
        const existing = result.find(e => e.source === from.id && e.target === target.id && e.data?.kind === 'call');
        const edgeId = existing?.id ?? `expanded-call:${from.id}:${target.id}`;
        const manual = readSides(edgeLayout, edgeId);
        const stepBox = expandedStepBox(nodeBox(from), step);
        const targetBox = nodeBox(target);
        const sides = autoSides(stepBox, targetBox, true);
        const sourceSide = (manual.source === 'left' || manual.source === 'right') ? manual.source : sides.source;
        const targetSide = manual.target ?? sides.target;
        const sHandle = stepSourceHandle(step.id, sourceSide);
        const tHandle = `target:${targetSide}`;
        if (existing) {
          existing.sourceHandle = sHandle;
          existing.targetHandle = tHandle;
          existing.zIndex = 5;
          existing.reconnectable = !readOnly && !thumbnail;
        } else {
          const draft = !!p.drafts?.some(d => d.kind === 'add_call' && d.fnId === caller.id && d.after === target.data.fn.id);
          result.push({
            id: edgeId, source: from.id, target: target.id, callerFnId: caller.id,
            sourceHandle: sHandle, targetHandle: tHandle,
            type: 'call', zIndex: 5, reconnectable: !readOnly && !thumbnail,
            data: { kind: 'call', dragPreview: false, boxes: routeBoxes, offset: 0, draft },
          });
        }
      }
    }

    const resolveEndpoint = (id: string | undefined) => {
      if (!id) return undefined;
      const free = byId.get(id);
      if (free?.type === 'free') return { node: free, box: nodeBox(free), stepId: undefined as string | undefined };
      const fnNode = edgeNodes.find(n => n.type === 'function' && (id === n.data.fn.id || id.startsWith(n.data.fn.id + ':')));
      if (fnNode?.type !== 'function') return undefined;
      const step = expanded.has(fnNode.data.fn.id) ? visibleFlowStep(flowGraphs[fnNode.data.fn.id], id) : undefined;
      return { node: fnNode, box: step ? expandedStepBox(nodeBox(fnNode), step) : nodeBox(fnNode), stepId: step?.id };
    };
    for (const d of [...(p.drafts ?? []), ...(showArchived ? p.archivedDrafts ?? [] : [])]) {
      if (d.kind !== 'free_link') continue;
      const a = resolveEndpoint(d.from), b = resolveEndpoint(d.to);
      if (!a || !b) continue;
      const automatic = autoSides(a.box, b.box, !!a.stepId);
      const manual = readSides(edgeLayout, d.id);
      const savedSides = freeLinkSides(d);
      const sSide = a.stepId
        ? ((manual.source === 'left' || manual.source === 'right') ? manual.source : d.fromSide ? (d.fromSide === 'left' ? 'left' : 'right') : (automatic.source === 'left' ? 'left' : 'right'))
        : (manual.source ?? (d.fromSide ? savedSides.source : automatic.source));
      const tSide = b.stepId
        ? ((manual.target === 'left' || manual.target === 'right') ? manual.target : d.toSide ? (d.toSide === 'right' ? 'right' : 'left') : (automatic.target === 'right' ? 'right' : 'left'))
        : (manual.target ?? (d.toSide ? savedSides.target : automatic.target));
      const sHandle = a.stepId ? stepSourceHandle(a.stepId, sSide === 'left' ? 'left' : 'right') : `source:${sSide}`;
      const tHandle = b.stepId ? stepTargetHandle(b.stepId, tSide === 'right' ? 'right' : 'left') : `target:${tSide}`;
      result.push({
        id: d.id, source: a.node.id, target: b.node.id,
        sourceHandle: sHandle, targetHandle: tHandle,
        type: 'call', zIndex: 5, reconnectable: !readOnly && !thumbnail,
        data: { dragPreview: false, boxes: routeBoxes, offset: 0, draft: true },
      });
    }
    return filterCanvasElements(edgeNodes, result, hiddenIds).edges;
  }, [activeProject, edgeNodes, steps, p.drafts, draftCallEdges, forest, laid, edgeLayout, readOnly, thumbnail, routeBoxes, expanded, flowGraphs, p.filter, showArchived, p.archivedDrafts, hiddenIds, project.threadMap.groups]);

  // PCB 高亮：拖动、点击或悬停卡片时，所有与之相连的边高亮并置顶，无关连线淡出。
  const activeHighlightIds = useMemo(() => {
    const ids = new Set<string>();
    if (movingIds && movingIds.size > 0) {
      movingIds.forEach(id => ids.add(id));
      return ids;
    }
    if (hover && hover.kind !== 'variable') {
      for (const n of nodes) if (n.type === 'function' && n.data.fn.id === hover.fnId) ids.add(n.id);
      return ids;
    }
    for (const n of nodes) if (n.selected) ids.add(n.id);
    if (pin && pin.kind !== 'variable') {
      for (const n of nodes) if (n.type === 'function' && n.data.fn.id === pin.fnId) ids.add(n.id);
    }
    if (p.selected) {
      for (const n of nodes) if (n.type === 'function' && n.data.fn.id === p.selected) ids.add(n.id);
    }
    return ids;
  }, [movingIds, hover, pin, p.selected, nodes]);

  const edges = useMemo<Edge<RouteData>[]>(() => {
    const hasFocus = activeHighlightIds.size > 0;
    return baseEdges.map(e => {
      const isThen = e.data?.kind === 'then';
      const isSelected = selectedEdge === e.id;
      const highlight = activeHighlightIds.has(e.source) || activeHighlightIds.has(e.target);
      const dimmedByFocus = hasFocus && !highlight;
      const activeVisual = highlight || isSelected;
      const dragPreview = !!movingIds && (movingIds.has(e.source) || movingIds.has(e.target));
      const markerColor = activeVisual
        ? '#1d4ed8'
        : e.data?.draft ? '#477dc0'
        : isThen ? '#9aa8b8' : '#8291a3';
      return {
        ...e,
        selected: isSelected,
        zIndex: activeVisual ? 20 : e.zIndex,
        className: activeVisual ? 'fw-edge-pcb-active' : undefined,
        markerEnd: { type: MarkerType.ArrowClosed, width: isThen ? 7 : 10, height: isThen ? 7 : 10, color: markerColor },
        data: {
          ...e.data!,
          dragPreview,
          boxes: dragPreview ? stationaryBoxes : routeBoxes,
          highlight,
          dimmedByFocus,
        },
      };
    });
  }, [baseEdges, activeHighlightIds, selectedEdge, movingIds, stationaryBoxes, routeBoxes]);

  const highlightState = useMemo<HighlightState>(() => {
    const neighborIds = new Set<string>();
    if (activeHighlightIds.size > 0) {
      for (const e of baseEdges) {
        if (activeHighlightIds.has(e.source)) neighborIds.add(e.target);
        if (activeHighlightIds.has(e.target)) neighborIds.add(e.source);
      }
    }
    const pickedFnId = p.selected ?? (pin && pin.kind !== 'variable' ? pin.fnId : null);
    return { activeIds: activeHighlightIds, neighborIds, pickedFnId };
  }, [activeHighlightIds, baseEdges, p.selected, pin]);

  const newFreeCard = useCallback(() => {
    if (readOnly || thumbnail || !p.onDraft) return;
    const rect = frameRef.current?.getBoundingClientRect();
    if (!rect) return;
    const point = rf.screenToFlowPosition({ x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 });
    p.onDraft({ id: crypto.randomUUID(), kind: 'free_card', text: '', x: point.x - 140, y: point.y - 80, w: 280, h: 160 });
  }, [readOnly, thumbnail, p.onDraft, rf]);
  const startToolbarDrag = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0 || readOnly || thumbnail || !p.onDraft) return;
    const pointerId = e.pointerId, startX = e.clientX, startY = e.clientY;
    let dragging = false;
    const stop = () => {
      window.removeEventListener('pointermove', onMove, true);
      window.removeEventListener('pointerup', onUp, true);
      window.removeEventListener('pointercancel', onCancel, true);
      window.removeEventListener('keydown', onKey, true);
      setToolbarGhost(null);
    };
    const updateGhost = (clientX: number, clientY: number) => {
      const rect = frameRef.current?.getBoundingClientRect();
      if (!rect) return;
      const zoom = rf.getZoom(), w = 280 * zoom, h = 160 * zoom;
      setToolbarGhost({ left: clientX - rect.left - w / 2, top: clientY - rect.top - h / 2, w, h });
    };
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== pointerId) return;
      if (!dragging) {
        if (Math.hypot(ev.clientX - startX, ev.clientY - startY) < TOOLBAR_DRAG_THRESHOLD_PX) return;
        dragging = true;
        setMenu(null);
      }
      updateGhost(ev.clientX, ev.clientY);
    };
    const finish = (ev: PointerEvent, commit: boolean) => {
      if (ev.pointerId !== pointerId) return;
      stop();
      if (!dragging) return;
      suppressNewCardClick.current = true;
      setTimeout(() => { suppressNewCardClick.current = false; }, 0);
      if (!commit) return;
      const paneRect = frameRef.current?.getBoundingClientRect();
      if (!paneRect) return;
      const toolbarRect = newCardBtnRef.current?.closest('.fw-toolbar')?.getBoundingClientRect() ?? null;
      if (!isPointInsidePane({ x: ev.clientX, y: ev.clientY }, paneRect, toolbarRect)) return;
      userView.current = true;
      const flowPt = rf.screenToFlowPosition({ x: ev.clientX, y: ev.clientY });
      p.onDraft?.({ id: crypto.randomUUID(), kind: 'free_card', text: '', ...freeCardFromDrop(flowPt) });
    };
    const onUp = (ev: PointerEvent) => finish(ev, true);
    const onCancel = (ev: PointerEvent) => finish(ev, false);
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return;
      stop();
      if (dragging) {
        suppressNewCardClick.current = true;
        setTimeout(() => { suppressNewCardClick.current = false; }, 0);
      }
    };
    window.addEventListener('pointermove', onMove, true);
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('pointercancel', onCancel, true);
    window.addEventListener('keydown', onKey, true);
  };
  useEffect(() => { window.addEventListener('vibec:canvas-new-free-card', newFreeCard); return () => window.removeEventListener('vibec:canvas-new-free-card', newFreeCard); }, [newFreeCard]);
  useEffect(() => {
    let lastPoint: { x: number; y: number } | null = null;
    const stopPan = () => {
      if (!lastPoint) return;
      lastPoint = null;
      frameRef.current?.classList.remove('is-panning');
      if (paginated && !readOnly && !thumbnail) persistPageRef.current({ viewport: rf.getViewport() });
    };
    const startPan = (event: MouseEvent) => {
      lastPoint = { x: event.clientX, y: event.clientY };
      comboPanned.current = true;
      suppressContextMenu.current = true;
      setCardMenu(null);
      userView.current = true;
      setHover(null);
      frameRef.current?.classList.add('is-panning');
    };
    // 已按住左键时，右键按下和松开通过鼠标事件捕获。
    const onMouseDown = (event: MouseEvent) => {
      if (!drag.current || event.button !== 2) return;
      event.preventDefault();
      startPan(event);
    };
    const onPointerMove = (event: PointerEvent) => {
      if (!drag.current || !(event.buttons & 2)) return;
      if (!lastPoint) {
        startPan(event);
        return;
      }
      const x = event.clientX - lastPoint.x;
      const y = event.clientY - lastPoint.y;
      lastPoint = { x: event.clientX, y: event.clientY };
      if (!x && !y) return;
      const viewport = rf.getViewport();
      void rf.setViewport({ ...viewport, x: viewport.x + x, y: viewport.y + y });
    };
    const onMouseUp = (event: MouseEvent) => {
      if (!lastPoint) return;
      stopPan();
      // D3 会用任何 mouseup 结束节点拖动。松开右键时保留仍按住的左键。
      if (event.button === 2 && (event.buttons & 1)) event.stopImmediatePropagation();
    };
    window.addEventListener('mousedown', onMouseDown, true);
    window.addEventListener('pointermove', onPointerMove, true);
    window.addEventListener('mouseup', onMouseUp, true);
    window.addEventListener('pointercancel', stopPan, true);
    window.addEventListener('blur', stopPan);
    return () => {
      window.removeEventListener('mousedown', onMouseDown, true);
      window.removeEventListener('pointermove', onPointerMove, true);
      window.removeEventListener('mouseup', onMouseUp, true);
      window.removeEventListener('pointercancel', stopPan, true);
      window.removeEventListener('blur', stopPan);
      stopPan();
    };
  }, [paginated, readOnly, thumbnail, rf]);

  const visibleFnCount = nodes.filter(n => n.type === 'function').length;
  const frameRect = dupGhost ? frameRef.current?.getBoundingClientRect() : null;
  const dupPos = dupGhost && frameRect ? rf.flowToScreenPosition({ x: dupGhost.x, y: dupGhost.y }) : null;
  const zoom = dupGhost ? rf.getZoom() : 1;

  return (
    <div
      ref={frameRef}
      className={`framework ${thumbnail ? 'thumbnail' : `lod-${lod}`} ${ready ? 'is-ready' : ''} ${dragRouting ? 'is-dragging' : ''} ${isConnecting ? 'is-connecting' : ''}`}
      style={{ height: p.height ?? '100%' }}
      onContextMenu={e => {
        e.preventDefault();
        suppressContextMenu.current = false;
        comboPanned.current = false;
        setCardMenu(null);
      }}
      onPointerDownCapture={e => {
        if (e.button === 0 && !(e.target as HTMLElement).closest('input,textarea,button,[contenteditable=true]')) e.currentTarget.focus({ preventScroll: true });
        if (e.button !== 2 || drag.current) return;
        e.preventDefault();
        suppressContextMenu.current = false;
        comboPanned.current = false;
        pan.current = { pointer: e.pointerId, x: e.clientX, y: e.clientY, viewport: rf.getViewport(), moved: false };
      }}
      onPointerMoveCapture={e => {
        const start = pan.current;
        if (!start || start.pointer !== e.pointerId) return;
        const dx = e.clientX - start.x;
        const dy = e.clientY - start.y;
        if (!start.moved) {
          if (Math.hypot(dx, dy) <= RIGHT_PAN_THRESHOLD_PX) return;
          start.moved = true;
          userView.current = true;
          setHover(null);
          setCardMenu(null);
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {
            /* 指针已释放时忽略 */
          }
          e.currentTarget.classList.add('is-panning');
        }
        e.preventDefault();
        void rf.setViewport({ ...start.viewport, x: start.viewport.x + dx, y: start.viewport.y + dy });
      }}
      onPointerUpCapture={e => {
        const current = pan.current;
        if (!current || current.pointer !== e.pointerId) return;
        pan.current = null;
        if (current.moved) {
          suppressContextMenu.current = true;
          if (paginated && !readOnly && !thumbnail) persistPage({ viewport: rf.getViewport() });
        }
        if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
        e.currentTarget.classList.remove('is-panning');
      }}
      onLostPointerCapture={e => {
        const current = pan.current;
        if (!current || current.pointer !== e.pointerId) return;
        if (current.moved) suppressContextMenu.current = true;
        pan.current = null;
        e.currentTarget.classList.remove('is-panning');
      }}
      onDoubleClick={e => { if (readOnly || thumbnail || !p.onDraft || !(e.target as HTMLElement).closest('.react-flow__pane')) return; const point = rf.screenToFlowPosition({ x: e.clientX, y: e.clientY }); p.onDraft({ id: crypto.randomUUID(), kind: 'free_card', text: '', x: point.x, y: point.y, w: 280, h: 160 }); }}
      tabIndex={0}
      onKeyDown={e => { if ((e.target as HTMLElement).closest('input,textarea,[contenteditable=true]')) return; if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); e.shiftKey ? history.redo() : history.undo(); } if ((e.key === 'Delete' || e.key === 'Backspace') && p.onRemoveDrafts) { const ids = nodes.filter(n => n.selected && n.type === 'free' && n.data.editing).map(n => n.id); if (selectedEdge && p.drafts?.some(d => d.id === selectedEdge) && (!p.editableDraftIds || p.editableDraftIds.includes(selectedEdge))) ids.push(selectedEdge); if (ids.length) { e.preventDefault(); p.onRemoveDrafts(ids); } } }}
      data-layout-ms={laid?.elapsed}
      data-instances={forest.nodes.length}
      aria-label={thumbnail ? '框架图缩略图' : '函数框架图'}
    >
      <LodContext.Provider value={thumbnail ? 'full' : lod}>
      <HighlightContext.Provider value={highlightState}>
      <ReactFlow
        proOptions={{ hideAttribution: true }}
        nodes={nodes} edges={edges} nodeTypes={nodeTypes} edgeTypes={edgeTypes} onNodesChange={onNodesChange}
        onlyRenderVisibleElements={!thumbnail} defaultViewport={{ x: 8, y: 5, zoom: .9 }} minZoom={.035} maxZoom={2}
        nodesDraggable={!readOnly && !thumbnail} nodesConnectable={!readOnly && !thumbnail && !!p.onDraft}
        connectionMode={ConnectionMode.Loose} connectionRadius={28} edgesReconnectable={!readOnly && !thumbnail} reconnectRadius={20}
        onConnectStart={() => setIsConnecting(true)}
        onConnect={connect}
        onReconnectStart={(_, edge) => { reconnecting.current = edge; setIsConnecting(true); }}
        onReconnect={reconnect}
        onReconnectEnd={(event, edge, handleType, connectionState) => {
          const prev = reconnecting.current;
          reconnecting.current = null;
          setIsConnecting(false);
          if (readOnly || thumbnail || !prev || connectionState?.isValid) return;
          const point = 'clientX' in event ? event : event.changedTouches[0];
          const el = document.elementFromPoint(point.clientX, point.clientY);
          const nodeEl = el?.closest('.react-flow__node-function, .react-flow__node-free');
          const id = nodeEl?.getAttribute('data-id');
          const expectedId = handleType === 'source' ? edge.source : edge.target;
          if (!id || id !== expectedId) return;
          const targetNode = nodeMap.get(id);
          if (!targetNode) return;
          const flowPt = rf.screenToFlowPosition({ x: point.clientX, y: point.clientY });
          const existingHandle = handleType === 'source' ? edge.sourceHandle : edge.targetHandle;
          let side = closestSide(nodeBox(targetNode), flowPt);
          if (existingHandle?.startsWith('step-')) {
            const box = nodeBox(targetNode);
            side = flowPt.x < box.x + box.width / 2 ? 'left' : 'right';
          }
          const current = readSides(edgeLayoutRef.current, edge.id);
          const endKey = handleType === 'source' ? 'source' : 'target';
          if (current[endKey] !== side) changeEdgeLayout(writeSides(edgeLayoutRef.current, edge.id, { ...current, [endKey]: side }));
        }}
        isValidConnection={c => reconnecting.current ? c.source === reconnecting.current.source && c.target === reconnecting.current.target : c.source !== c.target && nodes.some(n => n.id === c.source && (n.type === 'function' || (n.type === 'free' && n.data.editing))) && nodes.some(n => n.id === c.target && (n.type === 'function' || (n.type === 'free' && n.data.editing)))}
        onConnectEnd={(event, state) => {
          setIsConnecting(false);
          if (reconnecting.current || state.isValid || !state.fromNode) return;
          if (state.fromNode.type === 'free' && !state.fromNode.data?.editing) return;
          const point = 'clientX' in event ? event : event.changedTouches[0];
          const el = document.elementFromPoint(point.clientX, point.clientY);
          const id = el?.closest('.react-flow__node-function, .react-flow__node-free')?.getAttribute('data-id');
          if (!id || id === state.fromNode.id) return;
          const targetNode = nodeMap.get(id);
          if (!targetNode || (targetNode.type === 'free' && !targetNode.data.editing)) return;
          const flowPt = rf.screenToFlowPosition({ x: point.clientX, y: point.clientY });
          const tSide = closestSide(nodeBox(targetNode), flowPt);
          const stepHandle = el?.closest('.fw-flow-step')?.querySelector<HTMLElement>('.react-flow__handle')?.getAttribute('data-handleid');
          const targetHandle = stepHandle && stepHandle.startsWith('step-')
            ? stepTargetHandle(stepHandle.slice(stepHandle.indexOf(':') + 1), tSide === 'right' ? 'right' : 'left')
            : `target:${tSide}`;
          connect({ source: state.fromNode.id, target: id, sourceHandle: state.fromHandle?.id ?? null, targetHandle });
        }}
        onEdgeClick={(_, edge) => setSelectedEdge(edge.id)} onEdgeDoubleClick={(_, edge) => { if (!readOnly && !thumbnail) restoreEdge(edge.id); }}
        onNodeContextMenu={(event, node) => {
          event.preventDefault();
          event.stopPropagation();
          const allow = shouldOpenContextMenuAfterPan({
            distancePx: suppressContextMenu.current ? RIGHT_PAN_THRESHOLD_PX + 1 : 0,
            comboPanned: comboPanned.current,
          });
          suppressContextMenu.current = false;
          comboPanned.current = false;
          if (!allow || readOnly || thumbnail || node.type !== 'function' || !p.onHideFunction) {
            setCardMenu(null);
            return;
          }
          setCardMenu({
            x: event.clientX,
            y: event.clientY,
            items: [
              {
                label: '隐藏卡片',
                icon: MI.eyeOff,
                onClick: () => p.onHideFunction!(node.data.fn.id),
              },
            ],
          });
        }}
        deleteKeyCode={null} zoomOnDoubleClick={false} panOnDrag={false} selectionOnDrag={!readOnly && !thumbnail} selectionMode={SelectionMode.Partial} paneDragThreshold={4}
        onMoveStart={e => { if (e) userView.current = true; setCardMenu(null); }}
        onMoveEnd={(e, viewport) => { if (e && paginated && !readOnly && !thumbnail) persistPage({ viewport }); }}
        onPaneClick={() => { setSelectedEdge(null); setCardMenu(null); setPin(null); p.onSelect?.(null); }}
        onNodeDragStart={startNodeDrag} onNodeDrag={alignNode} onNodeDragStop={finishNodeDrag}
        onSelectionDragStart={(e, group) => { if (group.length) startNodeDrag(e as unknown as MouseEvent, group[0], group); }}
        onSelectionDrag={(e, group) => { if (group.length) alignNode(e, group[0], group); }}
        onSelectionDragStop={(e, group) => { if (group.length) finishNodeDrag(e, group[0], group); }}
      >
        <ZoomLodWatcher onChange={setLod} />
        {dots && lod !== 'minimal' && <Background gap={20} size={.6} color="#e9e9e9" />}
        {!thumbnail && <Panel position="center-right" className="fw-toolbar nodrag nopan">
          <button ref={newCardBtnRef} className="fw-new-card" title="新建自由卡片（可拖到画布空地）" aria-label="新建自由卡片" disabled={readOnly || !p.onDraft} onPointerDown={startToolbarDrag} onClick={() => { if (suppressNewCardClick.current) return; newFreeCard(); }}>＋</button>
          <button title="画布设置" aria-label="画布设置" onClick={() => setMenu(menu === 'settings' ? null : 'settings')}>⚙</button>
          <div><button title="放大" aria-label="放大" onClick={() => { userView.current = true; void rf.zoomIn(); }}>＋</button><button title="重置缩放" aria-label="重置缩放" onClick={() => { userView.current = true; void rf.zoomTo(1); }}>↻</button><button title="适应视图" aria-label="适应视图" onClick={() => void fitCanvas()}>⛶</button><button title="缩小" aria-label="缩小" onClick={() => { userView.current = true; void rf.zoomOut(); }}>−</button></div>
          <div><button title="撤销" aria-label="撤销" disabled={!history.canUndo()} onClick={history.undo}>↶</button><button title="重做" aria-label="重做" disabled={!history.canRedo()} onClick={history.redo}>↷</button></div>
          <button title="快捷键说明" aria-label="快捷键说明" onClick={() => setMenu(menu === 'help' ? null : 'help')}>?</button>
        </Panel>}
        {menu && <Panel position="center-right" className="fw-tool-popover nodrag nopan nowheel">
          <button className="fw-pop-close" aria-label="关闭画布菜单" onClick={() => setMenu(null)}>×</button>
          {menu === 'help' ? <><strong>快捷键与操作</strong><dl><dt>选中 / 多选</dt><dd>单击 / 空白处左键拉框</dd><dt>平移 / 缩放</dt><dd>右键拖动 / 滚轮</dd><dt>新建自由卡片</dt><dd>点击或拖放 ＋ / 双击空白处</dd><dt>复制自由卡片</dt><dd>Ctrl + 左键拖动</dd><dt>展开函数</dt><dd>双击卡片 / 右上角 ＋</dd><dt>撤销 / 重做</dt><dd>Ctrl+Z / Ctrl+Shift+Z</dd><dt>删除草稿卡片与连线</dt><dd>Delete</dd></dl></> : <><strong>画布设置</strong><label>背景色<input aria-label="画布背景色" type="color" value={settings['canvas.background']} onChange={e => { void updateSetting('canvas.background', e.target.value).catch(error => setErrors(old => ({ ...old, layout: String(error) }))); }} /></label><label><input type="checkbox" checked={snap} onChange={e => setSnap(e.target.checked)} />吸附对齐</label><label><input type="checkbox" checked={dots} onChange={e => setDots(e.target.checked)} />显示点阵</label><label><input type="checkbox" checked={foldTools} onChange={e => setFoldTools(e.target.checked)} />折叠纯工具叶函数</label><button onClick={() => { relayout(); setMenu(null); }}>重新排版</button><label><input type="checkbox" checked={showArchived} onChange={e => setShowArchived(e.target.checked)} />查看已归档自由卡片（{p.archivedDrafts?.filter(d => d.kind === 'free_card').length ?? 0}）</label></>}
        </Panel>}
        {selectedEdge && !readOnly && !thumbnail && <Panel position="top-right"><button className="fw-reset-edge nodrag nopan" onClick={() => restoreEdge(selectedEdge)}>恢复自动</button></Panel>}
        {errors.layout && (
          <Panel position="top-left" className="fw-top-left">
            <span className="fw-layout-error" role="alert">布局保存失败：{errors.layout}</span>
          </Panel>
        )}
      </ReactFlow>
      </HighlightContext.Provider>
      </LodContext.Provider>
      {toolbarGhost && (
        <div
          className="fw-drag-ghost"
          style={{ left: toolbarGhost.left, top: toolbarGhost.top, width: toolbarGhost.w, height: toolbarGhost.h }}
          aria-hidden="true"
        >
          <span>新建自由卡片</span>
        </div>
      )}
      {dupGhost && frameRect && dupPos && (
        <div
          className="fw-drag-ghost fw-dup-ghost"
          style={{ left: dupPos.x - frameRect.left, top: dupPos.y - frameRect.top, width: dupGhost.w * zoom, height: dupGhost.h * zoom }}
          aria-hidden="true"
        >
          <span>{dupGhost.text || '自由卡片副本'}</span>
        </div>
      )}
      {!!guides.length && <svg className="fw-alignment" aria-hidden="true">{guides.map((g, i) => { const a = rf.flowToScreenPosition(g.axis === 'x' ? { x: g.value, y: g.from } : { x: g.from, y: g.value }), b = rf.flowToScreenPosition(g.axis === 'x' ? { x: g.value, y: g.to } : { x: g.to, y: g.value }), r = frameRef.current!.getBoundingClientRect(); return <line key={i} x1={a.x - r.left} y1={a.y - r.top} x2={b.x - r.left} y2={b.y - r.top} />; })}</svg>}
      {!model.functions.length && <div className="fw-empty">当前筛选没有匹配的函数</div>}
      {model.functions.length > 0 && visibleFnCount === 0 && ready && (
        <div className="fw-empty">当前视图卡片已全部隐藏，可在左侧栏「线程与调用」或页面隐藏列表中恢复</div>
      )}
      {cardMenu && <ContextMenu {...cardMenu} portalRoot={frameRef.current?.closest<HTMLDialogElement>('dialog[open]') ?? undefined} onClose={() => setCardMenu(null)} />}
    </div>
  );
}
export default function Framework(p: FrameworkProps) { return <ReactFlowProvider><Inner key={p.project.root} {...p} /></ReactFlowProvider>; }
