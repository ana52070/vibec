// 需求和 PR 的页面：对话、画布改动、代码改动。画布改动是主角。
import { _ } from './i18n.js';
import { handButtons } from './plugins/builtin.js';
import { api } from './api.js';
import {
  STATE,
  app,
  attempt,
  copyPrompt,
  draw,
  go,
  handPrompt,
  issueOf,
  nextReview,
  prOf,
  put,
  ready,
  tick,
} from './app.js';
import { temp } from './issues.js';
import { face, replier, starter, who, writer } from './agent.js';
import { canvas, indexOf, second } from './canvas.js';
import { cover, nextSegment } from './outside.js';
import { pref } from './prefs.js';
import { drawPanel, inSide, openSide } from './panel.js';
import { refocus, uatCard, uatPlan } from './uat.js';
import { isSeen, overlay } from './review.js';
import { rich } from './rich.js';
import { bar, diffOf, drawn, hello, layout, loadDrawn, notice, show } from './stage.js';
import { $, $$, ago, h, icon, iconButton, slide, store, toast } from './ui.js';

export const pill = s =>
  h(
    'span.pill.' + s,
    null,
    icon({ merged: 'merge', done: 'check', closed: 'close', open: 'issue' }[s] || 'pr'),
    { open: _`进行中`, done: _`已完成`, closed: _`已关掉` }[s] || STATE[s],
  );
const tabs = (list, cur, to, ...right) => {
  $('#tabs').replaceChildren(
    h(
      'div.tabs',
      { role: 'tablist' },
      list
        .filter(Boolean)
        .map(([k, t, ic, n]) =>
          h(
            'button' + (k === cur ? '.on' : ''),
            { role: 'tab', 'aria-selected': String(k === cur), onclick: () => to(k) },
            icon(ic),
            h('span', null, t),
            n != null && h('i', null, String(n)),
          ),
        ),
    ),
    ...right.filter(Boolean),
  );
  slide($('#tabs .tabs'), 'tabs');
  const m = $('#tabs .modes');
  if (m) slide(m, 'modes');
};
const act = fn => e => attempt(fn, e.currentTarget);
const head = (title, no, ...meta) => {
  $('#bar').className = 'tall';
  $('#bar').replaceChildren(
    h('div.what', null, h('h1', { title }, title, h('em', null, no)), h('div.meta', null, ...meta)),
  );
};
const branch = t => h('code.br', null, t);
const row = (ic, tone, ...text) =>
  h('div.ev' + (tone ? '.' + tone : ''), null, h('i.dotic', null, icon(ic)), h('p', null, ...text));
const me = () => h('i.face', { 'aria-hidden': 'true' }, _`我`);
const card = (face, title, ...body) =>
  h('div.say', null, face, h('section.card', null, h('header', null, ...[title].flat()), ...body));
const when = at =>
  at ? h('time', { title: new Date(at).toLocaleString(document.documentElement.lang) }, ago(at)) : '';
const stepName = id => app.pr?.U?.[id]?.s.t;

