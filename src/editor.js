// 右侧的源码编辑器。一个编辑窗口，多个文件各自记着没保存的内容。
import { _ } from './i18n.js';
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
  dropCursor,
  rectangularSelection,
  highlightWhitespace,
  Decoration,
  highlightSpecialChars,
} from '@codemirror/view';
import { EditorState, StateField, StateEffect, Compartment, Prec } from '@codemirror/state';
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from '@codemirror/autocomplete';
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  selectAll,
  selectLine,
  toggleComment,
} from '@codemirror/commands';
import {
  syntaxHighlighting,
  HighlightStyle,
  bracketMatching,
  indentOnInput,
  indentUnit,
  codeFolding,
  foldAll,
  foldGutter,
  foldKeymap,
  unfoldAll,
} from '@codemirror/language';
import { search, searchKeymap, highlightSelectionMatches, openSearchPanel } from '@codemirror/search';
import { tags as t } from '@lezer/highlight';
import { cpp } from '@codemirror/lang-cpp';
import { python } from '@codemirror/lang-python';
import { javascript } from '@codemirror/lang-javascript';
import { StreamLanguage } from '@codemirror/language';
import { cmake } from '@codemirror/legacy-modes/mode/cmake';
import { yaml } from '@codemirror/legacy-modes/mode/yaml';
import { shell } from '@codemirror/legacy-modes/mode/shell';
import { toml } from '@codemirror/legacy-modes/mode/toml';
import { properties } from '@codemirror/legacy-modes/mode/properties';
import { xml, html } from '@codemirror/legacy-modes/mode/xml';
import { powerShell } from '@codemirror/legacy-modes/mode/powershell';
import { dockerFile } from '@codemirror/legacy-modes/mode/dockerfile';
import { api } from './api.js';
import { app } from './app.js';
import { changeField, changeGutter, setBase, tally } from './changes.js';
import { onPref, pref, setPref } from './prefs.js';
import { family, gotoDef, hover, links, suggest, wordAt } from './suggest.js';
import { loadSymbols, touchSymbols } from './symbols.js';
import { ask, clamp, copy, h, hub, icon, toast } from './ui.js';

const colors = HighlightStyle.define([
  { tag: [t.controlKeyword, t.moduleKeyword], color: 'var(--c-control,#af00db)' },
  { tag: [t.keyword, t.modifier, t.definitionKeyword, t.bool, t.null, t.self], color: 'var(--c-keyword,#0000ff)' },
  { tag: [t.typeName, t.className, t.namespace], color: 'var(--c-type,#267f99)' },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName), t.function(t.definition(t.variableName))],
    color: 'var(--c-function,#795e26)',
  },
  { tag: [t.string, t.character, t.special(t.string)], color: 'var(--c-string,#a31515)' },
  { tag: t.number, color: 'var(--c-number,#098658)' },
  { tag: [t.comment, t.lineComment, t.blockComment], color: 'var(--c-comment,#008000)' },
  { tag: [t.processingInstruction, t.meta], color: 'var(--c-macro,#7a7a7a)' },
  { tag: t.propertyName, color: 'var(--c-variable,#001080)' },
]);
const phrases = EditorState.phrases.of({
  Find: _`查找`,
  Replace: _`替换`,
  next: _`下一个`,
  previous: _`上一个`,
  all: _`全选`,
  'match case': _`区分大小写`,
  regexp: _`正则`,
  'by word': _`整词`,
  replace: _`替换`,
  'replace all': _`全部替换`,
  close: _`关闭`,
  'Fold line': _`折起来`,
  'Unfold line': _`展开`,
  'folded code': _`折起来的代码`,
  unfold: _`展开`,
  'current match': _`当前这处`,
  'replaced $ matches': _`替换了 $ 处`,
  'on line': _`在第`,
});
const MORE = [
  [/(^|\/)CMakeLists\.txt$|\.cmake$/i, cmake],
  [/\.(ya?ml|clang-format|clang-tidy)$/i, yaml],
  [/\.(sh|bash|zsh|bat|cmd)$|(^|\/)\.?(bashrc|gitignore)$/i, shell],
  [/\.toml$/i, toml],
  [/\.(ini|cfg|conf|properties|env)$/i, properties],
  [/\.(xml|svg|launch|urdf|ui|qrc|xacro)$/i, xml],
  [/\.html?$/i, html],
  [/\.ps1$/i, powerShell],
  [/(^|\/)Dockerfile$/i, dockerFile],
];
const lang = path =>
  /\.(c|cc|cpp|cxx|h|hh|hpp|hxx|ino)$/i.test(path)
    ? cpp()
    : /\.py$/i.test(path)
      ? python()
      : /\.(m?js|tsx?|jsx|vue)$/i.test(path)
        ? javascript({ typescript: true, jsx: /x$/i.test(path) })
        : /\.jsonc?$/i.test(path)
          ? javascript()
          : (m =>
              m
                ? StreamLanguage.define({
                    ...m[1],
                    languageData: {
                      ...m[1].languageData,
                      commentTokens:
                        m[1].languageData?.commentTokens ||
                        (m[1] === xml || m[1] === html
                          ? { block: { open: '<!--', close: '-->' } }
                          : { line: /\.(bat|cmd)$/i.test(path) ? 'REM' : '#' }),
                    },
                  })
                : [])(MORE.find(([r]) => r.test(path)));
