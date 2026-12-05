import { useState, type DragEvent } from "react";
import type { FileTab, GroupId } from "./editorGroups";

export const TAB_DRAG = "application/x-vibec-editor-tab";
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
  const [insert, setInsert] = useState<number | null>(null);
  const name = (rel: string) => rel.split(/[\\/]/).pop();
  const over = (e: DragEvent, index: number) => {
    if (!e.dataTransfer.types.includes(TAB_DRAG)) return;
    e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect = "move"; setInsert(index);
  };
  const drop = (e: DragEvent) => {
    const id = e.dataTransfer.getData(TAB_DRAG);
    if (!id) return;
    e.preventDefault(); e.stopPropagation(); onMove(id, group, insert ?? tabs.length); setInsert(null);
  };
  return <div className={`ed-tabs et-tabs ${current ? "et-current" : ""}`} role="tablist" aria-label={group === 0 ? "第一编辑组" : "第二编辑组"}
    onDragOver={e => over(e, tabs.length)} onDrop={drop} onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setInsert(null); }} onDragEnd={() => setInsert(null)}>
    {group === 0 && <div role="tab" tabIndex={0} aria-selected={active === "canvas"} className={`ed-tab et-canvas ${active === "canvas" ? "ed-active" : ""}`}
      onClick={() => onActivate("canvas")} onContextMenu={e => { e.preventDefault(); onMenu("canvas", e.clientX, e.clientY); }}
      onDragOver={e => over(e, 0)}
      onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onActivate("canvas"); } }}>{canvasLabel}</div>}
    {tabs.map((t, i) => <div key={t.id} role="tab" tabIndex={0} aria-selected={active === t.id} title={`${root.replace(/[\\/]$/, "")}/${t.rel}`} draggable
      data-tab-id={t.id} data-rel={t.rel}
      className={`ed-tab ${active === t.id ? "ed-active" : ""} ${insert === i ? "et-insert-before" : ""}`}
      onDragStart={e => { e.dataTransfer.setData(TAB_DRAG, t.id); e.dataTransfer.effectAllowed = "move"; }}
      onDragOver={e => { const r = e.currentTarget.getBoundingClientRect(); over(e, i + (e.clientX > r.x + r.width / 2 ? 1 : 0)); }}
      onClick={() => onActivate(t.id)} onContextMenu={e => { e.preventDefault(); onMenu(t.id, e.clientX, e.clientY); }}
      onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onActivate(t.id); } }}
      onAuxClick={e => { if (e.button === 1) { e.preventDefault(); onClose(t.id); } }} onMouseDown={e => { if (e.button === 1) e.preventDefault(); }}>
      <span>{name(t.rel)}</span>{tabs.some(x => x.rel !== t.rel && name(x.rel) === name(t.rel)) && <small>{t.rel.slice(0, -(name(t.rel)?.length ?? 0))}</small>}
      <button aria-label={`关闭 ${t.rel}`} className={`ed-close ${t.dirty ? "ed-dirty" : ""}`} onClick={e => { e.stopPropagation(); onClose(t.id); }}><span>×</span></button>
    </div>)}
    <div className={`et-tab-tail ${insert === tabs.length ? "et-insert-before" : ""}`} />
  </div>;
}
