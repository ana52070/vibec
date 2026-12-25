// 对话摆在哪：AI 视角的中间（标签页），或者别的视角的右栏。还管提醒和图标上的数字。
import { app, go, goView, issueOf } from '../app.js';
import { api } from '../api.js';
import { _ } from '../i18n.js';
import { combo, hint } from '../keys.js';
import { drawNav, drawSeg, menu } from '../nav.js';
import { drawPanel, openSide } from '../panel.js';
import { addPanel } from '../plugins/registry.js';
import { pref } from '../prefs.js';
import { openSettings } from '../settings.js';
import { show as stage } from '../stage.js';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { $, $$, ago, enter, group, h, hub, icon, iconButton, play, store, toast } from '../ui.js';
import { chatInfo, lobbyInfo } from './info.js';
import { bringIn } from './import.js';
import { draw as drawList } from './list.js';
import { actions, badged, faceOf, lobby, mood, retitle, room, seat } from './room.js';
import {
  agentName,
  asking,
  chatOf,
  chats,
  create,
  forget,
  loadAgents,
  loadChats,
  look,
  onChat,
  open as sessionOf,
  restore,
  send,
  titleOfChat,
  unread,
  working,
} from './store.js';

const inAI = () => app.where.type === 'chat';
let box = null, // 右栏里的位置；没打开时是 null
  aside = null, // 右栏里正显示的：对话或新开页
  mid = null; // 中间正显示的
export const visible = () => !!box?.isConnected && !document.body.classList.contains('closed');
const onScreen = id =>
  document.hasFocus() && ((inAI() && mid?.s?.id === id && !!mid.el.isConnected) || (visible() && aside?.s?.id === id));

// ---------- 打开 ----------
// 右栏里打开；id 为 null 是回到列表
export async function show(id) {
  chats.cur = id;
  store.set('chat:' + app.root, id);
  if (inAI()) goView('canvas'); // AI 视角里中间已经是对话，右栏不再放一份
  openSide('x:chat', true);
  if (box?.isConnected) drawSide();
}
export const center = id => {
  if (id) addTab(id);
  go(id ? { type: 'chat', id } : { type: 'chat' });
};
export const home = () => {
  seat.open(null);
  setTimeout(() => (inAI() ? mid : aside)?.input?.focus(), 60);
};
// 把提示词交给 Agent。同一个需求默认接着原来的对话说
export async function handTo(agent, kind, id, n, fresh) {
  const old = !fresh && id && chats.list.find(c => c.issue === id && c.agent === agent),
    text = await api.prompt({ root: app.root, kind, id, n }),
    more = pref('extra').trim(),
    s = old ? await restore(old) : await create(agent, id || null);
  await show(s.id);
  await send(s, [{ type: 'text', text: more ? _`${text}\n\n我另外的要求：\n${more}` : text }]);
}

// ---------- 中间：标签页 ----------
let tabs = [],
  tabsOf = null;
