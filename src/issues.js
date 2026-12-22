// 需求：左栏的列表和中间的总览。PR 永远挂在自己的需求下面，不单独平铺。
import { _ } from './i18n.js';
import { handButtons } from './plugins/builtin.js';
import { mark, writer } from './agent.js';
import { STATE, app, duty, go, handPrompt, issueOf } from './app.js';
import { block, item } from './nav.js';
import { bar, hello, show } from './stage.js';
import { dutyIcon, prIcon } from './states.js';
import { ago, fold, h, icon, iconButton } from './ui.js';

const ended = i => i.status !== 'open',
  RANK = { me: 0, ai: 1, idle: 2, end: 3 };
const sorted = list => [...list].sort((a, b) => RANK[duty(a).who] - RANK[duty(b).who] || b.id - a.id);
const prName = p => p.desc?.title || `PR ${p.n}`,
  openPR = (i, p) => () => go(p.status === 'doing' ? { type: 'issue', id: i.id } : { type: 'pr', id: i.id, n: p.n });
export const temp = i =>
  i.unnamed && h('small.temp', { title: _`AI 和你对齐之后会给它起名，现在先用你写的第一句话` }, _`待起名`);

// ---------- 左栏 ----------
const flips = new Map(); // 手动展开或收起的。轮到谁一变，就重新按默认来
let past = false;
// 一格一个 PR，颜色是它的状态。总共几个 PR 事先不知道，所以不写百分比
const segs = i => {
  const n = {};
  i.prs.forEach(p => (n[p.status] = (n[p.status] || 0) + 1));
  return h(
    'span.segs',
    {
      title: Object.entries(n)
        .map(([s, k]) => `${STATE[s]} ${k}`)
        .join('，'),
    },
    i.prs.map(p => h('i.' + p.status)),
  );
};
function one(i) {
  const w = app.where,
    d = duty(i),
    here = i === issueOf(),
    key = [app.root, i.id, d.text].join('/'),
    open = flips.get(key) ?? (here || d.who === 'me'),
    many = i.prs.length > 0,
    on = (type, n) => w.type === type && here && w.n === n;
  const wrap =
    many &&
    h(
      'div.wrap' + (open ? '' : '.shut'),
      { inert: !open },
      h(
        'div.chain',
        null,
        i.prs.map(p =>
          item(
            on('pr', p.n),
            { onclick: openPR(i, p), title: prName(p) },
            h('i.node.' + p.status),
            h('span.t', null, prName(p)),
            prIcon(p),
          ),
        ),
      ),
    );
  const flip =
    many &&
    iconButton(
      'right',
      _`展开或收起它的 PR`,
      () => {
        const o = wrap.classList.contains('shut');
        wrap.classList.toggle('shut', !o);
        wrap.inert = !o;
        flip.setAttribute('aria-expanded', String(o));
        flips.set(key, o);
      },
      { 'aria-expanded': String(open) },
    );
  return h(
    'div.issue' + (ended(i) ? '.done' : ''),
    null,
    h(
      'div.ihead',
      null,
      flip || h('span.gap'),
      item(
        on('issue'),
        { onclick: () => go({ type: 'issue', id: i.id }), title: i.title },
        h('span.no', null, '#' + i.id),
        h('span.t' + (i.unnamed ? '.temp' : ''), null, i.title),
        dutyIcon(d),
        many && !ended(i) && segs(i),
      ),
    ),
    wrap,
  );
}
export function issuesList() {
  const live = sorted(app.issues.filter(i => !ended(i))),
    done = app.issues.filter(ended).sort((a, b) => b.id - a.id);
  if (done.includes(issueOf())) past = true;
  const all = app.where.type === 'issues';
  const old = done.length > 0 && h('div.wrap' + (past ? '' : '.shut'), { inert: !past }, h('div', null, done.map(one))),
    more =
      old &&
      h(
        'button.fold',
        {
          'aria-expanded': String(past),
          onclick: () => {
            past = !past;
            old.classList.toggle('shut', !past);
            old.inert = !past;
            more.setAttribute('aria-expanded', String(past));
          },
        },
        icon('right'),
        _`结束的 ${done.length}`,
      );
  const box = block(_`需求`, live.length, live.length ? live.map(one) : h('p', null, _`还没有进行中的需求`), more, old);
  box.classList.add('issues');
  if (app.issues.length)
    box.append(
      h(
        'button.all' + (all ? '.cur' : ''),
        {
          title: _`所有需求的列表、进度和状态`,
          'aria-current': all ? 'page' : null,
          onclick: () => go({ type: 'issues' }),
        },
        _`看全部`,
      ),
    );
  return box;
}