const LANGS = [
  [/\.(c|cc|cpp|cxx|h|hh|hpp|hxx|ino)$/i, 'C++'],
  [/\.py$/i, 'Python'],
  [/\.(ts|tsx)$/i, 'TypeScript'],
  [/\.(m?js|jsx)$/i, 'JavaScript'],
  [/\.vue$/i, 'Vue'],
  [/\.jsonc?$/i, 'JSON'],
  [/(^|\/)CMakeLists\.txt$|\.cmake$/i, 'CMake'],
  [/\.ya?ml$/i, 'YAML'],
  [/\.toml$/i, 'TOML'],
  [/\.(ini|cfg|conf|properties|env)$/i, 'INI'],
  [/\.(sh|bash|zsh)$/i, 'Shell'],
  [/\.(bat|cmd)$/i, _`批处理`],
  [/\.ps1$/i, 'PowerShell'],
  [/\.(xml|svg|launch|urdf|ui|qrc|xacro)$/i, 'XML'],
  [/\.html?$/i, 'HTML'],
  [/\.md$/i, 'Markdown'],
  [/\.rs$/i, 'Rust'],
  [/\.css$/i, 'CSS'],
];
export const langName = p => LANGS.find(([r]) => r.test(p))?.[1] || _`纯文本`;
// 看文件自己是怎么缩进的；看不出来就按设置
function indentOf(text) {
  let tabs = 0,
    was = 0;
  const n = { 2: 0, 4: 0, 8: 0 };
  for (const l of text.split('\n', 500)) {
    const m = /^(\t+| *)\S/.exec(l);
    if (!m) continue;
    if (m[1][0] === '\t') {
      tabs++;
      continue;
    }
    const d = Math.abs(m[1].length - was);
    if (n[d] != null) n[d]++;
    was = m[1].length;
  }
  const best = [4, 2, 8].sort((a, b) => n[b] - n[a])[0];
  return tabs > n[best] ? '\t' : n[best] ? ' '.repeat(best) : ' '.repeat(pref('tab'));
}

// 画布步骤在源码里的位置：左边一条线程颜色的竖线；当前步骤整行标黄
const setMarks = StateEffect.define();
const marks = StateField.define({
  create: () => Decoration.none,
  update(deco, tr) {
    deco = deco.map(tr.changes);
    for (const e of tr.effects)
      if (e.is(setMarks)) {
        const { anchors, line } = e.value,
          list = [],
          n = tr.state.doc.lines;
        new Set([...Object.keys(anchors).map(Number), line]).forEach(
          k =>
            k >= 1 &&
            k <= n &&
            list.push(
              Decoration.line({
                class: (anchors[k] ? 'cm-step' : '') + (k === line ? ' cm-here' : ''),
                attributes: anchors[k] ? { title: anchors[k].t } : {},
              }).range(tr.state.doc.line(k).from),
            ),
        );
        deco = Decoration.set(list, true);
      }
    return deco;
  },
  provide: f => EditorView.decorations.from(f),
});

const files = new Map(); // 路径 → {state, hash, saved, readonly}
let view,
  path = '',
  jump = null,
  ver = 0,
  saving = 0;
const lock = new Compartment(),
  opts = new Compartment(),
  tongue = new Compartment(),
  here = () => path;