// ========== PR ==========
export function stagePR(keep) {
  const w = app.where,
    i = issueOf(),
    p = prOf(),
    v = app.pr,
    tab = w.tab || 'talk';
  if (!v || v.head !== p.head) load(i, p);
  const ok = app.pr.stops,
    waitSay = p.comments.length;
  head(
    p.desc?.title || `PR ${p.n}`,
    `#${i.id} PR ${p.n}`,
    pill(p.status),
    who(writer(p)),
    h('span', null, _`想把改动合进 `),
    branch(`vibec/issue-${i.id}`),
    h('span', null, _` 来自 `),
    branch(p.branch),
  );
  const modes = [
    ['one', _`叠在一起`, 'stack'],
    ['two', _`左右对照`, 'half'],
    drawn(i) && ['mine', _`我画的 / AI 做的`, 'pen'],
  ].filter(Boolean);
  tabs(
    [
      ['talk', _`对话`, 'talk', waitSay || null],
      ['canvas', _`画布改动`, 'canvas', ok ? ok.length : null],
      ['code', _`代码改动`, 'code', p.size.files],
    ],
    tab,
    k => go({ ...w, tab: k }),
    tab === 'canvas' &&
      ok &&
      h(
        'div.modes',
        null,
        modes.map(([k, t, ic]) =>
          h(
            'button' + (k === mode(i) ? '.on' : ''),
            {
              title: t,
              'aria-pressed': String(k === mode(i)),
              onclick: () => {
                store.set('compare', k);
                draw();
              },
            },
            icon(ic),
            h('span', null, t),
          ),
        ),
      ),
  );
  if (tab === 'talk') return talkPage(i, p, keep);
  if (app.pr.error) return hello(_`这个 PR 打不开`, app.pr.error);
  if (!ok) return show('page', h('p.none', null, _`正在比对改动…`));
  if (tab === 'code') return codePage(i, p);
  if (keep && $('#stage').dataset.show === 'canvas') return drawDock();
  reviewCanvas(i);
}
async function load(i, p) {
  const v = (app.pr = { head: p.head, id: i.id, n: p.n }),
    root = app.root;
  try {
    const [g, commits] = await Promise.all([
        api.review({ root, id: i.id, n: p.n }),
        api.commits({ root, base: p.base, head: p.head }).catch(() => []),
        loadDrawn(i),
      ]),
      o = overlay(g);
    Object.assign(v, o, { plain: g, r: o.graph.review, U: indexOf(o.graph.functions), commits, i: 0 });
    v.r.seen = key => {
      const q = prOf(),
        s = v.stops.find(s => s.key === key);
      return !!(q && s && isSeen(q, s));
    };
    v.i = Math.max(
      0,
      v.stops.findIndex(s => !v.r.seen(s.key)),
    );
  } catch (e) {
    v.error = e.message;
  }
  if (app.pr === v) draw();
}
const mode = i => {
  const m = store.get('compare') || 'one';
  return m === 'mine' && !drawn(i) ? 'one' : m;
};

// ---------- 画布改动 ----------
function reviewCanvas(i) {
  const v = app.pr,
    m = mode(i),
    d = drawn(i),
    cap = (a, b) => {
      $('#view2').dataset.cap = a;
      $('#view').dataset.cap = b;
    };
  show(m === 'one' ? 'canvas' : 'two');
  if (m === 'mine') {
    const at = Object.fromEntries(d.doc.fns.map(f => [f.id, { x: f.x, y: f.y, w: f.w }]));
    canvas.show({ graph: v.graph, mode: 'review', layout: { manual: true, at } });
    second.show({ graph: d.graph, doc: d.doc, mode: 'ro', layout: {} });
    cap(_`我画的`, _`AI 做的，到 PR ${v.n} 为止`);
  } else canvas.show({ graph: v.graph, mode: 'review', layout: layout() });
  if (m === 'two') {
    // 两边照同一套位置摆，看起来才对得上
    const l = canvas.places(),
      has = (g, keep) => ({
        ...v.r,
        marks: Object.fromEntries(
          Object.entries(v.r.marks)
            .filter(([k, x]) => keep(x))
            .map(([k, x]) => [k, { ...x, was: null }]),
        ),
        fnm: Object.fromEntries(Object.entries(v.r.fnm).filter(([k, x]) => keep(x))),
      });
    canvas.show({ graph: { ...v.plain, review: has(v.plain, x => x.kind !== 'gone') }, mode: 'review', layout: l });
    second.show({ graph: { ...v.before, review: has(v.before, x => x.kind !== 'new') }, mode: 'review', layout: l });
    second.dock.hidden = true;
    cap(_`改之前`, _`改之后`);
  }
  if (m !== 'one') {
    canvas.hooks.view = x => second.look(x);
    second.hooks.view = x => canvas.look(x);
    second.look(canvas.view);
  }
  toStop(v.i, true);
}
const both = q =>
  [canvas, second].filter(c => (c === canvas || $('#stage').classList.contains('two')) && c.graph && c.exists(q));
