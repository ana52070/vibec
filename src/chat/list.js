// AI 视角的左栏：这个项目里的所有对话。找、分组、排序、右键管理都在这里。
import { app, go, issueOf } from '../app.js';
import { _ } from '../i18n.js';
import { block, menu } from '../nav.js';
import { attempt } from '../app.js';
import { enter, glide, h, icon, iconButton, leave, store } from '../ui.js';
import { bringIn } from './import.js';
import { actions, badged, mood, retitle, seat, statusOf, STATUS } from './room.js';
import { agentName, busy, chatOf, chats, mark, restore, searchChats, session, titleOfChat } from './store.js';
import { lasts, tokens } from './steps.js';
import { clock } from './view.js';

// 看法：{by: time|issue|agent, sort: updated|created, ended: 显示已结束的}
const how = () => ({ by: 'time', sort: 'updated', ended: true, ...store.get('talks') });
const setHow = x => {
  store.set('talks', { ...how(), ...x });
  draw();
};
const over = c => ['done', 'cancelled'].includes(statusOf(c));

// 列表里地方小，时间写短的
const brief = ms => {
  const m = Math.max(0, Math.round((Date.now() - ms) / 60000)),
    d = Math.round(m / 1440);
  if (m < 1) return _`刚刚`;
  if (m < 60) return _`${m} 分`;
  if (m < 1440) return _`${Math.round(m / 60)} 小时`;
  return d < 30 ? _`${d} 天` : clock(ms).split(' ')[0];
};
function when(ms) {
  const day = 864e5,
    zero = new Date().setHours(0, 0, 0, 0);
  return ms >= zero
    ? _`今天`
    : ms >= zero - day
      ? _`昨天`
      : ms >= zero - 7 * day
        ? _`前 7 天`
        : ms >= zero - 30 * day
          ? _`前 30 天`
          : _`更早`;
}
// 置顶的和正在忙的永远在最上面，其余按看法分组
function groups(list) {
  const v = how(),
    out = new Map(),
    put = (k, c) => (out.has(k) ? out.get(k).push(c) : out.set(k, [c]));
  const seen = list.filter(c => v.ended || !over(c) || c.pinned).sort((a, b) => b[v.sort] - a[v.sort]);
  for (const c of seen) if (c.pinned) put(_`置顶的`, c);
  for (const c of seen) if (!c.pinned && (busy(session(c.id)) || session(c.id)?.asks.length)) put(_`正在做`, c);
  for (const c of seen) {
    if (c.pinned || busy(session(c.id)) || session(c.id)?.asks.length) continue;
    const i = v.by === 'issue' && c.issue && issueOf({ id: c.issue });
    put(
      v.by === 'time'
        ? when(c[v.sort])
        : v.by === 'agent'
          ? agentName(c.agent)
          : i
            ? `#${i.id} ${i.title}`
            : _`没有需求`,
      c,
    );
  }
  return out;
}

// ---------- 一行 ----------
const quick = (ic, title, run) =>
  h(
    'i.tgo',
    {
      title,
      role: 'button',
      onclick: e => {
        e.stopPropagation();
        run();
      },
    },
    icon(ic),
  );
