import { useComposer } from "./composer/ComposerContext";
import { MI } from "./menuIcons";
import { forwardRef, useEffect, useLayoutEffect, useImperativeHandle, useRef, useState } from "react";
import { Compartment, EditorState, RangeSet, StateEffect, StateField, Prec, type Range } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, WidgetType, drawSelection, gutter, highlightActiveLine, highlightActiveLineGutter, hoverTooltip, keymap, lineNumbers, type DecorationSet } from "@codemirror/view";
import { bracketMatching, indentOnInput, indentUnit } from "@codemirror/language";
import { defaultKeymap, history, historyKeymap, indentMore, indentLess } from "@codemirror/commands";
import { acceptCompletion, autocompletion, completionKeymap, type CompletionContext, type Completion } from "@codemirror/autocomplete";
import { search, searchKeymap, openSearchPanel, gotoLine } from "@codemirror/search";
import { api, inTauri, type Encoding, type FileMeta, type Fn, type LineChanges, type ProjectView } from "./api";
import { resolveName, type Index } from "./graph";
import ContextMenu, { type MenuItem, type MenuState } from "./ContextMenu";
import { newIssue, selectionIssueBody, selectionLineRange } from './issueEntry';
import { cppExtensions } from "./codeTheme";

import { useSettings, useResolvedTheme } from './settings';

export interface EditorProps {
  rel: string;
  line?: number;
  jumpKey?: number;
  project: ProjectView;
  ix: Index;
  version: number;
  highlightRanges?: [number, number][];
  hoverRange?: { file: string; from: number; to: number } | null;
  onStatus?: (info: EditorStatus) => void;
  onCursor?: (rel: string, line: number) => void;
  onDirty: (rel: string, dirty: boolean) => void;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn?: (id: string) => void;
  onInspectFn?: (id: string) => void;
  onLocate: (id: string) => void;
  onAddToNotes?: (text: string) => void;
}
const setDecorations = StateEffect.define<DecorationSet>();
const annotations = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update: (value, tr) => {
    value = value.map(tr.changes);
    for (const e of tr.effects) if (e.is(setDecorations)) value = e.value;
    return value;
  },
  provide: f => EditorView.decorations.from(f),
});
const setEmphasis = StateEffect.define<DecorationSet>();
const emphasis = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update: (value, tr) => {
    value = value.map(tr.changes);
    for (const e of tr.effects) if (e.is(setEmphasis)) value = e.value;
    return value;
  },
  provide: f => EditorView.decorations.from(f),
});
const setReview = StateEffect.define<DecorationSet>();
const review = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update: (value, tr) => { value = value.map(tr.changes); for (const e of tr.effects) if (e.is(setReview)) value = e.value; return value; },
  provide: f => EditorView.decorations.from(f),
});
const setStepHighlight = StateEffect.define<DecorationSet>();
const stepHighlight = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update: (value, tr) => { value = value.map(tr.changes); for (const e of tr.effects) if (e.is(setStepHighlight)) value = e.value; return value; },
  provide: f => EditorView.decorations.from(f),
});
class Summary extends WidgetType {
  constructor(readonly fn: Fn, readonly inspect: (id: string) => void) { super(); }
  eq(other: Summary) { return this.fn === other.fn; }
  toDOM() {
    const button = document.createElement("button");
    button.className = `ed-summary ${this.fn.status === "stale" ? "ed-stale" : ""}`;
    button.title = "点击在右侧检查器查看详情与白话步骤";
    button.textContent = `白话：${this.fn.annotation!.summary}${this.fn.status === "stale" ? " · 代码已改，说明待更新" : ""}`;
    button.onclick = () => this.inspect(this.fn.id);
    return button;
  }
  ignoreEvent() { return true; }
}
class GitMarker extends GutterMarker {
  constructor(readonly kind: string) { super(); }
  eq(other: GitMarker) { return this.kind === other.kind; }
  toDOM() { const d = document.createElement("div"); d.className = `ed-git ed-git-${this.kind}`; d.title = this.kind === "added" ? "新增行" : this.kind === "modified" ? "修改行" : "删除位置"; return d; }
}
const setGit = StateEffect.define<ReturnType<typeof gitMarkers>>();
function gitMarkers(state: EditorState, changes: LineChanges) {
  const markers = new Map<number, GitMarker>();
  for (const kind of ["added", "modified"] as const) for (const [a, b] of changes[kind]) {
    for (let n = Math.max(1, a); n <= Math.min(b, state.doc.lines); n++) markers.set(state.doc.line(n).from, new GitMarker(kind));
  }
  for (const n of changes.deleted) markers.set(state.doc.line(Math.max(1, Math.min(n, state.doc.lines))).from, new GitMarker("deleted"));
  return RangeSet.of([...markers].map(([pos, marker]) => marker.range(pos)), true);
}
const gitField = StateField.define({
  create: (s) => gitMarkers(s, { added: [], modified: [], deleted: [] }),
  update: (value, tr) => { value = value.map(tr.changes); for (const e of tr.effects) if (e.is(setGit)) value = e.value; return value; },
});
function wordAt(v: EditorView, pos: number) {
  const w = v.state.wordAt(pos);
  return w && /^[A-Za-z_][\w]*$/.test(v.state.sliceDoc(w.from, w.to)) ? { ...w, name: v.state.sliceDoc(w.from, w.to) } : null;
}