const saveTabs = () => store.set('talktabs:' + app.root, tabs);
function readTabs() {
  if (tabsOf !== app.root) {
    tabsOf = app.root;
    tabs = store.get('talktabs:' + app.root) || [];
  }
  if (chats.ready) tabs = tabs.filter(chatOf);
}
function addTab(id) {
  readTabs();
  if (tabs.includes(id)) return;
  const k = tabs.indexOf(app.where.id);
  tabs.splice(k < 0 ? tabs.length : k + 1, 0, id);
  saveTabs();
}
export function closeTab(ids = [app.where.id]) {
  readTabs();
  const k = tabs.indexOf(app.where.id),
    gone = ids.includes(app.where.id);
  tabs = tabs.filter(id => !ids.includes(id));
  saveTabs();
  if (gone && inAI()) go({ type: 'chat', id: tabs[k] || tabs[k - 1] || undefined }, { replace: true });
  else drawTabs();
}
export const cycleTab = d => {
  readTabs();
  if (tabs.length) go({ type: 'chat', id: tabs[(tabs.indexOf(app.where.id) + d + tabs.length) % tabs.length] });
};
function drawTabs() {
  if (!inAI()) return;
  readTabs();
  const bar = $('#bar'),
    old = $('.strip.talking', bar),
    was = new Map(old ? $$('.tab', old).map(t => [t.dataset.id, t.getBoundingClientRect().left]) : []),
    at = old?.scrollLeft || 0,
    cur = app.where.id;
  if (old?.querySelector('.retitle')) return;
  const strip = h(
    'div.strip.talking',
    {
      role: 'tablist',
      'aria-label': _`打开的对话`,
      onwheel: e => {
        if (e.deltaY) strip.scrollLeft += e.deltaY;
      },
    },
    tabs
      .map(chatOf)
      .filter(Boolean)
      .map(c => {
        const name = h('span', null, titleOfChat(c)),
          again = () => retitle(c, name, `#bar .tab[data-id="${c.id}"] > span`);
        return h(
          'div.tab' + (c.id === cur ? '.on' : ''),
          {
            'data-id': c.id,
            role: 'tab',
            tabIndex: 0,
            title: `${titleOfChat(c)}\n${agentName(c.agent)} · ${mood(c)[1]}`,
            'aria-selected': String(c.id === cur),
            onpointerdown: e => grab(e, c.id),
            onclick: e => e.detail === 2 && !e.target.closest('.x,input') && again(), // 头一下会重画标签，等不到 dblclick
            onkeydown: e => {
              if (e.key === 'Enter' && e.target === e.currentTarget) center(c.id);
            },
            onauxclick: e => {
              if (e.button === 1) {
                e.preventDefault();
                closeTab([c.id]);
              }
            },
            oncontextmenu: e => {
              e.preventDefault();
              e.stopPropagation();
              const k = tabs.indexOf(c.id);
              menu(e, [
                { icon: 'close', text: _`关闭`, right: combo('close'), run: () => closeTab([c.id]) },
                tabs.length > 1 && { text: _`关闭其他`, run: () => closeTab(tabs.filter(x => x !== c.id)) },
                k < tabs.length - 1 && { text: _`关闭右边的`, run: () => closeTab(tabs.slice(k + 1)) },
                { sep: true },
                ...actions(c, { rename: again, side: () => show(c.id) }),
              ]);
            },
          },
          badged(c),
          name,
          h(
            'button.x',
            {
              title: hint(_`关闭`, 'close'),
              'aria-label': _`关闭 ` + titleOfChat(c),
              onclick: e => {
                e.stopPropagation();
                closeTab([c.id]);
              },
            },
            icon('close'),
          ),
        );
      }),
    h(
      'div.tab.add' + (cur ? '' : '.on'),
      {
        role: 'tab',
        tabIndex: 0,
        title: hint(_`新开一个对话`, 'newChat'),
        'aria-label': _`新开一个对话`,
        'aria-selected': String(!cur),
        onpointerdown: e => e.button || center(null),
        onkeydown: e => {
          if (e.key === 'Enter') center(null);
        },
      },
      icon('plus'),
      !cur && h('span', null, _`新对话`),
    ),
  );
  bar.className = 'strips';
  bar.replaceChildren(strip);
  strip.scrollLeft = at;
  $('.on', strip)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  if (old)
    $$('.tab', strip).forEach(t => {
      const x = was.get(t.dataset.id),
        d = x - t.getBoundingClientRect().left;
      if (x == null) enter(t, 0, 6);
      else if (Math.abs(d) > 1) play(t, { transform: `translateX(${d}px)` }, { transform: 'none' });
    });
}
// 按下就切过去；拖动时和旁边的换位置
function grab(e, id) {
  if (e.button || e.target.closest('.x,input')) return;
  const from = e.clientX;
  let on = false;
  if (id !== app.where.id) center(id);
  const move = m => {
      if (!on && Math.abs(m.clientX - from) < 6) return;
      on = true;
      const list = $$('#bar .tab[data-id]'),
        k = tabs.indexOf(id),
        // 用排版位置算，不受换位动画影响
        x0 = (list[0]?.offsetParent?.getBoundingClientRect().left || 0) - (list[0]?.parentElement.scrollLeft || 0),
        to = list.findIndex((t, i) => {
          const mid = x0 + t.offsetLeft + t.offsetWidth / 2;
          return i < k ? m.clientX < mid : i > k && m.clientX > mid;
        });
      if (to >= 0 && k >= 0) {
        tabs.splice(to, 0, tabs.splice(k, 1)[0]);
        saveTabs();
        drawTabs();
      }
      $(`#bar .tab[data-id="${CSS.escape(id)}"]`)?.classList.add('held');
    },
    end = () => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', end);
      removeEventListener('pointercancel', end);
      $$('.tab.held').forEach(t => t.classList.remove('held'));
    };
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
}
export function stageChat() {
  const id = app.where.id,
    c = id && chatOf(id);
  if (id && !c && chats.ready) {
    // 已经删了：换到旁边那个标签
    const k = tabsOf === app.root ? tabs.indexOf(id) : -1;
    readTabs();
    return go({ type: 'chat', id: tabs[k] || tabs[k - 1] || undefined }, { replace: true });
  }
  if (c) addTab(id);
  drawTabs();
  if (id && !c) {
    mid = null;
    return stage('page', h('div.croom.mid', null, h('div.cload', null, h('i.spin'), _`正在读记录…`)));
  }
  if (c) {
    const s = sessionOf(c);
    if (mid?.s !== s || !mid.el.isConnected || !$('#page').contains(mid.el)) {
      mid = room(s, { center: true });
      stage('page', mid.el);
      mid.placed();
    } else mid.sync();
    load(s, c);
    look(c);
  } else if (!mid?.s?.fresh || !$('#page').contains(mid.el) || mid.ready !== chats.agents) {
    mid = lobby({ center: true });
    mid.ready = chats.agents;
    stage('page', mid.el);
    mid.placed();
    mid.input?.focus();
  }
}
const load = (s, c) => {
  if (!s.loaded)
    restore(c).then(
      () => [mid, aside].forEach(x => x?.s === s && x.sync()),
      e => toast(e.message, { bad: true }),
    );
};
// AI 视角右栏的“概览”
export const sideOfChat = () => {
  const c = app.where.id && chatOf(app.where.id);
  return c ? chatInfo(c) : lobbyInfo();
};