const chevron = open => {
  const i = h('span.cm-chev' + (open ? '' : '.shut'), { title: open ? _`折起来` : _`展开` }, icon('down'));
  return i;
};
const options = f => [
  indentUnit.of(f.unit),
  EditorState.tabSize.of(f.unit === '\t' ? pref('tab') : f.unit.length),
  pref('wrap') ? EditorView.lineWrapping : [],
  pref('numbers') ? lineNumbers() : [],
  pref('gutter') ? changeGutter : [],
  pref('folds') ? foldGutter({ markerDOM: chevron }) : [],
  pref('pairs') ? closeBrackets() : [],
  pref('hover') ? hover(here) : [],
  pref('blanks') ? highlightWhitespace() : [],
  pref('suggest')
    ? autocompletion({ override: [suggest(here)], icons: true, maxRenderedOptions: 60, activateOnTypingDelay: 60 })
    : [],
];
const KEYS = [
  { key: 'Mod-s', run: () => (editor.save(), true) },
  { key: 'F12', run: v => (gotoDef(v, path), true) },
  { key: 'Shift-F12', run: () => (uses(), true) },
  { key: 'Mod-g', run: () => (lookFor(':'), true) },
  { key: 'Mod-Shift-o', run: () => (lookFor('@'), true) },
  { key: 'Alt-z', run: () => (setPref('wrap', !pref('wrap')), true) },
  { key: 'Mod-l', run: selectLine },
  {
    key: 'Mod-h',
    run: v => {
      openSearchPanel(v);
      requestAnimationFrame(() => v.dom.querySelector('.cm-search [name=replace]')?.focus());
      return true;
    },
  },
];
const lookFor = t => hub.search(t),
  uses = () => {
    const w = wordAt(view.state, view.state.selection.main.head);
    if (w) hub.uses(w.name);
  };
const theirs = defaultKeymap.filter(k => !/^Alt-Arrow(Left|Right)$/.test(k.key || '')); // Alt+左右留给前进后退
const extensions = (p, f) => [
  Prec.high(keymap.of(KEYS)),
  opts.of(options(f)),
  changeField,
  highlightActiveLineGutter(),
  highlightSpecialChars(),
  history(),
  drawSelection(),
  dropCursor(),
  codeFolding({ placeholderDOM: (v, go) => h('button.cm-more', { title: _`展开`, onclick: go }, '⋯') }),
  EditorState.allowMultipleSelections.of(true),
  EditorView.clickAddsSelectionRange.of(e => e.altKey && !e.shiftKey),
  rectangularSelection({ eventFilter: e => e.altKey && e.shiftKey && !e.button }),
  indentOnInput(),
  bracketMatching(),
  highlightActiveLine(),
  highlightSelectionMatches(),
  search({ top: true }),
  phrases,
  marks,
  links(here),
  syntaxHighlighting(colors),
  tongue.of(lang(p)),
  lock.of([]),
  keymap.of([
    ...closeBracketsKeymap,
    ...completionKeymap,
    indentWithTab,
    ...theirs,
    ...historyKeymap,
    ...searchKeymap,
    ...foldKeymap,
  ]),
  EditorView.updateListener.of(u => {
    if (u.docChanged) {
      editor.onDirty?.();
      if (pref('autosave') === 'delay') {
        clearTimeout(saving);
        const p = path;
        saving = setTimeout(() => editor.save(p, true), 1000);
      }
    }
    if (u.selectionSet || u.docChanged) editor.onCursor?.(editor.line);
    editor.onState?.();
  }),
  EditorView.domEventHandlers({
    click(e, v) {
      const s = e.target.closest('.cm-step');
      if (!s || !jump || e.ctrlKey || e.altKey || !v.state.selection.main.empty || v.state.selection.ranges.length > 1)
        return;
      const a = jump[v.state.doc.lineAt(v.posAtDOM(s)).number];
      if (a) editor.onStep(a.id);
    },
    contextmenu(e, v) {
      e.preventDefault();
      e.stopPropagation();
      const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
      if (pos != null && !v.state.selection.ranges.some(r => pos >= r.from && pos <= r.to && !r.empty))
        v.dispatch({ selection: { anchor: pos } });
      editor.onMenu?.(e, pos);
      return true;
    },
  }),
];
onPref(k => {
  if (['tab', 'wrap', 'numbers', 'gutter', 'folds', 'pairs', 'hover', 'blanks', 'suggest'].includes(k)) {
    ver++;
    tune();
  }
  if (['size', 'codeFont', 'zoom'].includes(k)) view.requestMeasure();
  editor.onState?.();
});
// 设置改过以后，打开着的和后台放着的文件都要换上新选项
function tune() {
  const f = files.get(path);
  if (!f || f.ver === ver) return;
  f.ver = ver;
  view.dispatch({ effects: opts.reconfigure(options(f)) });
}
async function compare(p) {
  const f = files.get(p);
  if (!f || f.readonly) return;
  let t = null;
  try {
    t = await api.head_text({ root: app.root, path: p });
  } catch (e) {
    /* 没有 Git 就不比 */
  }
  if (files.get(p) !== f) return;
  f.base = t;
  const e = { effects: setBase.of(t) };
  if (p === path) view.dispatch(e);
  else f.state = f.state.update(e).state;
}
const tidy = t => {
  if (pref('trim')) t = t.replace(/[ \t]+$/gm, '');
  if (pref('eof') && t && !t.endsWith('\n')) t += '\n';
  return t;
};