// ---------- 最近发生了什么 ----------
const PR_SAID = {
  start: n => _`AI 开始做${n}`,
  submit: (n, e) => `${e.by || 'AI'} ${e.round > 1 ? _`改完又交来` : _`交来`}${n}`,
  reject: n => _`你打回了${n}`,
  merge: n => _`你合入了${n}`,
  conflict: n => _`${n}接不上前一个，等 AI 处理`,
};
export const beats = i =>
  [
    { at: i.created, kind: 'issue', text: _`你提了这个需求` },
    ...i.prs.flatMap(p =>
      (p.events || [])
        .filter(e => PR_SAID[e.kind] && (e.kind !== 'start' || !p.submitted))
        .map(e => ({
          at: e.at,
          kind: { merge: 'merge', reject: 'back2', conflict: 'warn' }[e.kind] || 'pr',
          text: PR_SAID[e.kind](p.desc?.title ? `「${p.desc.title}」` : ` PR ${p.n} `, e).trim(),
          to: { type: p.status === 'doing' ? 'issue' : 'pr', id: i.id, ...(p.status !== 'doing' && { n: p.n }) },
        })),
    ),
    i.uat?.at > 0 &&
      {
        pass: { at: i.uat.at, kind: 'check', text: _`你验收通过了` },
        fail: { at: i.uat.at, kind: 'warn', text: _`你验收没过` },
        skip: { at: i.uat.at, kind: 'next', text: _`你跳过了验收` },
      }[i.uat.status],
    i.done_at > 0 && { at: i.done_at, kind: 'merge', text: _`你合进了 ${i.target}` },
    i.closed_at > 0 && i.status === 'closed' && { at: i.closed_at, kind: 'close', text: _`你关掉了它` },
  ]
    .filter(Boolean)
    .sort((a, b) => b.at - a.at)
    .map(x => ({ ...x, i, to: x.to || { type: 'issue', id: i.id } }));

// ---------- 总览 ----------
const GROUPS = [
  ['me', _`轮到你`],
  ['ai', _`AI 在忙`],
  ['idle', _`还没开工`],
  ['end', _`结束的`],
];
const NEXT = { review: _`去看`, uat: _`去验收`, retest: _`去重测`, ready: _`去合并` };
function card(i) {
  const d = duty(i),
    last = beats(i)[0],
    act =
      d.who === 'me'
        ? h(
            'button.main',
            { onclick: () => go(d.p ? { type: 'pr', id: i.id, n: d.p.n } : { type: 'issue', id: i.id }) },
            NEXT[d.st],
          )
        : d.who === 'idle'
          ? handButtons('issue', i.id, 0, undefined, false)
          : d.fix
            ? handButtons('uat', i.id, 0, undefined, false)
            : null;
  return h(
    'article.il',
    null,
    h(
      'i.dotic' + (i.status === 'done' ? '.merged' : i.status === 'open' ? '.live' : ''),
      null,
      icon({ done: 'check', closed: 'close' }[i.status] || 'issue'),
    ),
    h(
      'div.ilb',
      null,
      h(
        'div.ilt',
        null,
        h('button', { title: i.title, onclick: () => go({ type: 'issue', id: i.id }) }, i.title),
        h('span', null, '#' + i.id),
        temp(i),
      ),
      h('p', null, `${last.text}，${ago(last.at)}`),
      i.prs.length > 0 &&
        h(
          'div.ilp',
          null,
          i.prs.map(p =>
            h(
              'button',
              { title: `PR ${p.n}：${prName(p)}　${STATE[p.status]}`, onclick: openPR(i, p) },
              h('i.node.' + p.status),
              h('span', null, prName(p)),
              p.status !== 'doing' && h('i.by', { title: writer(p) }, mark(writer(p))),
            ),
          ),
        ),
    ),
    h('div.ila', null, dutyIcon(d), act),
  );
}
export function stageIssues() {
  const n = app.issues.filter(i => !ended(i)).length,
    add = () => h('button.main', { onclick: () => go({ type: 'new' }) }, icon('write'), _`新需求`);
  bar(
    _`全部需求`,
    app.issues.length ? _`${n} 个进行中，${app.issues.length - n} 个结束` : '',
    app.issues.length > 0 && add(),
  );
  if (!app.issues.length) return hello(_`还没有需求`, _`在画布上画出想要的，或者写几句话，交给 AI 去做。`, add());
  show(
    'page',
    h(
      'div.ilist',
      null,
      GROUPS.map(([who, t]) => {
        const l = sorted(app.issues.filter(i => duty(i).who === who));
        return (
          l.length > 0 &&
          h(
            'section',
            null,
            fold(
              'issues:' + who,
              [h('b', null, t), h('span', null, String(l.length))],
              h('div.ils', null, l.map(card)),
            ),
          )
        );
      }),
    ),
  );
}