// 去看第 k 处。quiet：右边的面板不换；show：右边收着也展开
export function toStop(k, quiet, show) {
  const v = app.pr,
    s = v?.stops?.[k];
  if (!s) {
    if (v?.stops) drawDock();
    return;
  }
  v.i = k;
  v.at = { fn: s.fn, step: s.kind === 'step' ? s.id : '', file: s.file || '' };
  canvas.pick(null, true);
  if (s.kind !== 'file') {
    const q = { type: s.kind, id: s.id },
      c = both(q);
    c.forEach(c => c.pick(q, true));
    if (c[0]) c[0].focus(s.fn, s.kind === 'step' ? s.id : null);
  }
  cover(s.kind === 'file' ? s : null);
  drawDock();
  quiet && s.mark !== 'quiet' ? drawPanel() : openSide('code', show || s.mark === 'quiet'); // 图上看不出变化的，一定要把代码摆出来
}
// 在图上点了一块：是要看的那几处就跳过去，不是也能看它的代码
export function picked(q) {
  const v = app.pr;
  if (!q || q.type === 'link' || !v?.stops) return;
  const s = q.type === 'step' ? v.U[q.id] : null,
    fn = q.type === 'fn' ? q.id : s?.f.id;
  if (!fn) return;
  const k = v.stops.findIndex(x => (q.type === 'step' ? x.key === 'step:' + q.id : x.key === 'fn:' + fn));
  if (k >= 0) v.i = k;
  v.at = { fn, step: q.type === 'step' ? q.id : '', file: '' };
  both(q).forEach(c => c.pick(q, true));
  cover();
  drawDock();
  openSide('code', pref('popup'));
}
export const spot = (q, fn) => {
  picked(q);
  canvas.focus(fn, q.type === 'step' ? q.id : null);
};
const left = () => app.pr.stops.filter(s => !app.pr.r.seen(s.key)),
  KIND = {
    new: _`新加的`,
    chg: _`改过`,
    gone: _`删掉的`,
    move: _`挪了位置`,
    quiet: _`图没变，代码变了`,
    file: _`画布外`,
  };
export function drawDock() {
  const v = app.pr,
    p = prOf(),
    s = v.stops[v.i],
    n = v.stops.length,
    open = p.status === 'review',
    rest = left().length,
    d = canvas.dock;
  const g = v.segs?.list.length > 1 ? v.segs : null,
    more = g && pref('bySegment') && g.at < g.list.length - 1;
  d.hidden = false;
  d.classList.add('review');
  if (!s)
    return d.replaceChildren(
      h('span.txt', null, _`这个 PR 没有改到画布上的东西`),
      h('button.go', { onclick: () => go({ ...app.where, tab: 'code' }) }, _`看代码改动`),
    );
  d.replaceChildren(
    iconButton('left', _`上一处  ←`, () => toStop((v.i - 1 + n) % n)),
    h(
      'button.txt',
      { title: s.label, onclick: () => toStop(v.i, false, true) },
      h('i.badge.k-' + s.mark + (v.r.seen(s.key) ? '.seen' : ''), null, String(s.no)),
      h('small', null, KIND[s.mark]),
      h('b', null, s.label),
      g && h('small', null, _`第 ${g.at + 1} / ${g.list.length} 段`),
    ),
    iconButton('right', _`下一处  →`, () => toStop((v.i + 1) % n)),
    ...(!open
      ? []
      : rest
        ? [
            h(
              'button.go',
              { title: 'Enter', onclick: forward },
              v.r.seen(s.key)
                ? _`还有 ${rest} 处`
                : more
                  ? _`看过了，下一段`
                  : rest === 1
                    ? _`看过了`
                    : _`看过了，下一处`,
            ),
          ]
        : [
            h(
              'button.go',
              { onclick: toVerdict },
              p.comments.some(c => c.round === p.round) ? _`都看过了，去打回` : _`都看过了，去合入`,
            ),
          ]),
  );
}
export const forward = () =>
  attempt(async () => {
    const v = app.pr,
      i = issueOf(),
      p = prOf(),
      s = v?.stops?.[v.i];
    if (!s || p.status !== 'review') return;
    if (!left().length) return toVerdict();
    if (!v.r.seen(s.key) && nextSegment()) return;
    if (!v.r.seen(s.key)) put(await api.seen({ root: app.root, id: i.id, n: p.n, func: s.key, on: true }));
    if (app.pr !== v) return;
    canvas.redraw();
    if ($('#stage').classList.contains('two')) second.redraw();
    const n = v.stops.length,
      k = v.stops.map((_, j) => (v.i + 1 + j) % n).find(j => !v.r.seen(v.stops[j].key));
    if (k == null) {
      drawDock();
      drawPanel();
    } else toStop(k, !inSide('info') ? false : true);
  });
