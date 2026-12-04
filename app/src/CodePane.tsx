import { cpp } from "@codemirror/lang-cpp";
import { defaultHighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorState, RangeSetBuilder } from "@codemirror/state";
import { Decoration, EditorView, lineNumbers } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import { api } from "./api";

interface Props {
  file: string;
  from: number;
  to: number;
  /** 工程刷新计数，变了就重读文件 */
  version: number;
}

const theme = EditorView.theme({
  "&": { fontSize: "12.5px", height: "100%" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.55" },
  ".cm-gutters": { background: "#fff", borderRight: "1px solid #e5e5e5", color: "#aaa" },
  ".cm-fn-range": { background: "#fff7e0" },
  ".cm-fn-first": { boxShadow: "inset 3px 0 0 #d62828" },
});

export default function CodePane({ file, from, to, version }: Props) {
  const host = useRef<HTMLDivElement>(null);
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

  useEffect(() => {
    if (text == null || !host.current) return;
    const state = EditorState.create({ doc: text });
    const b = new RangeSetBuilder<Decoration>();
    const last = Math.min(to, state.doc.lines);
    for (let i = Math.max(1, from); i <= last; i++) {
      b.add(state.doc.line(i).from, state.doc.line(i).from, Decoration.line({ class: i === from ? "cm-fn-range cm-fn-first" : "cm-fn-range" }));
    }
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: text,
        extensions: [
          lineNumbers(),
          cpp(),
          syntaxHighlighting(defaultHighlightStyle),
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          EditorView.decorations.of(b.finish()),
          theme,
        ],
      }),
    });
    if (from <= state.doc.lines) {
      view.dispatch({ effects: EditorView.scrollIntoView(state.doc.line(Math.max(1, from)).from, { y: "start", yMargin: 24 }) });
    }
    return () => view.destroy();
  }, [text, from, to]);

  return <div className="code-host" ref={host} />;
}
