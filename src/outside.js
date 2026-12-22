// 画布外的改动：不丢给人一堆红绿行。一段一段看，每段先说人话；配置直接列数值；程序查出谁在用它，点一下回到画布。
import { _ } from './i18n.js';
import { mark, writer } from './agent.js';
import { api } from './api.js';
import { app, attempt, prOf } from './app.js';
import { canvas } from './canvas.js';
import { fileIcon } from './icons.js';
import { codeView, isCode } from './paint.js';
import { drawPanel, foot } from './panel.js';
import { drawDock, spot } from './pr.js';
import { pref } from './prefs.js';
import { rich } from './rich.js';
import { diffOf } from './stage.js';
import { $, $$, baseName, enter, h, icon, signed, store, toast } from './ui.js';

const SKIP = {
    space: _`只动了空格和换行`,
    comment: _`只动了注释`,
    include: _`只动了引用的头文件`,
    moved: _`原样搬了个位置`,
  },
  MARK = { new: _`新加的`, chg: _`改过`, gone: _`删掉的` };
// 一个 PR 只问一次；差异也留着，来回翻不用等
export const facts = v =>
  (v.facts ||= api
    .outside({ root: app.root, id: v.id, n: v.n })
    .catch(() => ({ files: [] }))
    .then(o => ((v.out = Object.fromEntries(o.files.map(f => [f.path, f]))), v.out)));
const rowsOf = (v, file) => {
  const m = (v.rows ||= new Map());
  if (!m.has(file))
    m.set(
      file,
      api
        .diff({ root: app.root, path: file, base: v.r.base, head: v.r.head })
        .catch(e => (m.delete(file), toast(e.message, { bad: true }), null)),
    );
  return m.get(file);
};
const lines = x =>
  x.new[1]
    ? x.new[1] > 1
      ? _`第 ${x.new[0]}–${x.new[0] + x.new[1] - 1} 行`
      : _`第 ${x.new[0]} 行`
    : _`原第 ${x.old[0]} 行起，删掉 ${x.old[1]} 行`;
export const segments = (v, file) => (v?.segs?.file === file ? v.segs : null);

// 连着的一串加减行是一段，和后台数法一致；前后各带三行没变的
function cut(rows) {
  const out = [];
  let i = 0;
  while (i < rows.length) {
    if (!'+-'.includes(rows[i][0])) {
      i++;
      continue;
    }
    const a = i;
    while (i < rows.length && '+-'.includes(rows[i][0])) i++;
    out.push({ a, b: i });
  }
  let used = 0;
  out.forEach((s, k) => {
    const stop = out[k + 1]?.a ?? rows.length;
    s.from = s.a;
    s.to = s.b;
    while (s.from > used && s.a - s.from < 3 && rows[s.from - 1][0] === ' ') s.from--;
    while (s.to < stop && s.to - s.b < 3 && rows[s.to][0] === ' ') s.to++;
    used = s.to;
  });
  return out;
}

export async function cover(s) {
  const was = $('#cover'),
    v = app.pr;
  if (!s) {
    if (was) {
      was.remove();
      v.segs = null;
      if (v.stops[v.i]?.kind === 'file') canvas.fit();
    }
    return;
  }
  if (was?.dataset.file === s.file) return;
  const box = was || h('section', { id: 'cover' });
  box.dataset.file = s.file;
  box.setAttribute('aria-label', s.file + _` 的改动`);
  v.segs = null;
  if (!was) {
    box.append(head(s, v), h('div.cbody', null, h('p.none', null, '…')), h('div.csay'));
    $('#views').append(box);
    enter(box, 0, 14, 200);
  }
  const [rows, out] = await Promise.all([rowsOf(v, s.file), facts(v)]);
  if (!box.isConnected || box.dataset.file !== s.file || app.pr !== v) return;
  fill(box, s, v, rows, out[s.file], !!was);
  drawDock();
  drawPanel(true);
  const after = v.stops.slice(v.i + 1).find(x => x.kind === 'file');
  if (after) rowsOf(v, after.file); // 下一个先读好
}
export const uncover = () => $('#cover') && $('#stage').dataset.show === 'canvas' && (cover(), true);
const whole = () => store.get('whole') === true;
const head = (s, v) => {
  const size = v.r.files.find(f => f[0] === s.file) || [];
  return h(
    'header',
    null,
    fileIcon(s.file),
    h('div', null, h('b', null, baseName(s.file)), h('span', { title: s.file }, s.file)),
    h('span.tag', { title: _`画布没画到这里，是程序比对源码发现的` }, _`画布外`),
    signed(size[1] || 0, size[2] || 0),
    h(
      'button.quiet',
      {
        title: whole() ? _`换成一段一段看` : _`换成整份差异`,
        onclick: () => {
          store.set('whole', !whole());
          const b = $('#cover');
          b.dataset.file = '';
          cover(s);
        },
      },
      icon(whole() ? 'stack' : 'code'),
      whole() ? _`分段看` : _`整份差异`,
    ),
    h('button', { title: 'Esc', onclick: () => cover() }, icon('canvas'), _`回到画布`),
  );
};