const toVerdict = () => {
  go({ ...app.where, tab: 'talk' });
  requestAnimationFrame(() => $('.verdict')?.scrollIntoView({ block: 'center' }));
};

// ---------- 对话 ----------
function talkPage(i, p, keep) {
  const typed = $('#say')?.value,
    focus = document.activeElement?.id === 'say',
    list = [],
    open = p.status === 'review',
    d = p.desc || {},
    last = Math.max(...p.events.map((e, k) => (e.kind === 'submit' ? k : -1)));
  p.events.forEach((e, k) => {
    if (e.kind === 'start') list.push(row('git', '', _`${starter(p)} 开始做这个 PR`, when(e.at)));
    if (e.kind === 'submit') {
      if (!list.some(x => x.classList.contains('say')))
        list.push(
          card(
            face(e.by || 'AI'),
            [h('b', null, e.by || 'AI'), _`交上来`, when(e.at)],
            descBody(d, `pr${app.root}${i.id}/${p.n}/`),
          ),
        );
      else {
        const back = p.comments.filter(c => c.round === e.round - 1);
        list.push(row('pr', '', _`${e.by || 'AI'} 改完，又交上来（第 ${e.round} 轮）`, when(e.at)));
        if (back.some(c => c.reply))
          list.push(
            card(
              face(e.by || 'AI'),
              [h('b', null, e.by || 'AI'), _`逐条回了你的意见`],
              back.map(c => note(c, true)),
            ),
          );
      }
      if (k === last && app.pr?.commits?.length)
        list.push(
          h(
            'div.commits',
            null,
            app.pr.commits.map(c =>
              h(
                'button',
                { title: _`在 Git 树里看`, onclick: () => go({ type: 'git', hash: c.hash }) },
                icon('commit'),
                h('span', null, c.title),
                h('code', null, c.short),
              ),
            ),
          ),
        );
    }
    if (e.kind === 'reject') {
      const c = p.comments.filter(c => c.round === e.round);
      list.push(
        row('back2', 'red', _`你打回了，${c.length} 条意见`, when(e.at)),
        card(
          me(),
          [h('b', null, _`你`), _`第 ${e.round} 轮的意见`],
          c.map(c => note({ ...c, reply: '' })),
        ),
      );
    }
    if (e.kind === 'rebase') list.push(row('git', '', _`前面的 PR 变了，程序把这个重新接到了它后面`, when(e.at)));
    if (e.kind === 'conflict') list.push(row('warn', 'red', _`前面的 PR 变了，这个接不上，要 AI 处理`, when(e.at)));
    if (e.kind === 'merge')
      list.push(row('merge', 'purple', _`你把它合入了 `, branch(`vibec/issue-${i.id}`), when(e.at)));
  });
  const now = open ? p.comments.filter(c => c.round === p.round) : [];
  if (now.length)
    list.push(
      card(
        me(),
        [h('b', null, _`你`), _`写好的意见，点“打回”才发给 AI`],
        now.map(c =>
          note(c, false, () =>
            attempt(async () => {
              put(await api.uncomment({ root: app.root, id: i.id, n: p.n, commentId: c.id }));
              draw();
            }),
          ),
        ),
      ),
    );
  const say = h('textarea', {
      id: 'say',
      rows: 3,
      placeholder: _`对整个 PR 说点什么。针对某一步的意见，在“画布改动”里点那一步写。`,
      'aria-label': _`对整个 PR 的意见`,
      value: typed || '',
      onkeydown: e => {
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) send();
      },
    }),
    send = act(async () => {
      if (!say.value.trim()) return say.focus();
      put(
        await api.comment({
          root: app.root,
          id: i.id,
          n: p.n,
          func: '',
          step: '',
          label: _`整个 PR`,
          text: say.value.trim(),
        }),
      );
      say.value = '';
      draw();
    });
  show(
    'page',
    h(
      'div.chat',
      null,
      list,
      p.status !== 'doing' && verdict(i, p),
      open &&
        h(
          'div.say',
          null,
          me(),
          h(
            'section.card.write',
            null,
            say,
            h('div.row', null, h('button', { title: 'Ctrl+Enter', onclick: send }, _`写下意见`)),
          ),
        ),
    ),
  );
  if (focus && keep) $('#say')?.focus();
}
const note = (c, reply, drop) =>
  h(
    'div.note',
    null,
    c.label &&
      (stepName(c.step)
        ? h('button.lbl', { title: _`在画布上看`, onclick: () => jump(c.step) }, icon('canvas'), c.label)
        : h('span.lbl', null, c.label)),
    h('p', null, c.text),
    (reply || c.reply) &&
      h(
        'div.reply',
        null,
        h('b', null, replier(prOf(), c.round)),
        rich(c.reply || _`没有回应这一条`, c.id && `re${app.where.id}/${app.where.n}${c.id}${reply}`),
      ),
    drop && iconButton('close', _`删掉这条`, drop),
  );
