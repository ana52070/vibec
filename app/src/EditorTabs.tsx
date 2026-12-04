export interface EditorTabsProps {
  tabs: { rel: string; dirty: boolean }[];
  active: string;
  canvasLabel: string;
  onActivate: (key: string) => void;
  onClose: (rel: string) => void;
}
export default function EditorTabs({ tabs, active, canvasLabel, onActivate, onClose }: EditorTabsProps) {
  const name = (rel: string) => rel.split(/[\\/]/).pop();
  return <div className="ed-tabs" role="tablist" aria-label="画布与源码标签">
    <div role="tab" tabIndex={0} aria-selected={active === "canvas"} className={`ed-tab ${active === "canvas" ? "ed-active" : ""}`} onClick={() => onActivate("canvas")} onKeyDown={e => { if (e.key === "Enter" || e.key === " ") onActivate("canvas"); }}>{canvasLabel}</div>
    {tabs.map(t => <div key={t.rel} role="tab" tabIndex={0} aria-selected={active === t.rel} title={t.rel} className={`ed-tab ${active === t.rel ? "ed-active" : ""}`} onClick={() => onActivate(t.rel)} onKeyDown={e => { if (e.key === "Enter" || e.key === " ") onActivate(t.rel); }} onAuxClick={e => { if (e.button === 1) { e.preventDefault(); onClose(t.rel); } }} onMouseDown={e => { if (e.button === 1) e.preventDefault(); }}>
      <span>{name(t.rel)}</span>{tabs.some(x => x.rel !== t.rel && name(x.rel) === name(t.rel)) && <small>{t.rel.slice(0, -(name(t.rel)?.length ?? 0))}</small>}
      <button aria-label={`关闭 ${t.rel}`} className={`ed-close ${t.dirty ? "ed-dirty" : ""}`} onClick={e => { e.stopPropagation(); onClose(t.rel); }}><span>×</span></button>
    </div>)}
  </div>;
}