export interface EditorStatus { line: number; column: number; selected: number; tabs: boolean; tabSize: number; encoding: Encoding; eol: "CRLF" | "LF"; language: string }
export interface EditorHandle {
  getLine(): number | undefined;
  save(): Promise<boolean>;
  reopen(enc: Encoding): Promise<void>;
  saveAs(enc: Encoding): Promise<boolean>;
  setEol(eol: "CRLF" | "LF"): void;
  openEncodingMenu(button: HTMLButtonElement): void;
}
function insertTab(v: EditorView): boolean {
  if (acceptCompletion(v)) return true;
  if (v.state.readOnly) return false;
  if (v.state.selection.ranges.some(r => v.state.doc.lineAt(r.from).number !== v.state.doc.lineAt(r.to).number)) return indentMore(v);
  const text = usesTabs(v.state.doc.toString()) ? "\t" : " ".repeat(v.state.tabSize);
  v.dispatch(v.state.replaceSelection(text), { scrollIntoView: true, userEvent: "input" });
  return true;
}
function usesTabs(text: string): boolean {
  return (text.match(/^\t/gm)?.length ?? 0) > (text.match(/^ +\S/gm)?.length ?? 0);
}
const keywords = "alignas alignof and and_eq asm auto bitand bitor bool break case catch char char8_t char16_t char32_t class compl concept const consteval constexpr constinit const_cast continue co_await co_return co_yield decltype default define delete do double dynamic_cast else enum explicit export extern false float for friend goto if inline int long mutable namespace new noexcept not not_eq nullptr operator or or_eq private protected public register reinterpret_cast requires restrict return short signed sizeof static static_assert static_cast struct switch template this thread_local throw true try typedef typeid typename union unsigned using virtual void volatile wchar_t while xor xor_eq _Alignas _Alignof _Atomic _BitInt _Bool _Complex _Generic _Imaginary _Noreturn _Static_assert _Thread_local".split(" ");
const completionTypes: Record<string, string> = { macro: "constant", function: "function", variable: "variable", type: "type", enum: "enum", namespace: "namespace" };


/** 编辑器菜单捕获右键时的选区及操作。 */
export function editorMenuItems(v: EditorView, onError: (message: string) => void, onAddToNotes?: () => void, onNewIssue?: () => void): MenuItem[] {
  const state = v.state;
  const selected = state.selection.ranges.some(r => !r.empty);
  const text = state.selection.ranges.map(r => state.sliceDoc(r.from, r.to)).join(state.lineBreak);
  const replace = (content: string, userEvent: string) => {
    if (!v.dom.isConnected || v.state.readOnly) return;
    if (v.state.doc !== state.doc) { onError("源码已变化，请重新选择后操作。"); return; }
    v.dispatch({ ...state.replaceSelection(content), scrollIntoView: true, userEvent });
    v.focus();
  };
  const copy = async (cut: boolean) => {
    try {
      await navigator.clipboard.writeText(text);
      if (cut) replace("", "delete.cut");
      else if (v.dom.isConnected) v.focus();
    } catch (e) { onError(`剪贴板操作失败：${String(e)}`); }
  };
  const items: MenuItem[] = [
    { label: "剪切", icon: MI.cut, hint: "Ctrl+X", disabled: !selected || state.readOnly, onClick: () => { void copy(true); } },
    { label: "复制", icon: MI.copy, hint: "Ctrl+C", disabled: !selected, onClick: () => { void copy(false); } },
    { label: "粘贴", icon: MI.paste, hint: "Ctrl+V", disabled: state.readOnly, onClick: () => {
      void navigator.clipboard.readText().then(text => replace(text, "input.paste")).catch(e => onError(`剪贴板操作失败：${String(e)}`));
    } },
    "-",
    { label: "全选", icon: MI.selectAll, hint: "Ctrl+A", onClick: () => { v.dispatch({ selection: { anchor: 0, head: v.state.doc.length } }); v.focus(); } },
  ];
  if (onNewIssue && selected) items.unshift({ label: "以此新建 issue…", icon: MI.issue, onClick: onNewIssue }, "-");
  if (onAddToNotes && selected) items.push("-", { label: "加入笔记", icon: MI.note, onClick: onAddToNotes });
  return items;
}