function row(c, hit) {
  const cur = app.where.type === 'chat' && app.where.id === c.id,
    name = h('span.t', null, titleOfChat(c)),
    st = statusOf(c),
    [m, tip] = mood(c);
  const again = () => retitle(c, name, `.convo[data-id="${c.id}"] .t`);
  return h(
    'div.convo' + (cur ? '.cur' : '') + (over(c) ? '.over' : '') + (m === 'new' ? '.new' : ''),
    {
      'data-id': c.id,
      role: 'button',
      tabIndex: 0,
      'aria-current': cur ? 'page' : null,
      'aria-label': `${titleOfChat(c)}，${tip}`,
      onclick: () => seat.center(c.id),
      onkeydown: e => {
        if (e.target !== e.currentTarget) return;
        if (e.key === 'Enter') seat.center(c.id);
        if (e.key === 'F2') again();
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          const all = [...root.querySelectorAll('.convo')].filter(x => x.offsetParent);
          all[all.indexOf(e.currentTarget) + (e.key === 'ArrowDown' ? 1 : -1)]?.focus();
        }
      },
      oncontextmenu: e => {
        e.preventDefault();
        hideCard();
        menu(e, actions(c, { rename: again, open: () => seat.center(c.id), side: () => seat.side(c.id) }));
      },
      onpointerenter: e => showCard(e.currentTarget, c),
      onpointerleave: hideCard,
      onpointerdown: () => {
        hideCard();
        hush = c.id;
      },
    },
    badged(c),
    h('div', null, name, hit && h('small.hit', null, hit)),
    h('small.ago', null, brief(c[how().sort])),
    h(
      'span.quick',
      null,
      quick('pin', c.pinned ? _`取消置顶` : _`置顶`, () => attempt(() => mark(c.id, { pinned: !c.pinned }))),
      over(c)
        ? quick('retry', _`重新打开`, () => attempt(() => mark(c.id, { status: 'review' })))
        : quick('check', _`标为已完成`, () => attempt(() => mark(c.id, { status: 'done' }))),
    ),
  );
}

// ---------- 停一会儿出详情 ----------
let card = null,
  soon = 0,
  hush = ''; // 刚点过的这一行先别弹，等鼠标去过别处再说
function hideCard() {
  clearTimeout(soon);
  if (card) leave(card);
  card = null;
}
function showCard(el, c) {
  hideCard();
  if (hush === c.id) return;
  hush = '';
  soon = setTimeout(() => {
    if (!el.isConnected || document.querySelector('#menu,dialog[open],.retitle')) return;
    const k = c.tokens?.total,
      facts = [
        ['Agent', agentName(c.agent)],
        c.model && [_`模型`, c.model],
        [_`状态`, mood(c)[1]],
        c.issue && [_`需求`, '#' + c.issue],
        c.branch && [_`所在分支`, c.branch],
        [_`说过`, _`${c.turns} 轮`],
        c.spent > 0 && [_`用时`, lasts(c.spent)],
        k > 0 && [_`用量`, tokens(k) + ' tokens'],
        [_`开始`, clock(c.created)],
        [_`最近更新`, clock(c.updated)],
      ].filter(Boolean);
    card = h(
      'div.tcard',
      null,
      h('b', null, titleOfChat(c)),
      h(
        'dl',
        null,
        facts.map(([a, b]) => [h('dt', null, a), h('dd', null, b)]),
      ),
    );
    card.of = c.id;
    document.body.append(card);
    const r = el.getBoundingClientRect();
    card.style.left = r.right + 10 + 'px';
    card.style.top = Math.min(r.top - 4, innerHeight - card.offsetHeight - 12) + 'px';
    enter(card, -6, 0, 160);
  }, 550);
}

// ---------- 整栏 ----------
let root = null,
  body = null,
  input = null,
  deep = { q: '', got: [] }, // 在聊天内容里搜到的
  asked = 0;