// 里面整个换掉，外框一直不透明，所以底下的画布不会露出来
function fill(box, s, v, rows, o, swap) {
  const say = h('div.csay'),
    write = () => say.replaceChildren(...[foot(prOf(), s.file, '', '', write)].filter(Boolean));
  write();
  let body;
  if (!rows) body = h('p.none', null, _`读不到差异`);
  else if (whole() || !rows.some(r => '+-'.includes(r[0]))) body = diffOf(rows, s.file);
  else body = guide(s.file, v, rows, o || { hunks: [], fns: [], values: [] });
  box.replaceChildren(head(s, v), h('div.cbody', null, body), say);
  if (swap) enter(body, 0, 8, 180);
}

function guide(file, v, rows, o) {
  const p = prOf(),
    parts = cut(rows),
    told = Object.values(v.out).some(f => f.hunks.some(x => x.say.length)),
    main = [],
    cards = parts.map((c, k) => {
      const x = o.hunks[k] || { old: [0, 0], new: [rows[c.a][1] || 0, 1], inside: '', func: '', skip: '', say: [] };
      return { k, c, x, quiet: !!(x.inside || (x.skip && pref('skim') && !x.say.length)) };
    });
  if (cards.every(c => c.quiet)) cards.forEach(c => (c.quiet = !!c.x.inside));
  const loose = o.values.filter(
      a => !cards.some(c => a.line && a.line >= c.x.new[0] && a.line < c.x.new[0] + c.x.new[1]),
    ),
    read = c => o.values.filter(a => a.line && a.line >= c.x.new[0] && a.line < c.x.new[0] + c.x.new[1]);
  const box = h(
    'div.guide',
    null,
    h(
      'div.gin',
      null,
      impact(o, v),
      !told &&
        cards.some(c => !c.quiet) &&
        h(
          'div.gtip',
          null,
          h('span', null, _`这个 PR 没带逐段说明。`),
          prOf().status === 'review' &&
            h(
              'button',
              { onclick: () => write(_`请给画布外的每一段改动补一句说明：这段做了什么、为什么要改。`) },
              _`让 AI 补上`,
            ),
        ),
      (o.notes || []).map((t, j) =>
        h(
          'div.hsay',
          { title: _`这条说明没有对上具体哪一段` },
          h('i', null, mark(writer(p))),
          rich(t.say, `hn${app.root}${v.id}/${v.n}/${file}/${j}`),
        ),
      ),
      loose.length > 0 &&
        h('article.hk', null, h('header', null, icon('info'), h('b', null, _`数值变化`)), table(loose)),
    ),
  );
  for (const c of cards) box.firstChild.append(c.quiet ? folded(c) : card(c, main.push(c)));
  v.segs = { file, at: 0, list: main, cards };
  if (main[0] && main.length > 1) main[0].el.classList.add('on');
  return box;

  function folded(c) {
    const b = h(
      'button.hq',
      {
        title: _`点开看`,
        onclick: () => {
          b.replaceWith(card(c));
        },
      },
      icon('right'),
      h(
        'span',
        null,
        c.x.inside
          ? _`画布上的 ${v.graph.functions.find(f => f.id === c.x.inside)?.title || c.x.func}，在图上看`
          : SKIP[c.x.skip] + (c.x.from ? _`，原来在第 ${c.x.from} 行` : ''),
      ),
      h('small', null, lines(c.x)),
    );
    return b;
  }
  function card(c, no) {
    const { x } = c,
      vals = read(c),
      part = rows.slice(c.c.from, c.c.to),
      code = () => codeView(part, { fold: false, plain: !isCode(file) }),
      n = op => rows.slice(c.c.a, c.c.b).filter(r => r[0] === op).length;
    const body = h('div.hb', null, vals.length ? table(vals) : code()),
      raw =
        vals.length > 0 &&
        h(
          'button.quiet',
          {
            onclick: () => {
              const t = body.firstChild.tagName === 'TABLE';
              body.replaceChildren(t ? code() : table(vals));
              raw.textContent = t ? _`看数值` : _`看原文`;
            },
          },
          _`看原文`,
        );
    return (c.el = h(
      'article.hk',
      { 'data-k': c.k },
      h(
        'header',
        null,
        no && h('i.num', null, String(no)),
        h('b', { title: x.func }, x.func || (vals.length ? _`数值变化` : _`这一段`)),
        h('span', null, lines(x)),
        x.skip && h('em', null, SKIP[x.skip]),
        raw,
        prOf().status === 'review' &&
          h(
            'button.quiet',
            { title: _`针对这一段写意见`, onclick: () => write(`${lines(x)}：`) },
            icon('talk'),
            _`意见`,
          ),
        signed(n('+'), n('-')),
      ),
      x.say.map((t, j) =>
        h(
          'div.hsay',
          null,
          h('i', { title: writer(p) + _` 说` }, mark(writer(p))),
          rich(t, `hk${app.root}${v.id}/${v.n}/${file}/${c.k}/${j}`),
        ),
      ),
      told &&
        !x.say.length &&
        !x.skip &&
        !x.inside &&
        h(
          'div.hsay.none',
          null,
          icon('warn'),
          h('span', null, _`AI 没解释这一段`),
          prOf().status === 'review' &&
            h('button.link', { onclick: () => write(_`${lines(x)}：这一段做了什么，为什么要改？`) }, _`问它`),
        ),
      body,
    ));
  }
}
const table = list =>
  h(
    'table.vals',
    null,
    h(
      'tbody',
      null,
      list.map(a =>
        h(
          'tr',
          null,
          h('th', { title: a.key }, a.key),
          h('td', null, a.old == null ? h('span.nil', null, _`没有`) : h('del', null, a.old)),
          h('td.to', null, icon('next')),
          h('td', null, a.new == null ? h('span.nil', null, _`删掉了`) : h('ins', null, a.new)),
        ),
      ),
    ),
  );
