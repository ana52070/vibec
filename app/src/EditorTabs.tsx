import { useEffect, useRef, useState, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import type { FileTab, GroupId } from "./editorGroups";

export interface EditorTabsProps {
  tabs: FileTab[];
  group: GroupId;
  active: string | null;
  current: boolean;
  canvasLabel: string;
  root: string;
  onActivate: (id: string) => void;
  onClose: (id: string) => void;
  onMenu: (id: string, x: number, y: number) => void;
  onMove: (id: string, group: GroupId, index: number) => void;
}
export default function EditorTabs({ tabs, group, active, current, canvasLabel, root, onActivate, onClose, onMenu, onMove }: EditorTabsProps) {
  const [ghost, setGhost] = useState<{ label: string; x: number; y: number } | null>(null);
  const drag = useRef<{ id: string; label: string; pointer: number; x: number; y: number; started: boolean; element: HTMLElement; target?: { group: GroupId; index: number } } | null>(null);
  const suppressClick = useRef(false);
  const name = (rel: string) => rel.split(/[\\/]/).pop();
  const clearIndicator = () => document.querySelectorAll('.et-insert-before').forEach(el => el.classList.remove('et-insert-before'));
  const cancel = () => {
    const d = drag.current;
    drag.current = null;
    if (d?.element.hasPointerCapture(d.pointer)) d.element.releasePointerCapture(d.pointer);
    if (d) clearIndicator();
    setGhost(null);
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') cancel(); };
    window.addEventListener('keydown', key);
    window.addEventListener('blur', cancel);
    return () => { window.removeEventListener('keydown', key); window.removeEventListener('blur', cancel); cancel(); };
  }, []);
  const start = (e: PointerEvent<HTMLDivElement>, t: FileTab) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
    suppressClick.current = false;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { id: t.id, label: name(t.rel) ?? t.rel, pointer: e.pointerId, x: e.clientX, y: e.clientY, started: false, element: e.currentTarget };
  };
  const move = (e: PointerEvent) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    if (!d.started && Math.hypot(e.clientX - d.x, e.clientY - d.y) <= 4) return;
    d.started = true; suppressClick.current = true; e.preventDefault();
    setGhost({ label: d.label, x: e.clientX + 12, y: e.clientY + 12 });
    clearIndicator(); d.target = undefined;
    const target = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('.et-tabs');
    if (!target) return;
    // 靠近标签栏边缘时滚动，所有命中位置都使用视口坐标，兼容缩放。
    const bounds = target.getBoundingClientRect();
    if (e.clientX > bounds.right - 24) target.scrollLeft += 16;
    else if (e.clientX < bounds.left + 24) target.scrollLeft -= 16;
    const tabElements = [...target.querySelectorAll<HTMLElement>('[data-tab-id]')];
    let index = tabElements.findIndex(el => { const r = el.getBoundingClientRect(); return e.clientX < r.left + r.width / 2; });
    if (index < 0) index = tabElements.length;
    (tabElements[index] ?? target.querySelector('.et-tab-tail'))?.classList.add('et-insert-before');
    d.target = { group: Number(target.dataset.group) as GroupId, index };
  };
  const finish = (e: PointerEvent) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    const destination = d.started ? d.target : undefined;
    cancel();
    if (destination) onMove(d.id, destination.group, destination.index);
  };
  return <><div className={`ed-tabs et-tabs ${current ? "et-current" : ""}`} role="tablist" data-group={group} aria-label={group === 0 ? "第一编辑组" : "第二编辑组"}>
    {group === 0 && <div role="tab" tabIndex={0} aria-selected={active === "loop"} className={`ed-tab et-loop ${active === "loop" ? "ed-active" : ""}`} onClick={() => onActivate("loop")} onContextMenu={e => { e.preventDefault(); onMenu("loop", e.clientX, e.clientY); }} onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onActivate("loop"); } }}>循环</div>}
    {group === 0 && <div role="tab" tabIndex={0} aria-selected={active === "canvas"} className={`ed-tab et-canvas ${active === "canvas" ? "ed-active" : ""}`}
      onClick={() => onActivate("canvas")} onContextMenu={e => { e.preventDefault(); onMenu("canvas", e.clientX, e.clientY); }}
      onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onActivate("canvas"); } }}>{canvasLabel}</div>}
    {tabs.map(t => <div key={t.id} role="tab" tabIndex={0} aria-selected={active === t.id} title={`${root.replace(/[\\/]$/, "")}/${t.rel}`}
      data-tab-id={t.id} data-rel={t.rel}
      className={`ed-tab ${active === t.id ? "ed-active" : ""}`}
      onPointerDown={e => start(e,t)} onPointerMove={move} onPointerUp={finish} onPointerCancel={cancel} onLostPointerCapture={cancel}
      onClick={() => { if (!suppressClick.current) onActivate(t.id); }} onContextMenu={e => { e.preventDefault(); onMenu(t.id, e.clientX, e.clientY); }}
      onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onActivate(t.id); } }}
      onAuxClick={e => { if (e.button === 1) { e.preventDefault(); onClose(t.id); } }} onMouseDown={e => { if (e.button === 1) e.preventDefault(); }}>
      <span>{name(t.rel)}</span>{tabs.some(x => x.rel !== t.rel && name(x.rel) === name(t.rel)) && <small>{t.rel.slice(0, -(name(t.rel)?.length ?? 0))}</small>}
      <button aria-label={`关闭 ${t.rel}`} className={`ed-close ${t.dirty ? "ed-dirty" : ""}`} onClick={e => { e.stopPropagation(); onClose(t.id); }}><span>×</span></button>
    </div>)}
    <div className="et-tab-tail" />
  </div>{ghost && createPortal(<div className="et-drag-ghost" style={{ left: ghost.x, top: ghost.y }} aria-hidden="true">{ghost.label}</div>, document.body)}</>;
}