export function jump(step) {
  const v = app.pr,
    s = v?.U?.[step];
  if (!s) return;
  const k = v.stops.findIndex(x => x.key === 'step:' + step);
  if (k >= 0) v.i = k;
  if (app.where.tab !== 'canvas') go({ ...app.where, tab: 'canvas' });
  if (k >= 0) toStop(k, inSide('info'));
  else {
    canvas.focus(s.f.id, step);
    picked({ type: 'step', id: step });
  }
}
const descBody = (d, key) => {
  const sec = (t, x) => x && [h('h3', null, t), rich(x, key + t)];
  return h(
    'div.desc',
    null,
    sec(_`改了什么`, d.what),
    sec(_`为什么`, d.why),
    sec(_`原理`, d.how),
    sec(_`会影响哪里`, d.impact),
    sec(_`怎么验证的`, d.verify),
    d.asks?.length > 0 && [
      h('h3', null, _`你要的，做在了哪一步`),
      h(
        'ul.asks',
        null,
        d.asks.map((a, k) =>
          h(
            'li',
            null,
            h('button', { onclick: () => jump(a.step) }, icon('canvas'), h('b', null, a.ask)),
            a.say && rich(a.say, key + 'ask' + k),
          ),
        ),
      ),
    ],
    (d.uat?.length > 0 || d.no_uat) && [h('h3', null, _`合完以后你怎么实测`), uatPlan(d, key + 'uat')],
    d.notes?.length > 0 && [h('h3', null, _`你要知道的`), d.notes.map((n, k) => rich(n, key + 'note' + k))],
  );
};

