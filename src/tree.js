// Git 树：主干在最左边一直往上长，分支从旁边长出来，合入时再收回主干。
import { _ } from './i18n.js';
import { who, writers } from './agent.js';
import { STATE, app, go, loadMore } from './app.js';
import { ago, h, icon } from './ui.js';

const COL = 16,
  ROW = 34,
  PAD = 14,
  TONES = 7;
// 给每个提交分一列；edges 记录每根枝从哪长到哪
export function lanes(nodes, trunk) {
  const at = new Map(nodes.map((n, i) => [n.hash, i])),
    live = [trunk ? { hash: trunk, tone: 0 } : null],
    rows = [],
    edges = [];
  let tone = 1;
  const free = () => {
    const k = live.findIndex((l, i) => !l && i > 0);
    return k > 0 ? k : Math.max(live.length, 1);
  };
  nodes.forEach((n, i) => {
    if (n.work) {
      rows.push({ col: 0, tone: 0, wide: 0 });
      edges.push({ from: i, a: 0, lane: 0, to: at.get(n.parents[0]), tone: 0, soft: true });
      return;
    }
    let mine = live.findIndex(l => l && l.hash === n.hash);
    if (mine < 0) {
      mine = free();
      live[mine] = { hash: n.hash, tone: (tone++ % (TONES - 1)) + 1 };
    }
    const own = live[mine],
      row = { col: mine, tone: own.tone, wide: 0 };
    live.forEach((l, k) => {
      if (l && k !== mine && l.hash === n.hash) live[k] = null;
    });
    n.parents.forEach((p, k) => {
      if (!at.has(p)) {
        if (k === 0) edges.push({ from: i, a: mine, lane: mine, to: nodes.length, b: mine, tone: own.tone });
        if (k === 0) live[mine] = { hash: '', tone: own.tone };
        return;
      }
      if (k === 0) {
        live[mine] = { hash: p, tone: own.tone };
        edges.push({ from: i, a: mine, lane: mine, to: at.get(p), tone: own.tone });
        return;
      }
      let l = live.findIndex(x => x && x.hash === p);
      if (l < 0) {
        l = free();
        live[l] = { hash: p, tone: (tone++ % (TONES - 1)) + 1 };
      }
      edges.push({ from: i, a: mine, lane: l, to: at.get(p), tone: live[l].tone });
    });
    if (!n.parents.length) live[mine] = null;
    row.wide = Math.max(mine, ...live.map((l, k) => (l ? k : 0)));
    rows.push(row);
  });
  edges.forEach(e => {
    if (e.b == null) e.b = rows[e.to].col;
    for (let r = e.from; r <= Math.min(e.to, rows.length - 1); r++)
      rows[r].wide = Math.max(rows[r].wide, r === e.to ? e.b : e.lane);
  });
  return { rows, edges };
}
const NS = 'http://www.w3.org/2000/svg',
  sv = (tag, a) => {
    const e = document.createElementNS(NS, tag);
    for (const k in a) e.setAttribute(k, a[k]);
    return e;
  };
const X = c => PAD + c * COL,
  Y = r => r * ROW + ROW / 2;
function curve({ from, a, lane, to, b }, last) {
  let d = `M${X(a)} ${Y(from)}`;
  const end = to >= last ? last * ROW : Y(to),
    half = ROW / 2;
  let y = Y(from);
  if (lane !== a) {
    if (to === from + 1 && lane !== b) return d + `C${X(a)} ${y + half} ${X(b)} ${end - half} ${X(b)} ${end}`;
    y += ROW;
    d += `C${X(a)} ${y - half} ${X(lane)} ${y - half} ${X(lane)} ${y}`;
  }
  if (lane !== b) {
    d += `V${end - ROW}C${X(lane)} ${end - half} ${X(b)} ${end - half} ${X(b)} ${end}`;
  } else d += `V${end}`;
  return d;
}