// ---------- 右栏 ----------
const row = c =>
  h(
    'button.crowline',
    { onclick: () => show(c.id), title: titleOfChat(c) },
    badged(c),
    h(
      'span',
      null,
      h('b', null, titleOfChat(c)),
      h('small', null, c.issue ? _`需求 #${c.issue} · ` : '', agentName(c.agent), ' · ', ago(c.updated)),
    ),
  );
const toCenter = id => iconButton('wide', _`放到中间，用 AI 视角看`, () => center(id));
function drawSide(keep) {
  if (!box) return;
  const c = chats.cur && chatOf(chats.cur);
  if (c) {
    const s = sessionOf(c);
    if (aside?.s === s && box.contains(aside.el)) {
      aside.head();
      return aside.sync();
    }
    return drawRoom(s);
  }
  const w = app.where,
    here = ['issue', 'pr'].includes(w.type) ? issueOf() : null,
    mine = here ? chats.list.filter(c => c.issue === here.id) : [],
    rest = chats.list.filter(c => !mine.includes(c));
  const below =
    chats.list.length > 0 &&
    h(
      'div.chome',
      null,
      mine.length > 0 && group('issue', _`这个需求的对话`, String(mine.length), mine.map(row)),
      rest.length > 0 &&
        group('clock', here ? _`其他对话` : _`最近的对话`, String(rest.length), rest.slice(0, 30).map(row)),
      rest.length > 30 && h('button.more', { onclick: () => center(null) }, _`看全部`),
    );
  const back = !!aside?.s?.id && box.contains(aside.el), // 从对话退回列表
    typing = keep && aside?.input && box.contains(document.activeElement);
  aside = lobby({ issue: here, below });
  box.replaceChildren(
    h(
      'header',
      null,
      h(
        'div',
        null,
        h('h2', null, _`和 AI 对话`),
        h('span.path', null, here ? _`需求 #${here.id}：${here.title}` : app.project.name),
      ),
      h(
        'div.tools',
        null,
        iconButton('bring', _`拿进以前的会话`, () => bringIn()),
        iconButton('gear', _`管理 Agent`, () => openSettings('agents')),
        toCenter(null),
      ),
    ),
    aside.el,
  );
  aside.placed();
  if (back) enter(aside.el, -12, 0, 200);
  if (typing) aside.input?.focus();
}
function drawRoom(s) {
  const c = s.chat,
    title = h('h2'),
    sub = h('span.path'),
    face = h('span.chead'),
    again = () => retitle(c, title),
    more = iconButton('down', _`更多`, () => menu(more, actions(c, { rename: again, open: () => center(c.id) })));
  const r = room(s, { center: false });
  aside = Object.assign(r, {
    head() {
      title.textContent = title.title = titleOfChat(c);
      sub.textContent = [c.issue && _`需求 #${c.issue}`, agentName(c.agent), c.model].filter(Boolean).join(' · ');
      face.replaceChildren(faceOf(c.agent));
    },
  });
  box.replaceChildren(
    h(
      'header',
      null,
      iconButton('back', _`所有对话`, () => show(null)),
      face,
      h('div.ctitle', { ondblclick: again }, title, sub),
      h(
        'div.tools',
        null,
        iconButton('plus', _`新开一个对话`, () => show(null)),
        more,
        toCenter(c.id),
      ),
    ),
    r.el,
  );
  r.head();
  r.placed();
  enter(r.el, 12, 0, 200);
  load(s, c);
  look(c);
}

