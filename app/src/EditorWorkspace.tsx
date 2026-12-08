import { MI } from "./menuIcons";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { EditorProps } from "./Editor";
import FileView from "./FileView";
import EditorTabs from "./EditorTabs";
import ContextMenu, { type MenuState, type MenuItem } from "./ContextMenu";
import { closeCandidates, type CloseKind, type GroupId } from "./editorGroups";
import type { EditorGroups } from "./useEditorGroups";

interface Props {
  groups: EditorGroups;
  canvasLabel: string;
  editorProps: Omit<EditorProps, "rel" | "line" | "jumpKey" | "onDirty" | "highlightRanges" | "onStatus">;
  ranges: (rel: string) => [number, number][];
  onReveal: (rel: string) => void;
  children: ReactNode;
  loop?: ReactNode;
  ai?: ReactNode;
}
export default function EditorWorkspace({ groups: g, canvasLabel, editorProps, ranges, onReveal, children, loop, ai }: Props) {
  const { state: s } = g;
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [ratio, setRatio] = useState(50);
  const [dragging, setDragging] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const cancelButton = useRef<HTMLButtonElement>(null);
  const showingWorkspace = s.active[0] === "loop" || s.active[0] === "canvas" || s.active[0] === "ai";
  const split = s.active[1] !== null;
  const closeDialog = !!g.closing;
  useEffect(() => {
    if (!closeDialog) return;
    const previous = document.activeElement as HTMLElement | null;
    cancelButton.current?.focus();
    return () => { if (previous?.isConnected) previous.focus(); };
  }, [closeDialog]);
  const openMenu = (group: GroupId, id: string, x: number, y: number) => {
    g.activate(group);
    const close = (kind: CloseKind) => () => g.requestClose(closeCandidates(s, group, id, kind));
    const tab = s.tabs.find(t => t.id === id);
    const items: MenuItem[] = tab ? [
      { label: "关闭", icon: MI.close, hint: "Ctrl+W", onClick: close("one") },
      { label: "关闭其他", icon: MI.closeAll, onClick: close("others") },
      { label: "关闭右侧", icon: MI.closeRight, onClick: close("right") },
      { label: "关闭已保存", icon: MI.check, onClick: close("saved") },
      { label: "关闭全部", icon: MI.closeAll, onClick: close("all") }, "-",
      { label: "保存", icon: MI.save, hint: "Ctrl+S", onClick: () => { void g.saveIds([id]); } },
      { label: "全部保存", icon: MI.saveAll, onClick: () => { void g.saveIds(s.tabs.map(t => t.id)); } }, "-",
      { label: "复制路径", icon: MI.path, onClick: () => { void navigator.clipboard.writeText(`${editorProps.project.root.replace(/[\\/]$/, "")}/${tab.rel}`).catch(() => {}); } },
      { label: "复制相对路径", icon: MI.copy, onClick: () => { void navigator.clipboard.writeText(tab.rel).catch(() => {}); } },
      { label: "在资源管理器中显示", icon: MI.reveal, onClick: () => { g.activate(group, id); onReveal(tab.rel); } }, "-",
      { label: "向右拆分", icon: MI.split, hint: "Ctrl+\\", onClick: () => g.dispatch({ type: "split", id, newId: crypto.randomUUID() }) },
    ] : [ { label: "关闭其他", icon: MI.closeAll, onClick: close("others") }, { label: "关闭全部", icon: MI.closeAll, onClick: close("all") } ];
    setMenu({ x, y, items });
  };
  return <>
    <div ref={host} className={`et-workspace ${showingWorkspace && !split ? "wb-page-active" : ""} ${dragging ? "et-resizing" : ""}`} style={{ gridTemplateColumns: split ? `minmax(0, ${ratio}fr) 5px minmax(0, ${100 - ratio}fr)` : "minmax(0, 1fr)" }}>
      {([0, 1] as const).filter(group => group === 0 || split).map(group => <div key={`tabs-${group}`} className="et-group-tabs" style={{ gridColumn: group === 0 ? 1 : 3, gridRow: 1 }} onPointerDown={() => g.activate(group)}>
        <EditorTabs tabs={s.tabs.filter(t => t.group === group)} group={group} active={s.active[group]} current={s.current === group} canvasLabel={canvasLabel} root={editorProps.project.root}
          onActivate={id => g.activate(group, id)} onClose={id => g.requestClose([id])} onMenu={(id, x, y) => openMenu(group, id, x, y)}
          onMove={(id, group, index) => g.dispatch({ type: "move", id, group, index })} />
      </div>)}
      <div className="ed-surface et-loop-surface" style={{ gridColumn: 1, gridRow: 2, display: s.active[0] === "loop" ? undefined : "none" }} onPointerDown={() => g.activate(0)}>{loop}</div>
      <div className="ed-surface et-ai-surface" style={{gridColumn:1,gridRow:2,display:s.active[0]==='ai'?undefined:'none'}} onPointerDown={()=>g.activate(0)}>{ai}</div>
      <div className="ed-surface et-canvas-surface" style={{ gridColumn: 1, gridRow: 2, display: s.active[0] === "canvas" ? undefined : "none" }} onPointerDown={() => g.activate(0)}>{children}</div>
      {s.tabs.map(t => <div className="ed-surface et-file-surface" key={t.id} data-editor-id={t.id} data-group={t.group} style={{ gridColumn: t.group === 0 ? 1 : 3, gridRow: 2, display: s.active[t.group] === t.id ? undefined : "none" }}
        onPointerDown={() => g.activate(t.group)} onFocusCapture={() => g.activate(t.group)}>
        <FileView {...editorProps} onReveal={onReveal} rel={t.rel} line={t.line} jumpKey={t.jumpKey} highlightRanges={ranges(t.rel)}
          ref={editor => { if (editor) g.editors.current.set(t.id, editor); else g.editors.current.delete(t.id); }}
          onStatus={info => g.setStatuses(old => ({ ...old, [t.id]: info }))}
          onDirty={(_rel, dirty) => g.dispatch({ type: "dirty", id: t.id, dirty })} />
      </div>)}
      {split && <div className="et-divider" role="separator" aria-label="调整编辑组宽度" aria-orientation="vertical" aria-valuemin={20} aria-valuemax={80} aria-valuenow={Math.round(ratio)} tabIndex={0}
        style={{ gridColumn: 2, gridRow: "1 / 3" }} onPointerDown={e => { if (e.button !== 0) return; e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); setDragging(true); }}
        onPointerMove={e => { if (!e.currentTarget.hasPointerCapture(e.pointerId)) return; const r = host.current!.getBoundingClientRect(); setRatio(Math.max(20, Math.min(80, (e.clientX - r.x) / r.width * 100))); }}
        onPointerUp={() => setDragging(false)} onPointerCancel={() => setDragging(false)} onLostPointerCapture={() => setDragging(false)} onDoubleClick={() => setRatio(50)}
        onKeyDown={e => { if (["ArrowLeft", "ArrowRight", "Home"].includes(e.key)) { e.preventDefault(); setRatio(e.key === "Home" ? 50 : Math.max(20, Math.min(80, ratio + (e.key === "ArrowLeft" ? -2 : 2)))); } }} />}
    </div>
    {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    {g.error && !g.closing && <div className="et-error" role="alert">{g.error}</div>}
    {g.closing && <div className="et-dialog-backdrop" onKeyDown={e => {
      if (e.key === "Escape") { e.preventDefault(); g.cancelClose(); }
      if (e.key === "Tab") {
        const buttons = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
        const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
        e.preventDefault(); buttons[(i + (e.shiftKey ? buttons.length - 1 : 1)) % buttons.length]?.focus();
      }
    }}>
      <div className="et-dialog" role="alertdialog" aria-modal="true" aria-labelledby="et-close-title" aria-describedby="et-close-description">
        <h2 id="et-close-title">{g.closing.window ? "关闭窗口前保存修改？" : "关闭前保存修改？"}</h2>
        <p id="et-close-description">以下文件有未保存的修改：</p>
        <ul>{s.tabs.filter(t => g.closing!.ids.includes(t.id) && t.dirty).map(t => <li key={t.id}>{t.rel}{split && <small> · 第 {t.group + 1} 编辑组</small>}</li>)}</ul>
        {g.error && <p className="et-error" role="alert">{g.error}</p>}
        <div className="et-dialog-actions"><button disabled={g.saving} onClick={() => void g.confirmClose(true)}>{g.saving ? "正在保存…" : "全部保存"}</button><button disabled={g.saving} onClick={() => void g.confirmClose(false)}>不保存</button><button ref={cancelButton} disabled={g.saving} onClick={g.cancelClose}>取消</button></div>
      </div>
    </div>}
  </>;
}
