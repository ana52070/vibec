import { useEffect, useMemo, useRef, useState } from 'react';
import type { LoopState } from '../api';
import { layoutTree, type TreeSelection } from './treeLayout';
import { Empty } from './ui';

export default function GitTree({ state, selected, onSelect }: { state: LoopState; selected: TreeSelection | null; onSelect: (s: TreeSelection) => void }) {
  const tree = useMemo(() => layoutTree(state), [state]);
  const svg = useRef<SVGSVGElement>(null), drag = useRef<{ x: number; y: number; px: number; py: number } | null>(null);
  const [camera, setCamera] = useState({ x: 24, y: 24, scale: 1 }), [legend, setLegend] = useState(true);
  // 适应视图：不缩到看不清（最小 0.7）；树比视口宽时贴右对齐，优先露出最新的提交
  const fit = () => {
    const box = svg.current?.getBoundingClientRect(); if (!box || !box.width) return;
    // 窄窗口下详情面板叠在树右侧，适应视图时把它让出来
    const cover = svg.current?.closest('.loop-columns')?.querySelector('.loop-detail');
    const overlay = cover && getComputedStyle(cover).position === 'absolute' ? cover.getBoundingClientRect().width : 0;
    const r = { width: box.width - overlay, height: box.height };
    const scale = Math.min(1.15, Math.max(.7, Math.min((r.width - 48) / tree.width, (r.height - 96) / tree.height)));
    const w = tree.width * scale, h = tree.height * scale;
    setCamera({ x: w <= r.width - 48 ? (r.width - w) / 2 : r.width - w - 24, y: Math.max(24, Math.min(r.height * .3, (r.height - h) / 2 - 24)), scale });
  };
  const fitRef = useRef(fit); fitRef.current = fit;
  useEffect(() => { const observer = new ResizeObserver(() => fitRef.current()); if (svg.current) observer.observe(svg.current); return () => observer.disconnect(); }, [state.isRepo]);
  useEffect(() => { fitRef.current(); }, [state.isRepo, state.issues.length]);
  useEffect(() => {
    const element = svg.current; if (!element) return;
    const wheel = (e: WheelEvent) => { e.preventDefault(); const r = element.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; setCamera(c => { const scale = Math.max(.15, Math.min(3, c.scale * Math.exp(-e.deltaY * .001))); return { scale, x: x - (x - c.x) * scale / c.scale, y: y - (y - c.y) * scale / c.scale }; }); };
    element.addEventListener('wheel', wheel, { passive: false }); return () => element.removeEventListener('wheel', wheel);
  }, [state.isRepo]);
  const selectedIssue = selected?.kind === 'issue' ? selected.issueId : null;
  const viewport = svg.current?.getBoundingClientRect();
  const visibleNodes = tree.nodes.length <= 1000 ? tree.nodes : tree.nodes.filter(n => n.x * camera.scale + camera.x >= -24 && n.x * camera.scale + camera.x <= (viewport?.width ?? 1000) + 24 && n.y * camera.scale + camera.y >= -24 && n.y * camera.scale + camera.y <= (viewport?.height ?? 800) + 24);
  if (!state.isRepo) return <section className="loop-tree"><header>Git 树</header><Empty>当前工程还不是 Git 仓库。<br />在工程目录初始化 Git 后，即可开始循环。</Empty></section>;
  return <section className="loop-tree"><header><span>Git 树</span><span className="loop-muted">{state.issues.length} 个 issue · {state.graph.commits.length} 个提交</span><button onClick={fit}>适应视图</button></header>
    <svg ref={svg} className="loop-tree-svg" aria-label="Git 协作树" onContextMenu={e => e.preventDefault()} onDoubleClick={e => { if (e.target === e.currentTarget) fit(); }}
      onPointerDown={e => { if (![1, 2].includes(e.button)) return; e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); drag.current = { x: e.clientX, y: e.clientY, px: camera.x, py: camera.y }; }}
      onPointerMove={e => { const d = drag.current; if (d) setCamera(c => ({ ...c, x: d.px + e.clientX - d.x, y: d.py + e.clientY - d.y })); }} onPointerUp={() => { drag.current = null; }} onPointerCancel={() => { drag.current = null; }} onLostPointerCapture={() => { drag.current = null; }}>
      <g transform={`translate(${camera.x} ${camera.y}) scale(${camera.scale})`}>
        <text x="32" y={tree.mainY - 20} className="loop-tree-main-label">{state.graph.branches.find(b => b.kind === 'main')?.name ?? 'main'}</text>
        <path d={tree.mainPath} className="loop-main-path" />
        {tree.branches.map(b => <g key={b.issueId} className={`loop-feat ${b.closed ? 'loop-merged' : ''} ${b.cancelled ? 'loop-cancelled' : ''}`}>
          <path d={b.path} className={`loop-feat-path ${selectedIssue === b.issueId ? 'loop-path-selected' : ''}`} />
          <path d={b.path} className="loop-hit-path" onClick={() => onSelect({ kind: 'issue', issueId: b.issueId })} />
          <text className="loop-tree-label" x={b.label.x} y={b.label.y} role="button" tabIndex={0} aria-label={b.label.text} onClick={() => onSelect({ kind: 'issue', issueId: b.issueId })} onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onSelect({ kind: 'issue', issueId: b.issueId }); } }}><title>{b.label.text}</title>{b.label.text.length > 23 ? b.label.text.slice(0, 23) + '…' : b.label.text}</text>
        </g>)}
        {tree.pending.map(p => <path key={p.prId} d={p.path} className="loop-pending-path" />)}
        {visibleNodes.map(n => {
          const choice: TreeSelection | null = n.kind === 'pr' ? { kind: 'pr', prId: n.prId! } : n.kind === 'final' ? { kind: 'final', issueId: n.issueId! } : n.issueId ? { kind: 'issue', issueId: n.issueId } : null;
          const active = selected && choice && selected.kind === choice.kind && (selected.kind === 'pr' ? selected.prId === n.prId : selected.issueId === n.issueId);
          return <g key={n.id} className={`loop-tree-node ${n.kind} ${n.kind === 'pr' && state.prs.find(p => p.id === n.prId)?.status === 'merged' ? 'loop-pr-merged' : ''} ${active ? 'loop-node-selected' : ''}`} transform={`translate(${n.x} ${n.y})`} role={choice ? 'button' : undefined} tabIndex={choice ? 0 : undefined} aria-label={n.prId ? `PR ${n.prId}` : n.kind === 'final' ? `最终合并 #${n.issueId}` : n.subject} onClick={() => choice && onSelect(choice)} onKeyDown={e => { if (choice && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); onSelect(choice); } }}>
            <title>{[n.prId ? `PR ${n.prId}` : n.kind === 'final' ? `最终合并 #${n.issueId}` : '', n.subject, n.sha.slice(0, 7), n.time ? new Date(n.time * 1000).toLocaleString() : ''].filter(Boolean).join('\n')}</title>
            <circle className="loop-node-hit" r="11" /><circle r={n.kind === 'final' ? 6 : n.kind === 'pr' ? 5 : 3} />
            {active && <circle className="loop-selection-ring" r="10" />}{n.alert && <circle className="loop-alert-dot" cx="8" cy="-8" r="4" />}
            {n.uat && <path className="loop-uat-tick" d="M -4 -14 l 3 3 l 6 -6" />}
          </g>;
        })}
      </g>
    </svg>
    {!state.graph.commits.length && <div className="loop-tree-no-commits">还没有提交，先提交工程代码，再创建 issue。</div>}
    <div className="loop-tree-help">滚轮缩放 · 中键／右键平移 · 双击空白适应视图</div>
    <div className="loop-legend"><button aria-expanded={legend} onClick={() => setLegend(v => !v)}>图例 {legend ? '−' : '+'}</button>{legend && <div><span className="loop-active">━</span> 进行中 feat<br /><span className="loop-good">━</span> 已合并 · ✓ UAT 通过<br /><span className="loop-active">◌</span> 待审 PR · <span className="loop-bad">●</span> 打回／未处理评论</div>}</div>
  </section>;
}