// 合入框：每一项过没过一眼看清，按钮只有一个是主要的
function verdict(i, p) {
  const v = app.pr,
    line = (tone, text, to, label) =>
      h(
        'li.' + tone,
        null,
        h('i', null, icon({ ok: 'check', wait: 'issue', bad: 'warn' }[tone])),
        h('span', null, text),
        to && h('button', { onclick: to }, label || _`去看`),
      );
  if (p.status === 'merged')
    return h(
      'div.say',
      null,
      h('i.face.purple', null, icon('merge')),
      h(
        'section.card.verdict.purple',
        null,
        h(
          'div.end',
          null,
          h(
            'div',
            null,
            h('b', null, _`合入了`),
            h(
              'p',
              null,
              ready(i)
                ? _`这个需求的 PR 都合入了。接下来自己实际跑一遍，过了再合进 ` + i.target + '。'
                : _`代码在需求分支上，还没进主干。`,
            ),
          ),
          h(
            'button' + (ready(i) ? '.main' : ''),
            { onclick: () => go(nextReview(i.id) || { type: 'issue', id: i.id }) },
            nextReview(i.id)?.id === i.id ? _`看下一个 PR` : ready(i) ? _`去验收` : _`回到需求`,
          ),
        ),
      ),
    );
  if (p.status !== 'review')
    return h(
      'div.say',
      null,
      h('i.face.grey', null, icon('pr')),
      h(
        'section.card.verdict',
        null,
        h(
          'div.end',
          null,
          h(
            'div',
            null,
            h('b', null, STATE[p.status]),
            h(
              'p',
              null,
              p.status === 'conflict'
                ? _`前面的 PR 改过，这个接不上了。把提示词贴给 AI，它会重新接上再交。`
                : _`把修改提示词贴给 AI。它改完会自动出现在这里。`,
            ),
          ),
          handButtons('fix', i.id, p.n, _`复制修改提示词`),
        ),
      ),
    );
  if (!v?.stops)
    return h(
      'div.say',
      null,
      h('i.face.grey', null, icon('pr')),
      h('section.card.verdict', null, h('p.none', null, v?.error || _`正在比对改动…`)),
    );
  const mine = p.comments.filter(c => c.round === p.round).length,
    on = v.stops.filter(s => !['file', 'quiet'].includes(s.mark)),
    quiet = v.stops.filter(s => s.mark === 'quiet'),
    out = v.stops.filter(s => s.kind === 'file'),
    rest = l => l.filter(s => !v.r.seen(s.key)).length,
    before = i.prs.find(q => q.n < p.n && q.status !== 'merged'),
    see = l => () => {
      v.i = Math.max(0, v.stops.indexOf(l.find(s => !v.r.seen(s.key)) || l[0]));
      go({ ...app.where, tab: 'canvas' });
    },
    clean = !rest(v.stops) && !before && !mine;
  return h(
    'div.say',
    null,
    h('i.face' + (clean ? '.green' : '.grey'), null, icon('merge')),
    h(
      'section.card.verdict',
      null,
      h(
        'ul',
        null,
        on.length
          ? line(
              rest(on) ? 'wait' : 'ok',
              rest(on) ? _`画布上改了 ${on.length} 处，还有 ${rest(on)} 处没看` : _`画布上改的 ${on.length} 处都看过了`,
              see(on),
            )
          : line('ok', _`画布上没有变化`),
        quiet.length > 0 &&
          line(rest(quiet) ? 'bad' : 'ok', _`${quiet.length} 个函数代码变了，但图没变，要看代码`, see(quiet)),
        out.length
          ? line(rest(out) ? 'bad' : 'ok', _`画布外改了 ${out.length} 个文件`, see(out))
          : line('ok', _`画布没画到的地方没有改动`),
        before
          ? line('bad', _`先处理 PR ${before.n}，它在这个下面垫着`, () => go({ type: 'pr', id: i.id, n: before.n }))
          : p.n > 1 && line('ok', _`前面的 PR 都合入了`),
        mine > 0 && line('wait', _`你写了 ${mine} 条意见，还没发给 AI`),
      ),
      h(
        'div.end',
        null,
        h('p', null, _`只合进需求分支，不动 ${i.target}`),
        h(
          'button' + (mine ? '.main' : ''),
          {
            disabled: !mine,
            title: mine ? '' : _`先写一条意见，AI 才知道要改什么`,
            onclick: act(async () => {
              put(await api.reject({ root: app.root, id: i.id, n: p.n, head: v.head }));
              await copyPrompt('fix', i.id, p.n);
              toast(_`已打回，修改提示词已复制，贴给你的 AI`);
              draw();
            }),
          },
          mine ? _`打回 ${mine} 条意见` : _`打回`,
        ),
        h(
          'button' + (mine || before || rest(v.stops) ? '' : '.good'),
          {
            disabled: !!before,
            onclick: act(async () => {
              put(await api.merge({ root: app.root, id: i.id, n: p.n, head: v.head }));
              toast(_`PR ${p.n} 已合入需求分支`);
              draw();
            }),
          },
          icon('merge'),
          _`合入`,
        ),
      ),
    ),
  );
}

