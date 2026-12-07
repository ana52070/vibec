import { cpp } from "@codemirror/lang-cpp";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";

export const codeHighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: "#8250a0" },
  { tag: [tags.typeName, tags.className], color: "#116329" },
  { tag: [tags.string, tags.character], color: "#0a5b48" },
  { tag: [tags.number, tags.bool], color: "#9a5a15" },
  { tag: tags.comment, color: "#7A7870", fontStyle: "italic" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "#70569b" },
  { tag: [tags.meta, tags.processingInstruction, tags.macroName], color: "#9b4b35" },
  { tag: tags.operator, color: "#3D3C38" },
]);
const editorTheme = {
  "&": { color: "var(--ink)", backgroundColor: "var(--surface)", height: "100%" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.6", overflow: "auto" },
  ".cm-content": { padding: "12px 0", caretColor: "var(--accent)" },
  ".cm-gutters": { backgroundColor: "var(--surface)", color: "var(--faint)", borderRight: "1px solid var(--rule)" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "var(--surface-2)" },
  ".cm-activeLineGutter": { color: "var(--mute)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": { backgroundColor: "var(--accent-soft) !important" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  ".cm-selectionMatch": { backgroundColor: "var(--accent-soft)" },
  ".cm-foldPlaceholder": { color: "var(--mute)", backgroundColor: "var(--surface-2)", border: "1px solid var(--rule)" },
  ".cm-searchMatch": { backgroundColor: "var(--amber-soft)", outline: "1px solid var(--amber)" },
  ".cm-searchMatch-selected": { backgroundColor: "var(--accent-soft)", outline: "1px solid var(--accent)" },
  ".cm-panels": { backgroundColor: "var(--side)", color: "var(--ink)", borderColor: "var(--rule)" },
};
export const codeTheme = EditorView.theme(editorTheme);
export const darkCodeTheme = EditorView.theme(editorTheme, { dark: true });
const darkHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: '#d5a6c5' },
  { tag: [tags.typeName, tags.className], color: '#a9c6b6' },
  { tag: [tags.string, tags.character], color: '#a7c7ab' },
  { tag: [tags.number, tags.bool], color: '#d6aa78' },
  { tag: tags.comment, color: '#9C9A92', fontStyle: 'italic' },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: '#c1b1dc' },
  { tag: [tags.meta, tags.processingInstruction, tags.macroName], color: '#d5a993' },
  { tag: tags.operator, color: '#D9D7CF' },
]);
export function cppExtensions(dark = false) { return [cpp(), syntaxHighlighting(dark ? darkHighlight : codeHighlightStyle), dark ? darkCodeTheme : codeTheme]; }
