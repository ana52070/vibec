// 右侧的“对话”：没选对话时是列表和新建，选了就是对话本身。可以铺满中间。
import { mark } from '../agent.js';
import { api } from '../api.js';
import { app, attempt, go, issueOf } from '../app.js';
import { _ } from '../i18n.js';
import { menu } from '../nav.js';
import { openSide } from '../panel.js';
import { newTerminal } from '../plugins/builtin.js';
import { addPanel } from '../plugins/registry.js';
import { pref } from '../prefs.js';
import { openSettings } from '../settings.js';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ago, ask, group, h, hub, icon, iconButton, reshape, store, toast } from '../ui.js';
import { installRow } from './agents.js';
import { composer } from './composer.js';
import {
  agentName,
  agentOf,
  asking,
  busy,
  chats,
  create,
  drop,
  forget,
  loadAgents,
  loadChats,
  onChat,
  open as sessionOf,
  rename,
  restore,
  send,
  session,
  shut,
  titleOfChat,
  start,
  usable,
  working,
} from './store.js';
import { transcript } from './view.js';
import { loginWords } from './words.js';

let box = null, // 面板的位置；没打开时是 null
  shown = null; // 正显示着的对话：{s, sync, ...}
export const visible = () => !!box?.isConnected && !document.body.classList.contains('closed');
const full = on => {
  if (document.body.classList.contains('chatfull') === on) return;
  reshape(() => document.body.classList.toggle('chatfull', on));
  store.set('chatfull', on);
};
export const leaveFull = () => full(false);

// ---------- 打开、新建、交活 ----------
export async function show(id) {
  chats.cur = id;
  store.set('chat:' + app.root, id);
  if (box?.isConnected) draw();
  openSide('x:chat', true);
}
export const home = () => show(null);
export async function newChat(agent, issue = null) {
  const s = await attempt(() => create(agent, issue));
  if (!s) return;
  await show(s.id);
  start(s).catch(e => toast(e.message, { bad: true })); // 先启动，好让模型和模式能选
  shown?.input?.focus();
  return s;
}
// 把提示词交给 Agent。同一个需求默认接着原来的对话说
export async function handTo(agent, kind, id, n, fresh) {
  const old = !fresh && id && chats.list.find(c => c.issue === id && c.agent === agent),
    text = await api.prompt({ root: app.root, kind, id, n }),
    more = pref('extra').trim(),
    s = old ? await restore(old) : await create(agent, id || null);
  await show(s.id);
  await send(s, [{ type: 'text', text: more ? _`${text}\n\n我另外的要求：\n${more}` : text }]);
}

// ---------- 画 ----------
export const agentFace = a => {
  const m = mark(a.name);
  return h(
    'i.cface',
    null,
    m.tagName === 'IMG' || !a.icon
      ? m
      : h('img', { src: 'data:image/svg+xml,' + encodeURIComponent(a.icon), alt: '', draggable: false }),
  );
};
const faceOf = id => agentFace(agentOf(id) || { name: id });
const dot = c => {
  const s = session(c.id);
  return s?.asks.length
    ? h('i.cdot.ask', { title: _`在等你回答` })
    : busy(s)
      ? h('i.spin', { title: _`正在做` })
      : null;
};
const row = c =>
  h(
    'button.crowline',
    { onclick: () => show(c.id), title: titleOfChat(c) },
    faceOf(c.agent),
    h(
      'span',
      null,
      h('b', null, titleOfChat(c)),
      h('small', null, c.issue ? _`需求 #${c.issue} · ` : '', agentName(c.agent), ' · ', ago(c.updated)),
    ),
    dot(c),
  );

function drawHome() {
  const ready = usable(),
    w = app.where,
    here = ['issue', 'pr'].includes(w.type) && issueOf(),
    mine = here ? chats.list.filter(c => c.issue === here.id) : [],
    rest = chats.list.filter(c => !mine.includes(c));
  shown = null;
  const tell = !ready.length && [
    h(
      'div.big',
      null,
      h('i', null, icon('chat')),
      h('div', null, h('h2', null, _`直接在这里和 AI 对话`), h('p', null, _`不用再切到别的窗口`)),
    ),
    h('p.chelp', null, _`先装一个 Agent。用的是你自己的账号，登录由它自己完成，Vibec 不碰密钥。`),
    chats.agents
      ? h(
          'div.alist',
          null,
          first().map(a => installRow(a, () => draw())),
        )
      : h('p.dim', null, _`正在看电脑上有哪些 Agent…`),
    h('button', { onclick: () => openSettings('agents') }, _`看全部 Agent`),
  ];
  box.replaceChildren(
    ...(ready.length
      ? [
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
              iconButton('gear', _`管理 Agent`, () => openSettings('agents')),
              wide(),
            ),
          ),
        ]
      : []),
    h(
      'div.body.chome',
      null,
      tell ||
        h(
          'div.cnew',
          null,
          h('p', null, here ? _`为这个需求新开一个对话` : _`新开一个对话`),
          h(
            'div',
            null,
            ready.map(a =>
              h('button', { onclick: () => newChat(a.id, here?.id ?? null) }, agentFace(a), h('span', null, a.name)),
            ),
          ),
        ),
      mine.length > 0 && group('issue', _`这个需求的对话`, String(mine.length), mine.map(row)),
      rest.length > 0 &&
        group('clock', here ? _`其他对话` : _`最近的对话`, String(rest.length), rest.slice(0, 60).map(row)),
    ),
  );
}
// 没装任何 Agent 时，先推荐这几个
const first = () =>
  ['claude-acp', 'antigravity-acp', 'codex-acp', 'deepseek-acp', 'gemini', 'kimi-code', 'minimax-code']
    .map(agentOf)
    .filter(Boolean);