function look() {
  hideCard();
  const q = input.value.trim();
  clearTimeout(asked);
  if (q.length < 2) deep = { q: '', got: [] };
  else
    asked = setTimeout(async () => {
      const got = await searchChats(q).catch(() => []);
      if (input.value.trim() !== q) return;
      deep = { q, got };
      draw();
    }, 220);
  draw();
}
const lit = (text, q) => {
  const k = text.toLowerCase().indexOf(q.toLowerCase());
  return k < 0 ? text : [text.slice(0, k), h('mark', null, text.slice(k, k + q.length)), text.slice(k + q.length)];
};
const viewMenu = e => {
  const v = how();
  menu(e.currentTarget, [
    { head: _`怎么分组` },
    { icon: 'clock', text: _`按时间`, on: v.by === 'time', run: () => setHow({ by: 'time' }) },
    { icon: 'issue', text: _`按需求`, on: v.by === 'issue', run: () => setHow({ by: 'issue' }) },
    { icon: 'robot', text: _`按 Agent`, on: v.by === 'agent', run: () => setHow({ by: 'agent' }) },
    { head: _`排在前面的` },
    { text: _`最近聊过的`, on: v.sort === 'updated', run: () => setHow({ sort: 'updated' }) },
    { text: _`最近新开的`, on: v.sort === 'created', run: () => setHow({ sort: 'created' }) },
    { sep: true },
    {
      icon: v.ended ? 'check' : 'ring',
      text: _`显示已完成和不做了的`,
      on: v.ended,
      run: () => setHow({ ended: !v.ended }),
    },
    { icon: 'bring', text: _`拿进以前的会话…`, run: () => bringIn() },
  ]);
};
export function talks() {
  if (!root) {
    input = h('input', {
      type: 'text',
      placeholder: _`找对话`,
      'aria-label': _`找对话，名字和内容都找`,
      spellcheck: false,
      oninput: look,
      onkeydown: e => {
        if (e.key === 'Escape' && input.value) {
          e.stopPropagation();
          input.value = '';
          look();
        }
        if (e.key === 'ArrowDown') {
          e.preventDefault();
          root.querySelector('.convo')?.focus();
        }
      },
    });
    body = h('div');
    root = h(
      'div.talks',
      { onscroll: hideCard, onpointerleave: () => (hush = '') },
      h('header', null, h('label', null, icon('search'), input), iconButton('filter', _`分组和排序`, viewMenu)),
      body,
    );
  }
  draw();
  return root;
}
const FEW = 40;
const more = new Map(); // 哪一组点过“再看”
export function draw() {
  if (!root || document.querySelector('.talks .retitle')) return; // 正在改名，别冲掉
  const q = input.value.trim(),
    low = q.toLowerCase();
  let kids;
  if (q) {
    const names = chats.list.filter(c => titleOfChat(c).toLowerCase().includes(low)),
      inside = deep.q === q ? deep.got.filter(x => chatOf(x.id)) : [];
    kids = [
      names.length > 0 &&
        block(
          _`名字里有`,
          names.length,
          names.slice(0, FEW).map(c => row(c)),
        ),
      inside.length > 0 &&
        block(
          _`内容里有`,
          inside.length,
          inside.map(x => {
            const r = row(chatOf(x.id), lit(x.hits[0].text, q));
            r.onclick = async () => {
              seat.center(x.id);
              await restore(chatOf(x.id));
              seat.jump(x.id, x.hits[0].turn);
            };
            return r;
          }),
        ),
    ].filter(Boolean);
    if (!kids.length) kids = [h('p.tnone', null, deep.q === q || q.length < 2 ? _`没有找到。` : _`正在找…`)];
  } else {
    kids = [...groups(chats.list)].map(([name, list]) => {
      const n = more.get(name) || FEW;
      return block(
        name,
        list.length,
        list.slice(0, n).map(c => row(c)),
        list.length > n &&
          h(
            'button.item.tmore',
            {
              onclick: () => {
                more.set(name, n + FEW);
                draw();
              },
            },
            _`再看 ${Math.min(FEW, list.length - n)} 个`,
          ),
      );
    });
    if (!kids.length)
      kids = [
        h(
          'p.tnone',
          null,
          !chats.ready
            ? _`正在读…`
            : chats.list.length
              ? _`都完成了。要看它们，在右上角的筛选里打开。`
              : _`这个项目里还没有对话。`,
        ),
      ];
  }
  if (card && !root.contains(document.querySelector(`.convo[data-id="${CSS.escape(card.of)}"]:hover`))) hideCard();
  const at = document.activeElement?.closest?.('.convo')?.dataset.id;
  glide(body, '.convo', 'id', () => body.replaceChildren(...kids));
  if (at) body.querySelector(`.convo[data-id="${CSS.escape(at)}"]`)?.focus({ preventScroll: true });
}
export const statusName = c => STATUS[statusOf(c)][1];
export const newTalk = () => go({ type: 'chat' });