const Editor = forwardRef<EditorHandle, EditorProps>(function Editor(props, ref) {
  const composer = useComposer();
  const settings = useSettings(), theme = useResolvedTheme();
  const settingsRef = useRef(settings); settingsRef.current = settings;
  const appearance = useRef(new Compartment());
  const autoSaveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const saveRef = useRef<() => Promise<unknown>>(async () => true);
  const settingsExtensions = () => [
    ...cppExtensions(theme === 'dark'),
    EditorView.theme({ '&': { fontSize: `${settings['editor.fontSize']}px` }, '.cm-scroller': { fontFamily: settings['editor.fontFamily'] } }),
    EditorState.tabSize.of(settings['editor.tabSize']), indentUnit.of(usesTabs(view.current?.state.doc.toString() ?? baseline.current?.text ?? '') ? '\t' : ' '.repeat(settings['editor.tabSize'])),
    settings['editor.wordWrap'] ? EditorView.lineWrapping : [],
    settings['editor.highlightActiveLine'] ? [highlightActiveLine(), highlightActiveLineGutter()] : [],
    settings['editor.showGitGutter'] ? gutter({ class: 'ed-git-gutter', markers: v => v.state.field(gitField), initialSpacer: () => new GitMarker('spacer') }) : [],
  ];
  const latest = useRef(props); latest.current = props;
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const jumping = useRef(false);
  const baseline = useRef<FileMeta | null>(null);
  const diskConflict = useRef<FileMeta | null>(null);
  const dirty = useRef(false);
  const busy = useRef(false);
  const generation = useRef(0);
  const crlf = useRef(false);
  const reopenEncoding = useRef<Encoding | undefined>(undefined);
  const [encoding, setEncoding] = useState<Encoding>("utf-8");
  const [encodingMenu, setEncodingMenu] = useState<MenuState | null>(null);
  const mapped = useRef<{ fn: Fn; from: number; to: number }[]>([]);
  const writable = useRef(new Compartment());
  const undoHistory = useRef(new Compartment());
  const [ready, setReady] = useState(false);
  const [isDirty, setDirty] = useState(false);
  const [conflict, setConflict] = useState(false);
  const [error, setError] = useState("");
  const [large, setLarge] = useState(false);
  const [cursorFn, setCursorFn] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<{ list: Fn[]; x: number; y: number } | null>(null);
  const jumpTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const reportStatus = () => {
    const v = view.current; if (!v || !baseline.current) return;
    const r = v.state.selection.main, line = v.state.doc.lineAt(r.head);
    const ext = latest.current.rel.split('.').pop()?.toLowerCase();
    latest.current.onStatus?.({ line: line.number, column: r.head - line.from + 1,
      selected: v.state.selection.ranges.reduce((n, r) => n + r.to - r.from, 0), tabs: usesTabs(v.state.doc.toString()), tabSize: v.state.tabSize,
      encoding: baseline.current.encoding, eol: crlf.current ? "CRLF" : "LF",
      language: ext === 'c' || ext === 'h' ? 'C' : ['cpp','hpp','cc','cxx','hh','hxx'].includes(ext ?? '') ? 'C++' : '纯文本' });
  };
  const changed = () => {
    const text = view.current?.state.doc.toString() ?? "";
    return (crlf.current ? text.replace(/\n/g, "\r\n") : text) !== baseline.current?.text;
  };
  const completionSource = async (context: CompletionContext) => {
    const word = context.matchBefore(/[A-Za-z_][A-Za-z_0-9]*/);
    if (!word && !context.explicit) return null;
    const prefix = word?.text ?? "", from = word?.from ?? context.pos;
    let symbols: Awaited<ReturnType<typeof api.complete>> = [];
    try { symbols = await api.complete(prefix); }
    catch (e) { setError(`工程补全读取失败：${String(e)}`); }
    if (context.aborted) return null;
    // 同名只留一条（定义优先于声明，后端已排好）；前缀命中优先、名字越短越靠前，避免按字母序把 USART_CR1 排到 USART1 前面
    const seen = new Set<string>();
    const options: Completion[] = [];
    for (const s of symbols) {
      if (seen.has(s.name)) continue;
      seen.add(s.name);
      const len = Math.min(s.name.length, 40);
      options.push({ label: s.name, type: completionTypes[s.kind] ?? 'text', detail: s.detail, info: `${s.file}:${s.line}`, boost: s.name.toLowerCase().startsWith(prefix.toLowerCase()) ? 50 - len : -len });
    }
    for (const label of keywords) if (!seen.has(label)) { seen.add(label); options.push({ label, type: 'keyword', detail: '关键字' }); }
    for (const match of context.state.doc.toString().matchAll(/\b[A-Za-z_]\w*\b/g)) {
      if (match.index === from && match.index + match[0].length >= context.pos) continue;
      const label = match[0]; if (!seen.has(label)) { seen.add(label); options.push({ label, type: 'text', detail: '当前文档' }); }
    }
    const suffix = context.state.sliceDoc(context.pos).match(/^\w*/)?.[0].length ?? 0;
    return { from, to: context.pos + suffix, options };
  };
  const normalize = (text: string) => text.replace(/\r\n/g, "\n");
  const markDirty = (value: boolean) => {
    dirty.current = value; setDirty(value); latest.current.onDirty(latest.current.rel, value);
  };
  const currentFn = (v: EditorView) => {
    const pos = v.state.selection.main.head;
    return mapped.current.filter(f => pos >= f.from && pos <= f.to).sort((a, b) => (a.to - a.from) - (b.to - b.from))[0]?.fn;
  };
  const syncAnnotations = (v: EditorView) => {
    mapped.current = latest.current.project.functions.filter(f => f.file === latest.current.rel).map(fn => ({ fn,
      from: v.state.doc.line(Math.max(1, Math.min(fn.line, v.state.doc.lines))).from,
      to: v.state.doc.line(Math.max(1, Math.min(fn.endLine, v.state.doc.lines))).to,
    }));
    const ranges: Range<Decoration>[] = [];
    for (const f of mapped.current) if (settingsRef.current['editor.showAnnotations'] && f.fn.annotation) ranges.push(Decoration.widget({ widget: new Summary(f.fn, id => (latest.current.onInspectFn ?? latest.current.onOpenFn)?.(id)), block: true, side: -1 }).range(f.from));
    v.dispatch({ effects: setDecorations.of(Decoration.set(ranges, true)) });
    setCursorFn(currentFn(v)?.id ?? null);
  };
  const refreshGit = async () => {
    try { const c = await api.fileLineChanges(latest.current.rel); const v = view.current; if (v) v.dispatch({ effects: setGit.of(gitMarkers(v.state, c)) }); }
    catch (e) { if (view.current) setError(`行标记读取失败：${String(e)}`); }
  };
  const applyDisk = (meta: FileMeta) => {
    const v = view.current;
    if (!v) return;
    baseline.current = meta; crlf.current = meta.text.includes("\r\n"); setEncoding(meta.encoding);
    const tooLarge = new TextEncoder().encode(meta.text).length > 2 * 1024 * 1024;
    setLarge(tooLarge);
    const scrollTop = v.scrollDOM.scrollTop, scrollLeft = v.scrollDOM.scrollLeft;
    // 全文静默重载保留选区，清掉旧文档的撤销历史，避免撤销覆盖外部版本。
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: normalize(meta.text) }, selection: { anchor: Math.min(v.state.selection.main.anchor, normalize(meta.text).length), head: Math.min(v.state.selection.main.head, normalize(meta.text).length) }, effects: [undoHistory.current.reconfigure([]), writable.current.reconfigure([EditorState.readOnly.of(tooLarge), EditorView.editable.of(!tooLarge)])] });
    v.dispatch({ effects: undoHistory.current.reconfigure(history()) });
    v.scrollDOM.scrollTop = scrollTop; v.scrollDOM.scrollLeft = scrollLeft;
    diskConflict.current = null; setConflict(false); markDirty(false); syncAnnotations(v);
    if (!inTauri) window.dispatchEvent(new Event("vibec:editor-saved"));
  };
  const save = async (saveEncoding?: Encoding): Promise<boolean> => {
    const v = view.current, meta = baseline.current;
    if (!v || !meta || busy.current) return false;
    if (!dirty.current && !saveEncoding) return true;
    if (v.state.readOnly) return false;
    if (diskConflict.current) { setConflict(true); return false; }
    busy.current = true; generation.current++;
    let saved = false;
    const text = v.state.doc.toString();
    try {
      const content = crlf.current ? text.replace(/\n/g, "\r\n") : text;
      const targetEncoding = saveEncoding ?? meta.encoding;
      const mtime = await api.writeFile(latest.current.rel, content, meta.mtime, targetEncoding);
      baseline.current = { text: content, mtime, encoding: targetEncoding };
      setEncoding(targetEncoding); reopenEncoding.current = undefined;
      saved = true;
      markDirty(changed()); reportStatus();
      setError(""); await refreshGit();
      window.dispatchEvent(new CustomEvent("vibec:file-saved", { detail: latest.current.rel }));
      if (!inTauri) window.dispatchEvent(new Event("vibec:editor-saved"));
      return !dirty.current;
    } catch (e) {
      if (String(e).includes("CONFLICT")) {
        setConflict(true);
        try { diskConflict.current = await api.readFileMeta(latest.current.rel, reopenEncoding.current); } catch (readError) { setError(String(readError)); }
      } else setError(`保存失败：${String(e)}`);
      return false;
    } finally {
      busy.current = false;
      if (saved && dirty.current && settingsRef.current['editor.autoSave'] === 'afterDelay') {
        clearTimeout(autoSaveTimer.current);
        autoSaveTimer.current = setTimeout(() => void saveRef.current(), 1000);
      }
    }
  };
  const reopen = async (target: Encoding) => {
    if (busy.current || !view.current) return;
    if (dirty.current && !window.confirm("重新打开会放弃未保存的修改，是否继续？")) return;
    busy.current = true; generation.current++;
    // 读取期间暂停编辑，避免异步响应覆盖刚输入的内容。
    view.current.dispatch({ effects: writable.current.reconfigure([EditorState.readOnly.of(true), EditorView.editable.of(false)]) });
    try {
      const meta = await api.readFileMeta(latest.current.rel, target);
      reopenEncoding.current = target; applyDisk(meta); setError(""); await refreshGit();
    } catch (e) {
      setError(`重新打开失败：${String(e)}`);
    } finally {
      const v = view.current;
      if (v) {
        const tooLarge = new TextEncoder().encode(baseline.current?.text ?? "").length > 2 * 1024 * 1024;
        v.dispatch({ effects: writable.current.reconfigure([EditorState.readOnly.of(tooLarge), EditorView.editable.of(!tooLarge)]) });
      }
      busy.current = false;
    }
  };
  const openEncodingMenu = (button: HTMLButtonElement) => {
    const rect = button.getBoundingClientRect();
    setEncodingMenu({ x: rect.left, y: rect.bottom, items: [
      { label: "通过编码重新打开 → UTF-8", icon: MI.refresh, onClick: () => void reopen("utf-8") },
      { label: "通过编码重新打开 → UTF-8 BOM", icon: MI.refresh, onClick: () => void reopen("utf-8-bom") },
      { label: "通过编码重新打开 → GBK", icon: MI.refresh, onClick: () => void reopen("gbk") },
      "-",
      { label: "通过编码保存 → UTF-8", icon: MI.save, disabled: large, onClick: () => void save("utf-8") },
      { label: "通过编码保存 → UTF-8 BOM", icon: MI.save, disabled: large, onClick: () => void save("utf-8-bom") },
      { label: "通过编码保存 → GBK", icon: MI.save, disabled: large, onClick: () => void save("gbk") },
    ] });
  };
  useImperativeHandle(ref, () => ({ getLine: () => view.current?.state.doc.lineAt(view.current.state.selection.main.head).number, save: () => save(), reopen, saveAs: save, openEncodingMenu,
    setEol: eol => { if (!view.current || view.current.state.readOnly) return; crlf.current = eol === "CRLF"; markDirty(changed()); reportStatus(); }
  }));
  useEffect(() => { reportStatus(); }, [encoding, ready, settings]);
  const chooseDefinition = (v: EditorView, pos: number) => {
    const w = wordAt(v, pos); if (!w) return false;
    const all = latest.current.ix.byName.get(w.name) ?? [];
    const local = all.filter(f => f.file === latest.current.rel);
    const list = (local.length ? local : all).map(fn => {
      const tracked = mapped.current.find(f => f.fn.id === fn.id);
      return fn.file === latest.current.rel && tracked ? { ...fn, line: v.state.doc.lineAt(tracked.from).number } : fn;
    });
    if (!list.length) { setError(`未找到项目内定义：${w.name}`); return true; }
    if (list.length === 1) latest.current.onOpenFile(list[0].file, list[0].line);
    else { const c = v.coordsAtPos(pos); if (c) setCandidates({ list, x: Math.min(c.left, window.innerWidth - 380), y: Math.min(c.bottom, window.innerHeight - 240) }); }
    return true;
  };
  saveRef.current = save;
  useEffect(() => {
    const v = view.current;
    if (v) { v.dispatch({ effects: appearance.current.reconfigure(settingsExtensions()) }); syncAnnotations(v); }
    clearTimeout(autoSaveTimer.current);
    if (settings['editor.autoSave'] === 'afterDelay' && dirty.current) autoSaveTimer.current = setTimeout(() => void saveRef.current(), 1000);
    return () => clearTimeout(autoSaveTimer.current);
  }, [settings, theme, ready]);
  useEffect(() => {
    let cancelled = false;
    api.readFileMeta(props.rel).then(meta => {
      if (cancelled || !host.current) return;
      baseline.current = meta; crlf.current = meta.text.includes("\r\n"); setEncoding(meta.encoding);
      const tooLarge = new TextEncoder().encode(meta.text).length > 2 * 1024 * 1024; setLarge(tooLarge);
      const v = new EditorView({ parent: host.current, state: EditorState.create({ doc: normalize(meta.text), extensions: [
        appearance.current.of(settingsExtensions()), annotations, emphasis, review, stepHighlight, gitField,
        EditorState.phrases.of({ "Find": "查找", "Replace": "替换", "next": "下一个", "previous": "上一个", "all": "全部", "match case": "区分大小写", "regexp": "正则表达式", "by word": "全字匹配", "replace": "替换", "replace all": "全部替换", "close": "关闭", "Go to line": "跳转到行", "go": "跳转", "current match": "当前匹配", "on line": "所在行", "replaced match on line $": "已替换第 $ 行的匹配", "replaced $ matches": "已替换 $ 处匹配" }),
        lineNumbers(), drawSelection(), bracketMatching(), indentOnInput(), undoHistory.current.of(history()), search(),
        writable.current.of([EditorState.readOnly.of(tooLarge), EditorView.editable.of(!tooLarge)]),
        autocompletion({ override: [completionSource], activateOnTyping: true, defaultKeymap: false, interactionDelay: 0,
          optionClass: c => `ac-option ac-${c.type ?? 'text'}` }),
        Prec.highest(keymap.of([{ key: "Tab", run: insertTab }, { key: "Shift-Tab", run: indentLess }, ...completionKeymap])),
        keymap.of([{ key: "Mod-s", run: () => { void save(); return true; } }, { key: "Mod-f", run: openSearchPanel }, { key: "Mod-g", run: gotoLine }, { key: "F12", run: v => chooseDefinition(v, v.state.selection.main.head) }, ...defaultKeymap, ...historyKeymap, ...searchKeymap]),
        EditorView.domEventHandlers({
          blur: () => { if (settingsRef.current['editor.autoSave'] === 'blur') void saveRef.current(); return false; },
          click: (e, v) => { if (!e.ctrlKey && !e.metaKey) return false; const p = v.posAtCoords({ x: e.clientX, y: e.clientY }); if (p == null) return false; e.preventDefault(); return chooseDefinition(v, p); },
          mousemove: (e, v) => {
            const p = v.posAtCoords({ x: e.clientX, y: e.clientY }); const w = p == null ? null : wordAt(v, p);
            const yes = (e.ctrlKey || e.metaKey) && w && latest.current.ix.byName.has(w.name);
            v.dispatch({ effects: setEmphasis.of(yes ? Decoration.set([Decoration.mark({ class: "ed-definition" }).range(w.from, w.to)]) : Decoration.none) }); return false;
          },
          mouseleave: (_e, v) => { v.dispatch({ effects: setEmphasis.of(Decoration.none) }); return false; },
          keyup: (e, v) => { if (e.key === "Control" || e.key === "Meta") v.dispatch({ effects: setEmphasis.of(Decoration.none) }); return false; },
        }),
        hoverTooltip((v, pos) => {
          if (!settingsRef.current['editor.showAnnotations']) return null;
          const w = wordAt(v, pos); if (!w) return null;
          const f = resolveName(latest.current.ix, w.name, latest.current.rel); if (!f?.annotation) return null;
          return { pos: w.from, end: w.to, above: true, create: () => {
            const dom = document.createElement("div"); dom.className = "ed-tooltip";
            const h = document.createElement("strong"); h.textContent = f.annotation!.summary; dom.append(h);
            if (f.status === "stale") { const stale = document.createElement("p"); stale.className = "ed-stale"; stale.textContent = "代码已改，说明待更新"; dom.append(stale); }
            const ol = document.createElement("ol"); for (const step of f.annotation!.steps) { const li = document.createElement("li"); li.textContent = step; ol.append(li); } dom.append(ol);
            if (f.annotation!.note) { const note = document.createElement("p"); note.textContent = f.annotation!.note; dom.append(note); }
            return { dom };
          } };
        }),
        EditorView.updateListener.of(update => {
          if (update.docChanged) {
            clearTimeout(autoSaveTimer.current);
            if (settingsRef.current['editor.autoSave'] === 'afterDelay') autoSaveTimer.current = setTimeout(() => void saveRef.current(), 1000);
            mapped.current = mapped.current.map(f => ({ ...f, from: update.changes.mapPos(f.from, 1), to: update.changes.mapPos(f.to, 1) }));
            markDirty(changed());
          }
          if (update.selectionSet && !jumping.current && update.view.hasFocus) latest.current.onCursor?.(latest.current.rel, update.state.doc.lineAt(update.state.selection.main.head).number);
          if (update.docChanged || update.selectionSet) { reportStatus(); setCursorFn(currentFn(update.view)?.id ?? null); setCandidates(null); }
        }),
      ] }) });
      view.current = v; syncAnnotations(v); setReady(true); void refreshGit();
    }).catch(e => { if (!cancelled) setError(`读取失败：${String(e)}`); });
    return () => { cancelled = true; generation.current++; clearTimeout(jumpTimer.current); view.current?.destroy(); view.current = null; };
    // 每个实例只对应一个文件；其他数据通过 latest 获取。
  }, [props.rel]);
  useEffect(() => {
    if (!ready) return;
    let cancelled = false;
    const check = async () => {
      if (busy.current) return;
      const stamp = generation.current;
      try {
        const meta = await api.readFileMeta(props.rel, reopenEncoding.current);
        if (cancelled || busy.current || stamp !== generation.current || meta.mtime === baseline.current?.mtime) return;
        if (dirty.current) { diskConflict.current = meta; setConflict(true); }
        else applyDisk(meta);
        void refreshGit();
      } catch (e) { if (!cancelled) setError(`磁盘检查失败：${String(e)}`); }
    };
    void check(); void refreshGit();
    // 浏览器预览没有 Tauri 监听，定时检查打开的文档。
    const interval = window.setInterval(check, 2000);
    const saved = (e: Event) => { if ((e as CustomEvent<string>).detail === props.rel) void check(); };
    window.addEventListener("vibec:file-saved", saved);
    return () => { cancelled = true; clearInterval(interval); window.removeEventListener("vibec:file-saved", saved); };
  }, [props.version, ready, props.rel]);
  useEffect(() => { const v = view.current; if (v && !dirty.current) syncAnnotations(v); }, [props.project, ready]);
  const reviewKey = JSON.stringify(props.highlightRanges ?? []);
  useEffect(() => {
    const v = view.current; if (!v) return;
    const ranges: Range<Decoration>[] = [];
    const lines = new Set<number>();
    for (const [a, b] of latest.current.highlightRanges ?? []) for (let n = Math.max(1, a); n <= Math.min(b, v.state.doc.lines); n++) lines.add(n);
    for (const n of lines) ranges.push(Decoration.line({ class: "ed-review-line" }).range(v.state.doc.line(n).from));
    v.dispatch({ effects: setReview.of(Decoration.set(ranges, true)) });
  }, [reviewKey, ready, props.version]);
  useEffect(() => {
    const v = view.current; if (!v || !ready) return;
    const hr = props.hoverRange;
    if (!hr || hr.file !== props.rel) {
      v.dispatch({ effects: setStepHighlight.of(Decoration.none) });
      return;
    }
    const from = Math.max(1, Math.min(hr.from, v.state.doc.lines));
    const to = Math.max(from, Math.min(hr.to, v.state.doc.lines));
    const ranges: Range<Decoration>[] = [];
    for (let n = from; n <= to; n++) ranges.push(Decoration.line({ class: "ed-step-hover" }).range(v.state.doc.line(n).from));
    v.dispatch({ effects: setStepHighlight.of(Decoration.set(ranges, true)) });
  }, [props.hoverRange?.file, props.hoverRange?.from, props.hoverRange?.to, props.rel, ready]);
  useLayoutEffect(() => {
    const v = view.current; if (!ready || !v || props.line == null) return;
    const line = v.state.doc.line(Math.max(1, Math.min(props.line, v.state.doc.lines)));
    jumping.current = true;
    v.dispatch({ selection: { anchor: line.from }, effects: [EditorView.scrollIntoView(line.from, { y: "center" }), setEmphasis.of(Decoration.set([Decoration.line({ class: "ed-jump-line" }).range(line.from)]))] });
    jumping.current = false;
    v.focus(); clearTimeout(jumpTimer.current);
    jumpTimer.current = setTimeout(() => { if (view.current === v) v.dispatch({ effects: setEmphasis.of(Decoration.none) }); }, 1600);
  }, [props.line, props.jumpKey, ready]);
  useEffect(() => { if (!candidates) return; const dismiss = () => setCandidates(null); window.addEventListener("pointerdown", dismiss); window.addEventListener("keydown", dismiss); return () => { window.removeEventListener("pointerdown", dismiss); window.removeEventListener("keydown", dismiss); }; }, [candidates]);
  const useDisk = async () => { try { const meta = await api.readFileMeta(props.rel, reopenEncoding.current); generation.current++; applyDisk(meta); await refreshGit(); } catch (e) { setError(String(e)); } };
  const keepMine = async () => {
    try { const meta = await api.readFileMeta(props.rel, reopenEncoding.current); generation.current++; baseline.current = meta; diskConflict.current = null; crlf.current = meta.text.includes("\r\n"); setEncoding(meta.encoding); setConflict(false); markDirty(view.current?.state.doc.toString() !== normalize(meta.text)); }
    catch (e) { setError(String(e)); }
  };
  return <div className="ed-editor">

    {conflict && <div className="ed-conflict">磁盘上的文件被修改了（可能是 AI 改的）<button onClick={() => void useDisk()}>用磁盘版本</button><button onClick={() => void keepMine()}>保留我的修改（下次保存会覆盖）</button></div>}
    {large && <div className="ed-notice">文件超过 2MB，当前以只读方式打开。</div>}
    {error && <div className="ed-error" role="alert" onClick={() => setError("")}>{error}</div>}
    {!ready && !error && <div className="ed-notice">正在读取源码…</div>}
    <div className="ed-host" ref={host} onContextMenu={e => {
      if ((e.target as HTMLElement).closest("input, textarea")) return;
      const v = view.current, selection = v?.state.selection.main;
      if (!v || !selection) return;
      e.preventDefault(); e.stopPropagation();
      const code = v.state.sliceDoc(selection.from, selection.to);
      const [line, endLine] = selectionLineRange(v.state.doc, selection.from, selection.to);
      // 采用比选中源码中的反引号更长的围栏。
      const fence = '`'.repeat(Math.max(3, ...Array.from(code.matchAll(/`+/g), m => m[0].length + 1)));
      const addNote = props.onAddToNotes && !selection.empty ? () => props.onAddToNotes?.(`${props.rel}:${line}\n\n${fence}\n${code}\n${fence}`) : undefined;
      const issueBody = selectionIssueBody(props.rel, line, endLine, code);
      setEncodingMenu({ x: e.clientX, y: e.clientY, items: [
        {label: "把选中代码加入提示词", icon: MI.copy, disabled: selection.empty, onClick: () => composer.add({kind: 'snippet', id: `${props.rel}:${line}:${endLine}:${code}`, label: `${props.rel}:${line}-${endLine}`, payload: {file: props.rel, line, endLine, code, name: currentFn(v)?.name}})},
        "-", ...editorMenuItems(v, setError, addNote, () => newIssue(issueBody))] });
    }} />
    {encodingMenu && <ContextMenu {...encodingMenu} onClose={() => setEncodingMenu(null)} />}
    {candidates && <div className="ed-candidates" role="menu" style={{ left: candidates.x, top: candidates.y }} onPointerDown={e => e.stopPropagation()}>{candidates.list.map(f => <button key={f.id} role="menuitem" onClick={() => { props.onOpenFile(f.file, f.line); setCandidates(null); }}>{f.qual}<small>{f.file}:{f.line}</small></button>)}</div>}
  </div>;
});
export default Editor;