const wide = () => iconButton('wide', _`铺满中间 / 缩回去`, () => full(!document.body.classList.contains('chatfull')));

function drawChat(s) {
  const c = s.chat,
    view = transcript(s),
    input = composer(s, () => (stick = true)),
    title = h('h2'),
    sub = h('span.path'),
    stop = h('div.cstop'),
    down = h(
      'button.cdown',
      { hidden: true, title: _`到最下面`, 'aria-label': _`到最下面`, onclick: () => bottom(true) },
      icon('down'),
    ),
    list = h('div.clist', { tabIndex: -1 }, view.el, view.wait, stop),
    more = iconButton('down', _`更多`, () =>
      menu(more, [
        { icon: 'plus', text: _`新开一个对话`, run: home },
        c.issue &&
          issueOf({ id: c.issue }) && {
            icon: 'issue',
            text: _`看需求 #${c.issue}`,
            run: () => go({ type: 'issue', id: c.issue }),
          },
        { icon: 'pen', text: _`改名字`, run: retitle },
        s.state !== 'idle' &&
          s.state !== 'closed' && {
            icon: 'close',
            text: _`结束它的进程`,
            sub: _`记录留着，下次接着说会重新启动`,
            run: () => attempt(() => shut(s)),
          },
        { sep: true },
        {
          icon: 'trash',
          text: _`删除对话`,
          bad: true,
          run: async () => {
            if (await ask(_`删除这个对话？`, _`记录会进回收站。它改过的代码和交过的 PR 不受影响。`, _`删除`))
              attempt(async () => {
                await drop(c);
                home();
              });
          },
        },
      ]),
    );
  let stick = true,
    raf = 0;
  const bottom = smooth => {
    stick = true;
    list.scrollTo({ top: list.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
  };
  list.onscroll = () => {
    const gap = list.scrollHeight - list.scrollTop - list.clientHeight;
    stick = gap < 60;
    down.hidden = gap < 240;
  };
  // 往上翻时立刻放手，不和它抢滚动条
  list.onwheel = e => {
    if (e.deltaY < 0) stick = false;
  };
  function retitle() {
    const i = h('input', {
      type: 'text',
      value: titleOfChat(c),
      maxLength: 80,
      'aria-label': _`名字`,
      onblur: () => i.replaceWith(title),
      onkeydown: e => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          i.blur();
        }
        if (e.key === 'Enter' && !e.isComposing) {
          const v = i.value.trim();
          i.blur();
          if (v && v !== titleOfChat(c)) attempt(() => rename(s, v));
        }
      },
    });
    title.replaceWith(i);
    i.select();
    i.focus();
  }
  const paint = () => {
    raf = 0;
    if (!list.isConnected) return;
    title.textContent = title.title = titleOfChat(c);
    sub.textContent = [c.issue && _`需求 #${c.issue}`, agentName(c.agent)].filter(Boolean).join(' · ');
    view.sync();
    input.sync();
    const w = s.why;
    stop.hidden = !w;
    if (w && stop.of !== w) {
      stop.of = w;
      stop.replaceChildren(...trouble(s, w));
    }
    if (!s.turns.length && !busy(s) && !w) {
      if (!list.querySelector('.cempty')) list.prepend(hello(s, input));
    } else list.querySelector('.cempty')?.remove();
    if (stick) bottom();
  };
  shown = { s, input, sync: () => (raf ||= requestAnimationFrame(paint)) };
  view.face(faceOf(c.agent));
  box.replaceChildren(
    h(
      'header',
      null,
      iconButton('back', _`所有对话`, home),
      faceOf(c.agent),
      h('div.ctitle', { ondblclick: retitle }, title, sub),
      h('div.tools', null, iconButton('plus', _`新开一个对话`, home), more, wide()),
    ),
    h('div.cwrap', null, list, down),
    input.el,
  );
  input.ready();
  new ResizeObserver(() => stick && bottom()).observe(view.el);
  paint();
}
function hello(s, input) {
  const i = s.chat.issue && issueOf({ id: s.chat.issue }),
    says = i
      ? [_`这个需求现在做到哪了？`, _`先别动手，说说你打算怎么拆成几个小 PR`]
      : [_`带我看懂这个项目的主线`, _`最近几次提交改了什么？`, _`画布上哪些步骤最容易出问题？`];
  return h(
    'div.cempty',
    null,
    faceOf(s.chat.agent),
    h('h2', null, _`${agentName(s.chat.agent)} 在听`),
    h(
      'p',
      null,
      i ? _`它在这个项目里干活，知道这是需求 #${i.id}。` : _`它能读这个项目的代码。要改代码，最好先提需求。`,
    ),
    says.map(t => h('button', { onclick: () => input.fill(t) }, t)),
  );
}
// 起不来、断了、要登录
function trouble(s, w) {
  const again = () =>
      attempt(async () => {
        s.why = null;
        shown?.sync();
        await start(s);
      }),
    login = m =>
      attempt(async () => {
        const t = await api.chat_login({ id: s.id, method: m.id });
        if (t) {
          await newTerminal({
            program: t.program,
            args: t.args,
            env: t.env,
            title: _`登录 ${agentName(s.chat.agent)}`,
          });
          toast(_`在下面的终端里登录，完成后回来点“重新连接”`);
        } else await again();
      });
  return w.auth
    ? [
        h('h3', null, icon('shield'), _`先登录 ${agentName(s.chat.agent)}`),
        h('p', null, _`登录由它自己完成，Vibec 看不到你的密码和密钥。`),
        w.text && w.text !== s.turns.at(-1)?.error?.text && h('p.raw', null, w.text),
        h(
          'div.askrow',
          null,
          (w.methods || [])
            .map(m => loginWords(s.chat.agent, m))
            .map((m, k) =>
              h('button' + (k ? '' : '.main'), { title: m.description || '', onclick: () => login(m) }, m.name),
            ),
          h('button', { onclick: again }, _`重新连接`),
        ),
      ].filter(Boolean)
    : [
        h('h3', null, icon('warn'), _`它停了`),
        h('p', null, w.text || _`进程结束了。`),
        h('div.askrow', null, h('button.main', { onclick: again }, _`重新连接`)),
      ];
}