// ---------- 有变化就重画该画的 ----------
let raf = 0;
const lists = () =>
  (raf ||= requestAnimationFrame(() => {
    raf = 0;
    if (inAI()) {
      drawTabs();
      drawList();
      drawPanel(true);
    }
  }));
function redraw(all) {
  if (!app.project) return;
  const gone = x => !x?.s?.id || !chatOf(x.s.id); // 新开页，或者对话刚被删掉
  if (inAI() && (all || gone(mid))) stageChat();
  if (box?.isConnected && gone(aside)) drawSide(true);
  lists();
}

// ---------- 面板外面也要知道的事 ----------
let marked = '';
const badge = () => {
  const now = [asking().length, working().length, news().length].join('/');
  if (now !== marked) {
    marked = now;
    hub.rail?.();
    drawSeg();
  }
};
const news = () => chats.list.filter(unread);
export const railMark = () => (asking().length ? { n: asking().length, hot: true } : { n: working().length });
// AI 视角按钮上的小点：红的是等你回答，蓝的是有新回答
export const aiMark = () =>
  asking().length
    ? ['ask', _`${asking().length} 个对话在等你回答`]
    : working().length
      ? ['busy', _`${working().length} 个对话正在做`]
      : news().length
        ? ['new', _`${news().length} 个对话有新回答`]
        : null;
const nudge = () => {
  if (pref('flash') && !document.hasFocus())
    getCurrentWindow()
      .requestUserAttention(2)
      .catch(() => {});
};
const heard = (s, what) => {
  if (what === 'trust') return [mid, aside].forEach(x => x?.input?.sync());
  if (what === 'agents') hub.redraw?.(); // “交给 AI”按钮跟着变
  if (what === 'agents' || what === 'list') {
    badge();
    return redraw(what === 'list' && inAI() && !mid?.s);
  }
  badge();
  if (what?.error) return toast(what.error.message, { bad: true });
  for (const x of [mid, aside]) if (x?.s === s && x.el.isConnected) x.sync();
  if (['state', 'turn', 'ask', 'answered', 'meta', 'loaded', 'user'].includes(what)) {
    lists();
    if (box?.isConnected && !aside?.s?.id) drawSide(true);
    else aside?.head?.();
  }
  if (!s || s.root !== app.root || s.fresh) return;
  const here = onScreen(s.id),
    act = { action: { label: _`去看`, run: () => seat.open(s.id) } };
  if (here && what === 'meta') look(s.chat);
  if (what === 'ask') {
    nudge();
    if (!here) toast(_`${agentName(s.chat.agent)} 在等你回答：${titleOfChat(s.chat)}`, act);
  }
  if (what === 'turn' && s.state === 'ready' && !s.queue.length) {
    nudge();
    if (!here && s.turns.at(-1)?.stop !== 'cancelled')
      toast(_`${agentName(s.chat.agent)} 做完了：${titleOfChat(s.chat)}`, act);
  }
};

// 由 main.js 在所有模块都就绪之后调用
export function startChat() {
  Object.assign(seat, {
    open: id => (inAI() ? center(id) : show(id)), // 在哪个视角就开在哪
    side: show,
    center,
    redraw: () => redraw(true),
    jump: (id, k) => {
      const now = inAI() && mid?.s?.id === id ? mid : aside?.s?.id === id ? aside : null;
      requestAnimationFrame(() => now?.jump?.(k));
    },
  });
  // 从中间的对话里点文件出去：对话挪到右栏接着聊
  hub.beside = () => {
    if (!inAI() || !app.where.id) return;
    chats.cur = app.where.id;
    store.set('chat:' + app.root, chats.cur);
    setTimeout(() => openSide('x:chat', true));
  };
  onChat(heard);
  addEventListener('focus', () => {
    for (const x of [inAI() && mid, visible() && aside]) if (x?.s?.id) look(x.s.chat);
  });
  addPanel({
    id: 'chat',
    where: 'side',
    first: true,
    title: _`和 AI 对话`,
    icon: 'chat',
    mark: railMark,
    mount: el => {
      box = el;
      el.classList.add('aichat');
      aside = null;
      if (app.project) drawSide();
      return () => (box = aside = null);
    },
  });
}
export async function projectChanged() {
  forget();
  aside = mid = null;
  chats.cur = store.get('chat:' + app.root);
  if (!app.root) return;
  if (!chats.agents) loadAgents().catch(() => {});
  try {
    await loadChats();
  } catch (e) {
    chats.ready = true; // 读不到列表不挡别的事
  }
  if (box?.isConnected) drawSide();
  if (inAI()) {
    stageChat();
    drawNav();
  }
}
export const whereChanged = () => box?.isConnected && !aside?.s?.id && drawSide(true);
