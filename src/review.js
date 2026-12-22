// 把改之前和改之后的两张图合成一张：删掉的放回原位，改过的带上原来的文字，挪过的认出来。
import { indexOf, strays, walk } from './canvas.js';
import { clone } from './ui.js';

const FIELDS = ['t', 'c', 'kind', 'no', 'call', 'rel', 'off', 'shared'];
const plain = v => (Array.isArray(v) || v == null ? '' : v); // if 的 no 是步骤列表，不算文字
const listAt = (index, fns, key) => {
  const [p, k] = key.split(':');
  return k ? index[p]?.s[k] : fns.find(f => f.id === p)?.steps;
};

export function overlay(head) {
  const R = head.review,
    before = R.before || { functions: [] },
    B = indexOf(before.functions),
    N = indexOf(head.functions),
    was = Object.fromEntries(before.functions.map(f => [f.id, f]));
  const fns = clone(head.functions),
    U = indexOf(fns),
    marks = {},
    fnm = {},
    stops = [],
    has = id => fns.some(f => f.id === id);

  // 改过、新加、挪动
  for (const id in N) {
    if (!B[id]) {
      marks[id] = { kind: 'new' };
      continue;
    }
    const now = N[id].s,
      old = B[id].s,
      diff = FIELDS.filter(k => plain(now[k]) !== plain(old[k]));
    if (diff.length || R.steps[id])
      marks[id] = { kind: 'chg', was: Object.fromEntries(diff.map(k => [k, plain(old[k])])) };
    if (N[id].key !== B[id].key) (marks[id] ||= { kind: 'move' }).moved = true;
  }
  head.functions.forEach(f =>
    walk(
      f.steps,
      (l, key) => {
        const stay = l.filter(s => B[s.id]?.key === key);
        strays(stay.map(s => B[s.id].i)).forEach(i => {
          (marks[stay[i].id] ||= { kind: 'move' }).moved = true;
        });
      },
      f.id,
    ),
  );

  // 删掉的步骤放回原来的位置
  const gone = s => {
    const c = clone(s);
    for (const k of ['body', 'yes', 'no']) if (Array.isArray(c[k])) c[k] = c[k].filter(x => !N[x.id]).map(gone);
    marks[c.id] = { kind: 'gone' };
    return c;
  };
  for (const f of before.functions) {
    if (!has(f.id)) {
      fns.push({ ...clone(f), steps: f.steps.filter(s => !N[s.id]).map(gone) });
      fnm[f.id] = { kind: 'gone' };
      continue;
    }
    walk(
      f.steps,
      (l, key) =>
        l.forEach((s, i) => {
          const parent = key.split(':');
          if (N[s.id] || (parent[1] && !N[parent[0]])) return;
          let to = listAt(U, fns, key),
            at = 0;
          if (!Array.isArray(to)) {
            to = U[parent[0]].l;
            at = to.indexOf(U[parent[0]].s) + 1;
          }
          for (let j = i - 1; j >= 0; j--) {
            const k = to.findIndex(x => x.id === l[j].id);
            if (k >= 0) {
              at = k + 1;
              break;
            }
          }
          to.splice(at, 0, gone(s));
        }),
      f.id,
    );
  }
  // 换了调用对象：旧的那根线也留着，画成断开的
  for (const id in marks) {
    const o = marks[id].was;
    if (!o || !('call' in o)) continue;
    const s = U[id].s;
    s.newcall = true;
    if (o.call && has(o.call)) s.oldcall = { to: o.call, rel: B[id].s.rel || '' };
  }

  for (const f of head.functions)
    if (R.new_fns.includes(f.id) || !was[f.id]) fnm[f.id] = { kind: 'new' };
    else if (R.quiet.includes(f.id) && !changed(f)) fnm[f.id] = { kind: 'quiet' };
    else if (R.fns.includes(f.id)) fnm[f.id] = { kind: 'chg' };
  function changed(f) {
    let yes = false;
    walk(fns.find(x => x.id === f.id).steps, l => l.forEach(s => (yes ||= !!marks[s.id])));
    return yes;
  }

  // 要看的每一处，按图上从上到下的顺序编号。整个新加或删掉的函数算一处
  const add = (m, s) => {
    m.no = stops.length + 1;
    m.key = s.key;
    stops.push({ ...s, no: m.no, mark: m.kind });
  };
  for (const f of fns) {
    const m = fnm[f.id];
    if (m && m.kind !== 'chg') add(m, { kind: 'fn', key: 'fn:' + f.id, id: f.id, fn: f.id, label: f.title });
    if (m && ['new', 'gone'].includes(m.kind)) {
      walk(f.steps, l =>
        l.forEach(s => {
          if (marks[s.id]?.moved)
            add(marks[s.id], { kind: 'step', key: 'step:' + s.id, id: s.id, fn: f.id, label: s.t });
        }),
      );
      continue;
    }
    walk1(f.steps, s => {
      const k = marks[s.id];
      if (k) add(k, { kind: 'step', key: 'step:' + s.id, id: s.id, fn: f.id, label: s.t });
      return k?.kind !== 'new' && k?.kind !== 'gone';
    });
  }
  for (const file of new Set(R.outside.map(o => o.file)))
    add({ kind: 'file' }, { kind: 'file', key: 'file:' + file, file, label: file.slice(file.lastIndexOf('/') + 1) });
  return { graph: { ...head, functions: fns, review: { ...R, marks, fnm, seen: () => false } }, before, stops, B };
}
// 按阅读顺序走；visit 返回 false 就不再往里走（新加的判断连同里面的步骤算一处）
function walk1(list, visit) {
  for (const s of list)
    if (visit(s)) for (const k of ['body', 'yes', 'no']) if (Array.isArray(s[k])) walk1(s[k], visit);
}

export const isSeen = (p, s) =>
  p.seen.includes(s.key) ||
  (s.kind === 'file' && p.seen.includes('outside:' + s.file)) ||
  (s.kind !== 'file' && p.seen.includes(s.fn));
