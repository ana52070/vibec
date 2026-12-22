// 编辑器左边的改动标记：和上次提交比，新加、改过、删掉各一种颜色。点一下看原来是什么，能单独还原这一处。
import { _ } from './i18n.js';
import { Chunk } from '@codemirror/merge';
import { EditorState, RangeSetBuilder, StateEffect, StateField, Text } from '@codemirror/state';
import { GutterMarker, gutter } from '@codemirror/view';
import { paint } from './paint.js';
import { enter, h, icon } from './ui.js';

export const setBase = StateEffect.define();
const CONF = { scanLimit: 800, timeout: 250 };
const field = StateField.define({
  create: () => ({ base: null, chunks: [] }),
  update(v, tr) {
    for (const e of tr.effects)
      if (e.is(setBase)) {
        if (e.value == null) return { base: null, chunks: [] };
        const base = Text.of(e.value.split('\n'));
        return { base, chunks: Chunk.build(base, tr.newDoc, CONF) };
      }
    return v.base && tr.docChanged
      ? { base: v.base, chunks: Chunk.updateB(v.chunks, v.base, tr.newDoc, tr.changes, CONF) }
      : v;
  },
});
const kind = c => (c.fromA === c.toA ? 'new' : c.fromB === c.toB ? 'gone' : 'chg');
const linesIn = (doc, a, b) => (a === b ? 0 : doc.lineAt(Math.min(b, doc.length)).number - doc.lineAt(a).number + 1);
class Mark extends GutterMarker {
  constructor(k) {
    super();
    this.k = k;
    this.elementClass = 'g-' + k;
  }
  eq(o) {
    return o.k === this.k;
  }
}
const MARKS = { new: new Mark('new'), chg: new Mark('chg'), gone: new Mark('gone') };
const marks = view => {
  const { base, chunks } = view.state.field(field),
    b = new RangeSetBuilder(),
    doc = view.state.doc;
  if (!base) return b.finish();
  let last = 0;
  for (const c of chunks) {
    const k = kind(c),
      a = doc.lineAt(Math.min(c.fromB, doc.length)).number,
      z = k === 'gone' ? a : doc.lineAt(Math.min(c.endB, doc.length)).number;
    for (let n = Math.max(a, last + 1); n <= z; n++) {
      const at = doc.line(n).from;
      b.add(at, at, MARKS[k]);
      last = n;
    }
  }
  return b.finish();
};
// [新加几行, 改过几行, 删掉几行]
export function tally(state) {
  const v = state.field(field, false),
    n = { new: 0, chg: 0, gone: 0 };
  if (!v?.base) return null;
  for (const c of v.chunks) {
    const k = kind(c);
    n[k] += k === 'gone' ? linesIn(v.base, c.fromA, c.endA) : linesIn(state.doc, c.fromB, c.endB);
  }
  return n;
}

let pop = null;
const shut = () => {
    pop?.remove();
    pop = null;
    removeEventListener('pointerdown', away, true);
    removeEventListener('keydown', esc, true);
  },
  away = e => pop && !pop.contains(e.target) && shut(),
  esc = e => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      shut();
    }
  };
function peek(view, k) {
  shut();
  const { base, chunks } = view.state.field(field),
    c = chunks[k];
  if (!c) return;
  const doc = view.state.doc,
    line = doc.lineAt(Math.min(c.fromB, doc.length)),
    old = c.fromA === c.toA ? '' : base.sliceString(c.fromA, c.endA),
    step = d => () => {
      const j = (k + d + chunks.length) % chunks.length,
        at = Math.min(chunks[j].fromB, doc.length);
      view.dispatch({ selection: { anchor: at }, scrollIntoView: true });
      requestAnimationFrame(() => peek(view, j));
    };
  const back = () => {
      shut();
      view.dispatch({
        changes: {
          from: c.fromB,
          to: Math.min(c.toB, doc.length),
          insert: base.sliceString(c.fromA, Math.min(c.toA, base.length)),
        },
        userEvent: 'revert',
      });
      view.focus();
    },
    pre = h('pre');
  pre.innerHTML = paint(old).join('\n');
  pop = h(
    'div.peek',
    { role: 'dialog', 'aria-label': _`这一处改动` },
    h(
      'header',
      null,
      h('b', null, { new: _`这几行是新加的`, chg: _`原来是这样`, gone: _`这里删掉了` }[kind(c)]),
      h('span', null, _`第 ${k + 1} / ${chunks.length} 处`),
      chunks.length > 1 && [
        h('button.ib', { title: _`上一处`, 'aria-label': _`上一处`, onclick: step(-1) }, icon('left')),
        h('button.ib', { title: _`下一处`, 'aria-label': _`下一处`, onclick: step(1) }, icon('right')),
      ],
      !view.state.readOnly && h('button', { onclick: back }, icon('undo'), _`还原这一处`),
    ),
    old && pre,
  );
  document.body.append(pop);
  const at = view.coordsAtPos(line.from) || view.dom.getBoundingClientRect(),
    edge = view.contentDOM.getBoundingClientRect(),
    room = view.scrollDOM.getBoundingClientRect();
  pop.style.left = Math.min(Math.max(room.left + 4, edge.left), innerWidth - pop.offsetWidth - 12) + 'px';
  pop.style.top =
    (at.bottom + pop.offsetHeight + 10 > innerHeight ? Math.max(8, at.top - pop.offsetHeight - 6) : at.bottom + 4) +
    'px';
  enter(pop, 0, -4, 140);
  addEventListener('pointerdown', away, true);
  addEventListener('keydown', esc, true);
}
export const changeField = field;
export const changeGutter = gutter({
  class: 'cm-diffs',
  markers: marks,
  domEventHandlers: {
    mousedown(view, block) {
      const n = view.state.field(field).chunks.findIndex(c => {
        const doc = view.state.doc,
          a = doc.lineAt(Math.min(c.fromB, doc.length)).from,
          z = kind(c) === 'gone' ? a : Math.min(c.endB, doc.length);
        return block.from >= a && block.from <= z;
      });
      if (n < 0) return false;
      setTimeout(() => peek(view, n));
      return true;
    },
  },
});