// ---------- 代码改动 ----------
function codePage(i, p) {
  const v = app.pr,
    open = p.status === 'review',
    box = h('div.filelist', null, v.r.files.length ? null : h('p.none', null, _`没有代码改动`));
  for (const [path, add, cut] of v.r.files) {
    const stop = v.stops.find(s => s.file === path) || { kind: 'file', key: 'file:' + path, file: path },
      seen = isSeen(p, stop),
      body = h('div.fbody', { hidden: seen }),
      here = p.comments.filter(c => c.label === path),
      sig = seen ? 'right' : 'down';
    const fill = async () => {
      if (body.childNodes.length) return;
      body.append(h('p.none', null, '…'));
      const rows = await attempt(() => api.diff({ root: app.root, path, base: v.r.base, head: v.r.head }));
      body.replaceChildren(rows ? diffOf(rows, path) : '', ...here.map(c => note(c)), open ? write() : '');
    };
    const write = () => {
      const t = h('textarea', { rows: 2, placeholder: _`对这个文件的意见` }),
        b = h(
          'button',
          {
            onclick: act(async () => {
              if (!t.value.trim()) return t.focus();
              put(
                await api.comment({
                  root: app.root,
                  id: i.id,
                  n: p.n,
                  func: '',
                  step: '',
                  label: path,
                  text: t.value.trim(),
                }),
              );
              w.before(note({ label: '', text: t.value.trim() }));
              t.value = '';
              drawPanel();
            }),
          },
          _`写下意见`,
        ),
        w = h('div.fsay', null, t, b);
      return w;
    };
    const flip = h(
      'button.fold',
      {
        'aria-expanded': String(!seen),
        onclick: () => {
          body.hidden = !body.hidden;
          flip.setAttribute('aria-expanded', String(!body.hidden));
          flip.replaceChildren(icon(body.hidden ? 'right' : 'down'), h('b', null, path));
          if (!body.hidden) fill();
        },
      },
      icon(sig),
      h('b', null, path),
    );
    const tick2 = h('input', {
      type: 'checkbox',
      checked: seen,
      disabled: !open,
      onchange: act(async () => {
        const on = tick2.checked;
        put(await api.seen({ root: app.root, id: i.id, n: p.n, func: stop.key, on }));
        if (on !== body.hidden) flip.click();
        drawPanel();
      }),
    });
    box.append(
      h(
        'section.fcard',
        { 'data-file': path },
        h(
          'header',
          null,
          flip,
          stop.no && h('span.tag', { title: _`画布上没画到这里，是程序比对源码发现的` }, _`画布外`),
          h('span.pm', null, h('i.add', null, '+' + add), h('i.cut', null, '−' + cut)),
          h('label', null, tick2, _`看过了`),
        ),
        body,
      ),
    );
    if (!seen) fill();
  }
  show('page', box);
}
export const showFileCard = path => {
  if (app.where.tab !== 'code') go({ ...app.where, tab: 'code' });
  $$('.fcard')
    .find(c => c.dataset.file === path)
    ?.scrollIntoView({ block: 'start', behavior: 'smooth' });
};

