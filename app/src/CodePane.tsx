import { cppExtensions } from "./codeTheme";
import { Compartment, EditorState, RangeSetBuilder } from "@codemirror/state";
import { Decoration, EditorView, lineNumbers } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { useResolvedTheme } from './settings';

interface Props {
  file: string;
  /** 函数范围（浅黄） */
  from: number;
  to: number;
  /** 积木悬停的子范围（深一点的高亮，并滚动过去） */
  focus?: { from: number; to: number } | null;
  /** 工程刷新计数，变了就重读文件 */
  version: number;
  onOpen?: (file: string, line: number) => void;
}

const theme = EditorView.theme({
  "&": { fontSize: "12.5px", height: "100%" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.55" },
  ".cm-gutters": { background: "var(--surface)", borderRight: "1px solid var(--rule)", color: "var(--faint)" },
  ".cm-fn-range": { background: "var(--accent-soft)" },
  ".cm-fn-first": { boxShadow: "inset 2px 0 0 var(--accent)" },
  ".cm-focus": { background: "var(--amber-soft) !important", boxShadow: "inset 2px 0 0 var(--amber)" },
});

function decorations(state: EditorState, from: number, to: number, focus?: { from: number; to: number } | null) {
  const b = new RangeSetBuilder<Decoration>();
  const n = state.doc.lines;
  for (let i = Math.max(1, from); i <= Math.min(to, n); i++) {
    const inFocus = focus && i >= focus.from && i <= focus.to;
    const cls = ["cm-fn-range", i === from ? "cm-fn-first" : "", inFocus ? "cm-focus" : ""].join(" ");
    b.add(state.doc.line(i).from, state.doc.line(i).from, Decoration.line({ class: cls }));
  }
  return EditorView.decorations.of(b.finish());
}

export default function CodePane({ file, from, to, focus, version, onOpen }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const deco = useRef(new Compartment());
  const syntax = useRef(new Compartment());
  const resolvedTheme = useResolvedTheme();
  const [text, setText] = useState<string | null>(null);

  useEffect(() => {
    let cancel = false;
    api
      .readFile(file)
      .then((t) => !cancel && setText(t))
      .catch((e) => !cancel && setText(`// 读取失败：${e}`));
    return () => {
      cancel = true;
    };
  }, [file, version]);

  // 文本变了才重建编辑器
  useEffect(() => {
    if (text == null || !host.current) return;
    const state = EditorState.create({ doc: text });
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: text,
        extensions: [
          lineNumbers(),
          syntax.current.of(cppExtensions(resolvedTheme === 'dark')),
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          deco.current.of(decorations(state, from, to, null)),
          theme,
        ],
      }),
    });
    view.current = v;
    return () => {
      v.destroy();
      view.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [text]);

  useEffect(() => {
    view.current?.dispatch({ effects: syntax.current.reconfigure(cppExtensions(resolvedTheme === 'dark')) });
  }, [resolvedTheme, text]);

  // 范围变化：只更新装饰并滚动
  useEffect(() => {
    const v = view.current;
    if (!v) return;
    const target = focus ?? { from, to };
    const line = Math.min(Math.max(1, target.from), v.state.doc.lines);
    v.dispatch({
      effects: [deco.current.reconfigure(decorations(v.state, from, to, focus)), EditorView.scrollIntoView(v.state.doc.line(line).from, { y: focus ? "center" : "start", yMargin: 24 })],
    });
  }, [from, to, focus?.from, focus?.to, text]);

  const path = file.replace(/\\/g, "/");
  const slash = path.lastIndexOf("/") + 1;
  const title = <><span className="code-pane-path">{path.slice(0, slash)}<strong>{path.slice(slash)}</strong></span><span className="code-pane-lines"> : {from}–{to}</span></>;
  return <div className="code-pane">
    {onOpen ? <button className="code-pane-title" title={`在编辑器中打开 ${path}:${from}`} onClick={() => onOpen(file, from)}>{title}</button>
      : <div className="code-pane-title">{title}</div>}
    <div className="code-host" ref={host} />
  </div>;
}
