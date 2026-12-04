import { cpp } from "@codemirror/lang-cpp";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";

export const codeHighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: "#8839a6" },
  { tag: [tags.typeName, tags.className], color: "#087e8b" },
  { tag: [tags.string, tags.character], color: "#22863a" },
  { tag: [tags.number, tags.bool], color: "#b35c00" },
  { tag: tags.comment, color: "#858585", fontStyle: "italic" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "#1f61a0" },
  { tag: [tags.meta, tags.processingInstruction, tags.macroName], color: "#a32682" },
  { tag: tags.operator, color: "#555" },
]);
export const codeTheme = EditorView.theme({
  "&": { color: "#24292f", backgroundColor: "#fff", height: "100%", fontSize: "12.5px" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.6", overflow: "auto" },
  ".cm-gutters": { backgroundColor: "#fafafa", color: "#999", borderRight: "1px solid #eee" },
  ".cm-activeLine": { backgroundColor: "#f4f6f8" },
  ".cm-activeLineGutter": { backgroundColor: "#ededed", color: "#444" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": { backgroundColor: "#dceafb !important" },
  ".cm-cursor": { borderLeftColor: "#333" },
});
export function cppExtensions() { return [cpp(), syntaxHighlighting(codeHighlightStyle), codeTheme]; }