// ========== 需求 ==========
export function stageIssue(keep) {
  const w = app.where,
    i = issueOf(),
    d = drawn(i),
    tab = w.tab === 'drawn' && d ? 'drawn' : 'talk';
  if (d === undefined) loadDrawn(i).then(x => x && issueOf() === i && draw());
  head(
    i.title,
    `#${i.id}`,
    pill(i.status),
    temp(i),
    h('span', null, _`提于 ${ago(i.created)}，${i.prs.length} 个 PR，做完合进 `),
    branch(i.target),
  );
  tabs([['talk', _`对话`, 'talk'], d && ['drawn', _`我画的图`, 'pen', d.doc && null]], tab, k => go({ ...w, tab: k }));
  if (tab === 'drawn') {
    if (keep && $('#stage').dataset.show === 'canvas') return;
    show('canvas');
    return canvas.show({ graph: d.graph, doc: d.doc, mode: 'ro', layout: layout() });
  }
  const list = [
    {
      at: i.created,
      el: [
        card(
          me(),
          [h('b', null, _`你`), _`提了这个需求`, when(i.created)],
          h(
            'div.desc',
            null,
            h('p', null, i.body || _`（没有写说明）`),
            d && h('button.link', { onclick: () => go({ ...w, tab: 'drawn' }) }, icon('pen'), _`看我当时画的图`),
          ),
        ),
      ],
    },
  ];
  i.prs.forEach(p =>
    list.push({
      at: p.events[0]?.at || p.submitted,
      el: [
        h(
          'div.prcard',
          null,
          h('i.dotic.' + p.status, null, icon(p.status === 'merged' ? 'merge' : 'pr')),
          h(
            'button.card',
            { disabled: p.status === 'doing', onclick: () => go({ type: 'pr', id: i.id, n: p.n }) },
            h(
              'span',
              null,
              h('b', null, p.desc?.title || `PR ${p.n}`),
              h(
                'small',
                null,
                p.status !== 'doing' && [who(writer(p)), '　'],
                [
                  `PR ${p.n}`,
                  p.status !== 'doing' && _`画布 ${p.size.steps} 步`,
                  p.status !== 'doing' && _`代码 +${p.size.add} −${p.size.cut}`,
                  p.round > 1 && _`第 ${p.round} 轮`,
                  p.submitted && ago(p.submitted),
                ]
                  .filter(Boolean)
                  .join('　'),
              ),
            ),
            pill(p.status),
          ),
        ),
      ],
    }),
  );
  if (i.done_at)
    list.push({
      at: i.done_at,
      el: [row('merge', 'purple', _`你把整个需求合进了 `, branch(i.target), when(i.done_at))],
    });
  if (i.status === 'closed')
    list.push({ at: i.closed_at, el: [row('close', '', _`你关掉了这个需求`, when(i.closed_at))] });
  const back = refocus();
  show(
    'page',
    h(
      'div.chat',
      null,
      list.flatMap(x => x.el),
      issueBox(i),
    ),
  );
  back();
}
function issueBox(i) {
  const wrap = (face, tone, ...kids) => h('div.say', null, face, h('section.card.verdict' + tone, null, ...kids)),
    shut = h(
      'button',
      {
        onclick: act(async () => {
          put(await api.close({ root: app.root, id: i.id }));
          draw();
        }),
      },
      _`关掉需求`,
    ),
    wait = nextReview(i.id);
  if (i.status === 'done') return '';
  if (i.status === 'closed')
    return wrap(
      h('i.face.grey', null, icon('issue')),
      '',
      h(
        'div.end',
        null,
        h('p', null, _`分支和代码都还在，随时可以接着做。`),
        h(
          'button',
          {
            onclick: act(async () => {
              put(await api.reopen({ root: app.root, id: i.id }));
              draw();
            }),
          },
          _`重新打开`,
        ),
      ),
    );
  if (ready(i)) return uatCard(i, shut);
  if (wait?.id === i.id)
    return wrap(
      h('i.face.red', null, icon('pr')),
      '',
      h(
        'div.end',
        null,
        h('p', null, _`PR ${wait.n} 等你看`),
        shut,
        h('button.main', { onclick: () => go(wait) }, _`去看`),
      ),
    );
  return wrap(
    h('i.face.grey', null, icon('pr')),
    '',
    h(
      'div.end',
      null,
      h(
        'p',
        null,
        i.prs.length ? _`AI 交上来会自动出现在这里，不用刷新。` : _`交给 AI 之后，它交上来的 PR 会自动出现在这里。`,
      ),
      shut,
      handButtons('issue', i.id, 0),
    ),
  );
}