function draw() {
  if (!box) return;
  const c = chats.cur && chats.list.find(c => c.id === chats.cur);
  if (!c) return drawHome();
  const s = sessionOf(c);
  if (shown?.s === s && box.contains(shown.input.el)) return shown.sync();
  drawChat(s);
  if (!s.loaded)
    restore(c).then(
      () => shown?.s === s && shown.sync(),
      e => toast(e.message, { bad: true }),
    );
}

// ---------- 面板外面也要知道的事 ----------
let marked = '';
const badge = () => {
  const now = asking().length + '/' + working().length;
  if (now !== marked) {
    marked = now;
    hub.rail?.();
  }
};
export const railMark = () => (asking().length ? { n: asking().length, hot: true } : { n: working().length });
const flash = () => {
  if (pref('flash') && !document.hasFocus())
    getCurrentWindow()
      .requestUserAttention(2)
      .catch(() => {});
};
const heard = (s, what) => {
  if (what === 'agents') hub.redraw?.(); // “交给 AI”按钮跟着变
  if (what === 'agents' || what === 'list') return box?.isConnected && !shown && draw();
  badge();
  if (what?.error) return toast(what.error.message, { bad: true });
  if (shown?.s === s) shown.sync();
  else if (box?.isConnected && !shown && ['state', 'turn', 'ask', 'answered', 'title'].includes(what)) draw();
  if (!s || s.root !== app.root) return;
  const away = shown?.s !== s || !visible(),
    look = { action: { label: _`去看`, run: () => show(s.id) } };
  if (what === 'ask') {
    flash();
    if (away) toast(_`${agentName(s.chat.agent)} 在等你回答：${titleOfChat(s.chat)}`, look);
  }
  if (what === 'turn' && s.state === 'ready' && !s.queue.length) {
    flash();
    if (away && s.turns.at(-1)?.stop !== 'cancelled')
      toast(_`${agentName(s.chat.agent)} 做完了：${titleOfChat(s.chat)}`, look);
  }
};

// 由 main.js 在所有模块都就绪之后调用
export function startChat() {
  onChat(heard);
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
      shown = null;
      document.body.classList.toggle('chatfull', !!store.get('chatfull'));
      if (app.project) draw();
      return () => {
        document.body.classList.remove('chatfull');
        box = shown = null;
      };
    },
  });
}
export async function projectChanged() {
  forget();
  shown = null;
  chats.cur = store.get('chat:' + app.root);
  try {
    if (!chats.agents) loadAgents().catch(() => {});
    await loadChats();
  } catch (e) {
    /* 读不到列表不挡别的事 */
  }
  if (box?.isConnected) draw();
}
export const whereChanged = () => box?.isConnected && !shown && draw();