// 分支名对应的 PR：vibec/issue-3-pr-2
export const prOfRef = name => {
  const m = /^vibec\/issue-(\d+)(?:-pr-(\d+))?$/.exec(name);
  if (!m) return null;
  const i = app.issues.find(i => i.id === +m[1]);
  return i && { i, p: m[2] ? i.prs.find(p => p.n === +m[2]) : null, whole: !m[2] };
};
let known = null; // 上次画过的提交，用来让新长出来的动一下
export function tree() {
  const list = app.nodes,
    head = list.find(n => n.refs.some(r => r.current)),
    work = app.changed.filter(c => !c.vibec).length,
    nodes =
      work && head
        ? [{ hash: 'work', parents: [head.hash], refs: [], title: _`没提交的改动`, author: '', at: 0, work }, ...list]
        : list;
  const { rows, edges } = lanes(nodes, (head || list[0])?.hash),
    H = nodes.length * ROW,
    svg = sv('svg', {
      width: X(Math.max(...rows.map(r => r.wide), 0)) + PAD,
      height: H,
      class: 'lanes',
      'aria-hidden': 'true',
    }),
    root = app.root,
    old = known && known.root === root ? known.set : null;
  known = { root, set: new Set(list.map(n => n.hash)) };
  [...edges]
    .reverse()
    .forEach(e => svg.append(sv('path', { d: curve(e, nodes.length), class: `t${e.tone}${e.soft ? ' soft' : ''}` })));
  nodes.forEach((n, i) => {
    const r = rows[i],
      pr = n.refs.map(r => prOfRef(r.name)).find(x => x?.p && x.p.head === n.hash),
      x = X(r.col),
      y = Y(i),
      t = `t${r.tone}${old && !old.has(n.hash) && !n.work ? ' born' : ''}`;
    if (n.work) svg.append(sv('circle', { cx: x, cy: y, r: 5, class: t + ' hollow soft' }));
    else if (pr)
      svg.append(
        sv('rect', {
          x: x - 6,
          y: y - 6,
          width: 12,
          height: 12,
          rx: 3.5,
          class: t + (pr.p.status === 'review' ? ' wait' : ''),
        }),
      );
    else if (n === head)
      svg.append(
        sv('circle', { cx: x, cy: y, r: 7, class: t + ' hollow' }),
        sv('circle', { cx: x, cy: y, r: 3, class: t }),
      );
    else if (n.parents.length > 1)
      svg.append(
        sv('circle', { cx: x, cy: y, r: 5.5, class: t + ' hollow' }),
        sv('circle', { cx: x, cy: y, r: 2, class: t }),
      );
    else svg.append(sv('circle', { cx: x, cy: y, r: 4.5, class: t }));
  });
  const chip = r => {
    const v = prOfRef(r.name);
    if (!v)
      return h(
        'span.ref.r-' + r.kind + (r.current ? '.now' : ''),
        { title: r.name },
        r.kind === 'tag' ? '' : icon('git'),
        r.name,
      );
    if (v.whole)
      return (
        v.i.status === 'open' &&
        h(
          'button.ref.need',
          {
            title: v.i.title,
            onclick: e => {
              e.stopPropagation();
              go({ type: 'issue', id: v.i.id });
            },
          },
          _`需求 #${v.i.id}`,
        )
      );
    return (
      v.p &&
      h(
        'button.ref.pr.' + v.p.status,
        {
          title: v.p.desc?.title || '',
          onclick: e => {
            e.stopPropagation();
            go(v.p.status === 'doing' ? { type: 'issue', id: v.i.id } : { type: 'pr', id: v.i.id, n: v.p.n });
          },
        },
        `#${v.i.id} PR ${v.p.n}`,
        v.p.status !== 'merged' && h('em', null, STATE[v.p.status]),
      )
    );
  };
  const by = writers(),
    sel = app.where.hash,
    box = h(
      'div.gtree',
      {
        role: 'listbox',
        'aria-label': _`提交`,
        onkeydown: e => {
          const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
          if (!d) return;
          e.preventDefault();
          const all = [...box.querySelectorAll('.row')],
            k = all.indexOf(document.activeElement.closest('.row'));
          all[k + d]?.click();
          requestAnimationFrame(() => document.querySelector('.gtree .row.on')?.focus());
        },
      },
      svg,
      nodes.map((n, i) =>
        h(
          'div.row.r' + rows[i].tone + (n.hash === sel ? '.on' : '') + (n.work ? '.work' : ''),
          {
            tabIndex: 0,
            role: 'option',
            'aria-selected': String(n.hash === sel),
            style: `padding-left:${X(rows[i].wide) + PAD}px`,
            onclick: () =>
              go(n.work ? { type: 'commit' } : { type: 'git', hash: n.hash }, {
                replace: app.where.type === 'git' && !n.work,
              }),
            onkeypress: e => e.key === 'Enter' && e.target.click(),
          },
          n.refs.map(chip),
          h('span.t', { title: n.title }, n.title),
          h('small', null, n.work ? _`${n.work} 个文件` : by.has(n.hash) ? who(by.get(n.hash)) : n.author),
          h('time', null, n.at ? ago(n.at) : ''),
        ),
      ),
      app.more && h('button.older', { onclick: loadMore }, _`再往下看更早的`),
    );
  return box;
}
// 树有多大：提交、枝条、合入的 PR、这一周长了多少
export function growth() {
  const l = app.nodes,
    week = Date.now() - 7 * 864e5,
    names = l.flatMap(n => n.refs).filter(r => r.kind === 'branch');
  return {
    commits: l.length + (app.more ? '+' : ''),
    branches: names.length,
    merged: app.issues.flatMap(i => i.prs).filter(p => p.status === 'merged').length,
    fresh: l.filter(n => n.at > week).length,
  };
}
