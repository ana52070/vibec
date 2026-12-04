import { useEffect, useState } from "react";

/** 用户自己的备注：失焦即保存，存在 .vibec/layout.json，AI 通过 vibec show 能看到但不会改 */
export default function NoteBox({ value, onSave }: { value: string; onSave: (text: string) => void }) {
  const [text, setText] = useState(value);
  const [editing, setEditing] = useState(false);
  useEffect(() => setText(value), [value]);
  if (!editing && !value)
    return (
      <button className="note-add" onClick={() => setEditing(true)}>
        ✎ 写备注
      </button>
    );
  if (!editing)
    return (
      <div className="note-view" onClick={() => setEditing(true)} title="点击编辑">
        <span>✎ 我的备注</span>
        {value}
      </div>
    );
  return (
    <div className="note-edit">
      <textarea
        autoFocus
        value={text}
        placeholder="给自己记点什么：疑问、待办、现场情况…（AI 用 vibec show 时能看到）"
        onChange={(e) => setText(e.target.value)}
        onBlur={() => {
          setEditing(false);
          if (text.trim() !== value) onSave(text);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") (setText(value), setEditing(false));
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) (e.target as HTMLTextAreaElement).blur();
        }}
      />
      <div className="dim small">失焦或 Ctrl+Enter 保存 · Esc 取消</div>
    </div>
  );
}