const write = t => {
  const a = $('.csay textarea');
  if (!a) return;
  a.value = a.value.trim() ? a.value.trimEnd() + '\n' + t : t;
  a.focus();
  a.setSelectionRange(a.value.length, a.value.length);
};

// 谁在用改过的函数：左边是画布上的调用处，右边是这次改的
function impact(o, v) {
  if (!o.fns?.length) return null;
  const fn = id => v.graph.functions.find(f => f.id === id),
    top = o.fns.slice(0, 8);
  const user = u =>
    u.func && fn(u.func)
      ? h(
          'button.iu',
          {
            style: `--s:${canvas.color(u.func)}`,
            title: _`${u.path}:${u.line}　点一下到画布上看`,
            onclick: () => back(u),
          },
          h('b', null, fn(u.func).title),
          u.step && v.U[u.step] && h('small', null, v.U[u.step].s.t),
        )
      : h(
          'span.iu.off',
          { title: _`${u.path}:${u.line}　画布没画到` },
          h('b', null, u.name || baseName(u.path)),
          h('small', null, `${baseName(u.path)}:${u.line}`),
        );
  return h(
    'section.imp',
    null,
    h(
      'header',
      null,
      icon('share'),
      h('b', null, _`改动影响谁`),
      h('small', { title: _`程序按名字在源码里查的，通过函数指针、宏间接调用的可能查不到` }, _`按名字查出来的`),
    ),
    top.map(f =>
      h(
        'div.irow',
        null,
        h(
          'div.ius',
          null,
          f.users.length ? f.users.slice(0, 6).map(user) : h('span.iu.off', null, h('b', null, _`没找到谁在用它`)),
          (f.more > 0 || f.users.length > 6) &&
            h('span.more', null, _`还有 ${f.more + Math.max(0, f.users.length - 6)} 处`),
        ),
        h('i.wire'),
        h('div.it.' + f.mark, null, h('b', { title: f.name }, f.name), h('small', null, MARK[f.mark])),
      ),
    ),
    o.fns.length > 8 && h('p.dim', null, _`另外 ${o.fns.length - 8} 个函数也改了`),
  );
}
function back(u) {
  cover();
  if (u.step && app.pr.U[u.step]) spot({ type: 'step', id: u.step }, u.func);
  else spot({ type: 'fn', id: u.func }, u.func);
}

// 走到第几段。回车先走完这个文件里的几段，再算看过
export function toSegment(k) {
  const g = app.pr?.segs,
    c = g?.list[k];
  if (!c) return false;
  g.at = k;
  $$('#cover .hk.on').forEach(e => e.classList.remove('on'));
  c.el.classList.add('on');
  c.el.scrollIntoView({
    block: c.el.offsetHeight > $('.cbody').clientHeight - 40 ? 'start' : 'center',
    behavior: 'smooth',
  });
  drawDock();
  drawPanel(true);
  return true;
}
export const nextSegment = () => {
  const g = app.pr?.segs;
  return !!g && pref('bySegment') && g.at < g.list.length - 1 && toSegment(g.at + 1);
};
export const segmentLine = (g, c) => ({
  text:
    c.x.say[0]
      ?.replace(/<[^>]*>|[*`#]/g, '')
      .trim()
      .split('\n')[0] ||
    c.x.func ||
    _`这一段`,
  sub: c.x.new[1] > 1 ? `${c.x.new[0]}–${c.x.new[0] + c.x.new[1] - 1}` : String(c.x.new[1] ? c.x.new[0] : c.x.old[0]),
});