const text = f => (path && files.get(path) === f ? view.state : f.state).doc.toString();
export const editor = {
  onDirty: null,
  onCursor: null,
  onState: null,
  onMenu: null,
  onStep: () => {},
  get line() {
    return view.state.doc.lineAt(view.state.selection.main.head).number;
  },
  get empty() {
    return !view.state.doc.length;
  },
  drop(p) {
    files.delete(p);
    if (path === p) {
      path = '';
      view.setState(EditorState.create({ doc: '' }));
    }
  },
  mount(host) {
    if (!view) view = new EditorView({ parent: host });
    else host.append(view.dom);
  },
  get path() {
    return path;
  },
  get readonly() {
    const f = files.get(path);
    return f && f.readonly;
  },
  dirty(p) {
    const f = files.get(p);
    return !!f && text(f) !== f.saved;
  },
  get unsaved() {
    return [...files.keys()].filter(p => editor.dirty(p));
  },
  reset() {
    files.clear();
    path = '';
    if (view) view.setState(EditorState.create({ doc: '' }));
  },
  async open(p, { line = 0, at: span, anchors = {}, color = '#999', keep } = {}) {
    if (path && path !== p && pref('autosave') === 'leave') editor.save(path, true);
    if (family(p)) loadSymbols();
    if (path && path !== p && files.has(path))
      Object.assign(files.get(path), { state: view.state, scroll: view.scrollSnapshot() });
    if (!files.has(p)) {
      const r = await api.read({ root: app.root, path: p });
      if (!files.has(p)) {
        const f = {
          hash: r.hash,
          saved: r.text,
          readonly: r.readonly,
          eol: r.eol,
          encoding: r.encoding,
          bom: r.bom,
          unit: indentOf(r.text),
          ver,
        };
        f.state = EditorState.create({ doc: r.text, extensions: extensions(p, f) });
        files.set(p, f);
        compare(p);
      }
    }
    const f = files.get(p),
      back = path !== p && !line && f.scroll;
    if (path !== p) {
      view.setState(f.state);
      path = p;
    }
    tune();
    jump = anchors;
    view.dom.style.setProperty('--s', color);
    const at = line >= 1 && line <= view.state.doc.lines ? view.state.doc.line(line) : null;
    view.dispatch({
      effects: [
        setMarks.of({ anchors, line }),
        lock.reconfigure(EditorState.readOnly.of(!!f.readonly)),
        ...(back ? [back] : []),
        ...(at && !keep ? [EditorView.scrollIntoView(at.from, { y: 'center' })] : []),
      ],
      ...(at && !keep
        ? {
            selection: span
              ? { anchor: Math.min(at.from + span[0], at.to), head: Math.min(at.from + span[1], at.to) }
              : { anchor: at.from },
          }
        : {}),
    });
    if (span) view.focus();
    editor.onState?.();
  },
  // 磁盘上的文件变了：没有未保存内容的直接换成新的
  async reload() {
    for (const [p, f] of [...files]) {
      if (editor.dirty(p)) continue;
      try {
        const r = await api.read({ root: app.root, path: p });
        if (r.hash === f.hash) continue;
        editor.replace(p, r);
      } catch (e) {
        if (p !== path) files.delete(p);
      }
    }
  },
  replace(p, r) {
    const f = files.get(p);
    Object.assign(f, { hash: r.hash, saved: r.text, readonly: r.readonly, eol: r.eol, clash: false });
    if (p === path) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: r.text } });
    else {
      f.ver = ver;
      f.state = EditorState.create({ doc: r.text, extensions: extensions(p, f) });
    }
    compare(p);
    touchSymbols();
    editor.onDirty && editor.onDirty();
  },
  // quiet：自动保存。出了岔子只说一次，不弹窗打断
  async save(p = path, quiet) {
    const f = files.get(p);
    if (!f || !editor.dirty(p) || (quiet && f.clash)) return true;
    let now = text(f);
    const want = quiet ? now : tidy(now);
    if (want !== now) {
      const l = Math.min(now.length, want.length);
      let a = 0,
        z = 0;
      while (a < l && now[a] === want[a]) a++;
      while (z < l - a && now[now.length - 1 - z] === want[want.length - 1 - z]) z++;
      const c = { changes: { from: a, to: now.length - z, insert: want.slice(a, want.length - z) } };
      if (p === path) view.dispatch(c);
      else f.state = f.state.update(c).state;
      now = want;
    }
    try {
      const r = await api.save({ root: app.root, path: p, text: now, hash: f.hash });
      f.hash = r.hash;
      f.saved = now;
      f.clash = false;
      touchSymbols();
      editor.onDirty && editor.onDirty();
      return true;
    } catch (e) {
      if (quiet) {
        f.clash = true;
        toast(_`${p} 没有自动保存：${e.message}`, { bad: true });
        return false;
      }
      if (!/外面|outside Vibec/.test(e.message)) {
        toast(e.message, { bad: true });
        return false;
      }
      if (
        await ask(
          _`这个文件在外面被改过`,
          _`${p} 在磁盘上已经不是你打开时的内容，多半是 AI 刚改过。载入新内容会丢掉你在这里没保存的修改。`,
          _`载入新内容`,
          _`先留着我的`,
        )
      )
        editor.replace(p, await api.read({ root: app.root, path: p }));
      return false;
    }
  },
  async saveAll() {
    for (const p of editor.unsaved) if (!(await editor.save(p))) return false;
    return true;
  },
  // 文件改名或搬家：没保存的字、光标、撤销记录都跟过去
  moved(to) {
    for (const [p, f] of [...files]) {
      const q = to(p);
      if (q === p) continue;
      files.delete(p);
      files.set(q, f);
      if (path === p) {
        path = q;
        view.dispatch({ effects: tongue.reconfigure(lang(q)) });
      } else f.state = f.state.update({ effects: tongue.reconfigure(lang(q)) }).state;
      compare(q);
    }
  },
  recompare() {
    for (const p of files.keys()) compare(p);
  },
  get info() {
    const f = files.get(path),
      s = view.state,
      r = s.selection.main,
      l = s.doc.lineAt(r.head);
    return (
      f && {
        line: l.number,
        col: r.head - l.from + 1,
        lines: s.doc.lines,
        picked: s.selection.ranges.reduce((n, r) => n + r.to - r.from, 0),
        cursors: s.selection.ranges.length,
        unit: f.unit,
        eol: f.eol,
        encoding: f.encoding,
        bom: f.bom,
        changes: pref('gutter') ? tally(s) : null,
        fresh: f.base == null,
      }
    );
  },
  set unit(u) {
    const f = files.get(path);
    if (f) {
      f.unit = u;
      f.ver = -1;
      tune();
      editor.onState?.();
    }
  },
  get word() {
    return wordAt(view.state, view.state.selection.main.head)?.name || '';
  },
  get picked() {
    const r = view.state.selection.main;
    return view.state.sliceDoc(r.from, r.to);
  },
  focus: () => view.focus(),
  goLine(n) {
    const l = view.state.doc.line(clamp(n, 1, view.state.doc.lines));
    view.dispatch({ selection: { anchor: l.from }, effects: EditorView.scrollIntoView(l.from, { y: 'center' }) });
    view.focus();
  },
  run: {
    def: () => gotoDef(view, path),
    uses,
    comment: () => {
      toggleComment(view);
      view.focus();
    },
    all: () => {
      selectAll(view);
      view.focus();
    },
    foldAll: () => foldAll(view),
    unfoldAll: () => unfoldAll(view),
    find: () => openSearchPanel(view),
    copy: async cut => {
      const s = view.state,
        r = s.selection.main,
        l = s.doc.lineAt(r.head),
        [a, b] = r.empty ? [l.from, Math.min(l.to + 1, s.doc.length)] : [r.from, r.to];
      await copy(s.sliceDoc(a, b));
      if (cut) view.dispatch({ changes: { from: a, to: b }, userEvent: 'delete.cut' });
      view.focus();
    },
    paste: async () => {
      try {
        const t = await navigator.clipboard.readText();
        view.dispatch(view.state.replaceSelection(t.replace(/\r\n?/g, '\n')), {
          userEvent: 'input.paste',
          scrollIntoView: true,
        });
      } catch (e) {
        toast(_`读不到剪贴板，按 Ctrl+V 粘贴`);
      }
      view.focus();
    },
  },
};
addEventListener('blur', () => {
  if (pref('autosave') === 'leave') editor.unsaved.forEach(p => editor.save(p, true));
});
export const host = h('div', { id: 'editor' });
editor.mount(host); // 编辑窗口只有一个，在右栏和“文件”页之间搬
