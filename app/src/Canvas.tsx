import {
  Background,
  BackgroundVariant,
  Controls,
  Panel,
  ReactFlow,
  ReactFlowProvider,
  useNodesInitialized,
  useNodesState,
  useReactFlow,
  type Edge,
} from "@xyflow/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, type ProjectView } from "./api";
import FunctionCard from "./FunctionCard";
import { build, layout, toFlowEdges, viewKey, type CardNode, type Index, type ViewSpec } from "./views";

const nodeTypes = { card: FunctionCard };

interface Props {
  project: ProjectView;
  ix: Index;
  spec: ViewSpec;
  selected: string | null;
  onSelect: (id: string) => void;
  onFocus: (id: string) => void;
}

function Inner({ project, ix, spec, selected, onSelect, onFocus }: Props) {
  const [nodes, setNodes, onNodesChange] = useNodesState<CardNode>([]);
  const [edges, setEdges] = useState<Edge[]>([]);
  const rf = useReactFlow<CardNode>();
  const initialized = useNodesInitialized();
  const key = viewKey(spec);
  const built = useMemo(() => build(project, ix, spec), [project, ix, spec]);
  const gen = useRef(0);
  const measured = useRef(-1);
  const lastKey = useRef("");
  const [savedLocal, setSavedLocal] = useState<Record<string, Record<string, [number, number]>>>({});

  const saved = savedLocal[key] ?? project.layout.views[key] ?? {};

  // 第一轮：估算尺寸布局
  useEffect(() => {
    let cancel = false;
    const g = ++gen.current;
    layout(built, new Map()).then((pos) => {
      if (cancel) return;
      setNodes(
        built.nodes.map((n) => ({
          id: n.id,
          type: "card",
          data: n.data,
          selected: n.id === selected,
          position: saved[n.id] ? { x: saved[n.id][0], y: saved[n.id][1] } : (pos.get(n.id) ?? { x: 0, y: 0 }),
        })),
      );
      setEdges(toFlowEdges(built.edges));
      measured.current = -g; // 等待第二轮
    });
    return () => {
      cancel = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [built]);

  // 第二轮：用真实渲染尺寸重新布局（用户拖过的节点不动）
  useEffect(() => {
    if (!initialized || measured.current !== -gen.current) return;
    const g = gen.current;
    measured.current = g;
    const sizes = new Map(rf.getNodes().map((n) => [n.id, { width: n.measured?.width ?? 300, height: n.measured?.height ?? 120 }]));
    layout(built, sizes).then((pos) => {
      if (gen.current !== g) return;
      setNodes((ns) => ns.map((n) => (saved[n.id] ? n : { ...n, position: pos.get(n.id) ?? n.position })));
      if (lastKey.current !== key) {
        lastKey.current = key;
        requestAnimationFrame(() => {
          const focus = spec.mode === "call" ? rf.getNode(spec.focus) : undefined;
          if (focus && built.nodes.length > 14) {
            rf.setCenter(focus.position.x + 300, focus.position.y + 120, { zoom: 0.85, duration: 250 });
          } else {
            rf.fitView({ padding: 0.08, duration: 250, maxZoom: 1.1 });
          }
        });
      }
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialized, nodes.length]);

  useEffect(() => {
    setNodes((ns) => ns.map((n) => (n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected, setNodes]);

  const persist = () => {
    const positions: Record<string, [number, number]> = {};
    for (const n of rf.getNodes()) positions[n.id] = [Math.round(n.position.x), Math.round(n.position.y)];
    setSavedLocal((s) => ({ ...s, [key]: positions }));
    api.saveLayout(key, positions).catch(console.error);
  };

  const resetLayout = () => {
    setSavedLocal((s) => ({ ...s, [key]: {} }));
    api.saveLayout(key, {}).catch(console.error);
    layout(built, new Map(rf.getNodes().map((n) => [n.id, { width: n.measured?.width ?? 300, height: n.measured?.height ?? 120 }]))).then((pos) => {
      setNodes((ns) => ns.map((n) => ({ ...n, position: pos.get(n.id) ?? n.position })));
      requestAnimationFrame(() => rf.fitView({ padding: 0.08, duration: 250, maxZoom: 1.1 }));
    });
  };

  const pinned = Object.keys(saved).length > 0;

  return (
    <ReactFlow
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(_, n) => onSelect(n.id)}
      onNodeDoubleClick={(_, n) => onFocus(n.id)}
      onNodeDragStop={persist}
      nodesConnectable={false}
      edgesFocusable={false}
      minZoom={0.1}
      maxZoom={2}
      proOptions={{ hideAttribution: true }}
    >
      <Background variant={BackgroundVariant.Dots} gap={24} size={1} color="#d4d4d4" />
      <Controls showInteractive={false} position="bottom-left" />
      <Panel position="top-right" className="legend">
        <div><i className="lg lg-call" />调用</div>
        <div><i className="lg lg-guess" />推测调用</div>
        <div><i className="lg lg-spawn" />启动线程</div>
        <div><i className="lg lg-shared" />共享对象</div>
        <div><i className="lg lg-flow" />AI 推断数据流</div>
        <button className="btn-text" onClick={resetLayout} title="丢弃手动拖拽的位置，重新自动排版">
          {pinned ? "重置布局 ·已固定" : "重新布局"}
        </button>
      </Panel>
    </ReactFlow>
  );
}

export default function Canvas(p: Props) {
  return (
    <ReactFlowProvider>
      <Inner {...p} />
    </ReactFlowProvider>
  );
}
