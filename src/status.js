// 编辑器底下的一行状态，和编辑区的右键菜单。
import { _ } from './i18n.js';
import { app, go } from './app.js';
import { editor, langName } from './editor.js';
import { copyPath, revealInTree } from './files.js';
import { openFind } from './find.js';
import { combo } from './keys.js';
import { menu } from './nav.js';
import { pref, setPref } from './prefs.js';
import { search } from './search.js';
import { seeOnCanvas } from './stage.js';
import { copy, h, icon, toast } from './ui.js';

export const status = h('div', { id: 'ebar' });
let was = '';
const units = [
  ['  ', _`2 个空格`],
  ['    ', _`4 个空格`],
  ['        ', _`8 个空格`],
  ['\t', _`Tab 键`],
];
status.draw = () => {
  const i = status.isConnected && editor.info;
  if (!i) {
    was = '';
    return;
  }
  const key = JSON.stringify([i, pref('wrap'), editor.path, app.changed.length]);
  if (key === was) return;
  was = key;
  const c = i.changes,
    any = c && (c.new || c.chg || c.gone),
    b = (text, title, onclick, more) => h('button', { title, onclick, ...more }, text),
    enc = (i.encoding || 'utf-8').toUpperCase();
  status.replaceChildren(
    b(_`行 ${i.line}，列 ${i.col}`, _`跳到某一行  Ctrl+G`, () => search(':')),
    ...[
      i.cursors > 1 && h('span', null, _`${i.cursors} 个光标`),
      i.picked > 0 && h('span', null, _`选中 ${i.picked} 个字符`),
      any &&
        b(
          [
            c.new > 0 && h('i.g-new', null, '+' + c.new),
            c.chg > 0 && h('i.g-chg', null, '~' + c.chg),
            c.gone > 0 && h('i.g-gone', null, '−' + c.gone),
          ].filter(Boolean),
          _`和上次提交比：新加、改过、删掉的行。点一下看全部改动`,
          () =>
            app.changed.some(x => x.path === editor.path)
              ? go({ type: 'commit', path: editor.path })
              : toast(_`保存以后才能对比`),
        ),
      h('span.grow'),
      b(_`自动换行`, _`自动换行  Alt+Z`, () => setPref('wrap', !pref('wrap')), {
        'aria-pressed': String(pref('wrap')),
      }),
      b(_`缩进：` + (i.unit === '\t' ? 'Tab' : i.unit.length + _` 格`), _`这个文件用什么缩进`, e =>
        menu(
          e.currentTarget,
          units.map(([u, t]) => ({
            text: t,
            on: u === i.unit,
            run: () => {
              editor.unit = u;
              editor.focus();
            },
          })),
        ),
      ),
      h('span', { title: _`文件编码，保存时不变` }, enc + (i.bom ? ' BOM' : '')),
      h('span', { title: _`换行符，保存时不变` }, i.eol === '\r\n' ? 'CRLF' : 'LF'),
      h('span', null, langName(editor.path)),
    ].filter(Boolean),
  );
};
editor.onState = () => status.draw();

editor.onMenu = (e, pos) => {
  const p = editor.path,
    ro = !!editor.readonly,
    word = editor.word,
    sel = editor.picked,
    line = editor.line,
    fn = app.graph?.functions
      .filter(f => f.file === p && f.line && line >= f.line && line < f.line + (f.code?.length || 1))
      .sort((a, b) => b.line - a.line)[0],
    r = editor.run;
  menu(
    e,
    [
      word && { icon: 'next', text: _`转到定义`, right: 'F12', run: r.def },
      word && { icon: 'findall', text: _`找所有用到它的地方`, right: 'Shift+F12', run: r.uses },
      fn && { icon: 'canvas', text: _`在画布上看这个函数`, run: () => seeOnCanvas(fn.id) },
      { icon: 'fn', text: _`本文件的函数`, right: 'Ctrl+Shift+O', run: () => search('@') },
      { sep: true },
      { icon: 'cut', text: _`剪切`, right: 'Ctrl+X', off: ro, run: () => r.copy(true) },
      { icon: 'copy', text: _`复制`, right: 'Ctrl+C', run: () => r.copy() },
      { icon: 'paste', text: _`粘贴`, right: 'Ctrl+V', off: ro, run: r.paste },
      { text: _`全选`, right: 'Ctrl+A', run: r.all },
      { sep: true },
      { text: _`切换注释`, right: 'Ctrl+/', off: ro, run: r.comment },
      sel &&
        !sel.includes('\n') && {
          icon: 'search',
          text: _`在所有文件里搜它`,
          right: combo('find'),
          run: () => openFind({ text: sel, regex: false }),
        },
      { text: _`全部折起来`, run: r.foldAll },
      { text: _`全部展开`, run: r.unfoldAll },
      { sep: true },
      {
        text: _`复制位置`,
        sub: `${p}:${line}`,
        run: async () => {
          await copy(`${p}:${line}`);
          toast(_`已复制 ${p}:${line}，可以直接贴给 AI`);
        },
      },
      { icon: 'copy', text: _`复制文件路径`, run: copyPath(p, true) },
      app.where.type === 'file' && { icon: 'aim', text: _`在文件树里找到它`, run: () => revealInTree(p) },
    ].filter(Boolean),
  );
};
