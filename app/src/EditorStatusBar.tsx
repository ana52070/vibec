import { MI } from "./menuIcons";
import { useState } from "react";
import type { EditorGroups } from "./useEditorGroups";
import ContextMenu, { type MenuState } from "./ContextMenu";
export default function EditorStatusBar({ groups: g }: { groups: EditorGroups }) {
  const [menu, setMenu] = useState<MenuState | null>(null);
  const id = g.state.active[g.state.current], info = id ? g.statuses[id] : null;
  if (!g.currentTab || !id || !info) return null;
  const editor = () => g.editors.current.get(id);
  return <div className="sb-editor">
    <span>行 {info.line}，列 {info.column}{info.selected > 0 && `（已选 ${info.selected}）`}</span>
    <span>{info.tabs ? "制表符" : `空格: ${info.tabSize}`}</span>
    <button className="enc-trigger" title="选择源码编码" aria-haspopup="menu" onClick={e => editor()?.openEncodingMenu(e.currentTarget)}>{info.encoding === 'gbk' ? 'GBK' : info.encoding === 'utf-8-bom' ? 'UTF-8 BOM' : 'UTF-8'}</button>
    <button aria-haspopup="menu" title="切换换行符" onClick={e => { const r = e.currentTarget.getBoundingClientRect(); setMenu({ x: r.left, y: r.top, items: (["LF", "CRLF"] as const).map(eol => ({ label: eol, icon: info.eol === eol ? MI.check : MI.lineEnding, onClick: () => editor()?.setEol(eol) })) }); }}>{info.eol}</button>
    <span>{info.language}</span>
    {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
  </div>;
}
