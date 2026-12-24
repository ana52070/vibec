// 一个对话的样子，和“新开一个对话”那一页。中间（AI 视角）和右栏用的是同一套，只是宽窄不同。
import { mark as brand } from '../agent.js';
import { api } from '../api.js';
import { app, attempt, go, issueOf } from '../app.js';
import { _ } from '../i18n.js';
import { newTerminal } from '../plugins/builtin.js';
import { openSettings } from '../settings.js';
import { ask, copy, enter, h, icon, play, reveal, slide, toast } from '../ui.js';
import { installRow } from './agents.js';
import { composer } from './composer.js';
import { bringIn } from './import.js';
import {
  agentName,
  agentOf,
  busy,
  canDo,
  chats,
  create,
  draftChat,
  drop,
  fork,
  mark,
  rename,
  restore,
  send,
  session,
  shut,
  start,
  titleOfChat,
  unread,
  usable,
  useAgent,
} from './store.js';
import { picker, transcript } from './view.js';
import { loginWords } from './words.js';

// ---------- 头像和状态 ----------
export const agentFace = a => {
  const m = brand(a.name);
  return h(
    'i.cface',
    null,
    m.tagName === 'IMG' || !a.icon
      ? m
      : h('img', { src: 'data:image/svg+xml,' + encodeURIComponent(a.icon), alt: '', draggable: false }),
  );
};
export const faceOf = id => agentFace(agentOf(id) || { name: id });
// 状态全程只用这一套说法和图标
export const STATUS = {
  doing: ['ring', _`进行中`],
  review: ['aim', _`等你看`],
  done: ['done', _`已完成`],
  cancelled: ['cancel', _`不做了`],
};
export const statusOf = c => c.status || (c.turns ? 'review' : 'doing');
// 它现在怎么样：ask 等你回答 | busy 在做 | new 有新回答没看 | 其他就是状态本身
export function mood(c) {
  const s = session(c.id);
  if (s?.asks.length) return ['ask', _`在等你回答`];
  if (busy(s)) return ['busy', _`正在做`];
  if (unread(c)) return ['new', _`有新回答，还没看`];
  const k = statusOf(c);
  return [k, STATUS[k][1]];
}
// 头像右下角的小标记。状态刚变时跳一下，眼睛能跟上
const moods = new Map();
export const badged = c => {
  const [k, title] = mood(c),
    old = moods.get(c.id),
    f = faceOf(c.agent),
    dot = h(
      'i.cmood',
      { title, 'data-m': k },
      k === 'busy' ? h('i.spin') : k === 'done' ? icon('check') : k === 'ask' ? '!' : '',
    );
  if (old?.k !== k) moods.set(c.id, { k, at: old ? Date.now() : 0 });
  if (Date.now() - moods.get(c.id).at < 150) play(dot, { transform: 'scale(.3)' }, { transform: 'none' }, 260);
  f.classList.add('has');
  f.append(dot);
  return f;
};

// ---------- 能对一个对话做的事：列表右键、标题旁边、标签右键都用它 ----------
export function actions(c, { rename: again, open, side } = {}) {
  const s = session(c.id),
    st = statusOf(c),
    to = status => attempt(() => mark(c.id, { status }));
  return [
    open && { icon: 'chat', text: _`打开`, run: open },
    side && { icon: 'aside', text: _`放到右栏，边看画布边聊`, run: side },
    again && { icon: 'pen', text: _`改名字`, run: again },
    {
      icon: 'pin',
      text: c.pinned ? _`取消置顶` : _`置顶`,
      run: () => attempt(() => mark(c.id, { pinned: !c.pinned })),
    },
    canDo(c, 'fork') &&
      c.turns > 0 && { icon: 'fork', text: _`分出一个新对话`, sub: _`内容都带过去`, run: () => split(c) },
    c.issue &&
      issueOf({ id: c.issue }) && {
        icon: 'issue',
        text: _`看需求 #${c.issue}`,
        run: () => go({ type: 'issue', id: c.issue }),
      },
    { head: _`状态` },
    ...Object.entries(STATUS).map(([k, [ic, text]]) => ({ icon: ic, text, on: k === st, run: () => to(k) })),
    { sep: true },
    s &&
      !['idle', 'closed'].includes(s.state) && {
        icon: 'stop',
        text: _`结束它的进程`,
        sub: _`记录留着，接着说会重新启动`,
        run: () => attempt(() => shut(s)),
      },
    { icon: 'trash', text: _`删除`, bad: true, run: () => remove(c) },
  ];
}
export async function remove(c) {
  const on = busy(session(c.id));
  if (
    !(await ask(
      _`删除“${titleOfChat(c)}”？`,
      (on ? _`它正在干活，会先停下。` : '') + _`记录会进回收站。它改过的代码和交过的 PR 不受影响。`,
      _`删除`,
    ))
  )
    return;
  await attempt(() => drop(c));
}
// 从第 turn 轮后面分出去（不写就是从最后），分完直接打开
const split = (c, turn = null) =>
  attempt(async () => {
    const s = session(c.id) || { root: app.root, id: c.id, chat: c, turns: [] },
      made = await fork(s, turn);
    seat.open(made.id);
    toast(_`已经分出来了。代码还是同一份，两边都在改的话注意别打架。`);
  });
// 打开一个对话，由 panel.js 填：在哪个视角就开在哪
export const seat = { open: null, side: null, center: null };

// ---------- 对话 ----------
export function room(s, { center }) {
  const c = s.chat;
  let input = null,
    stick = true,
    last = 0, // 上次滚到哪
    raf = 0;
  const act = {
    fork: turn => split(c, s.turns.indexOf(turn)),
    edit: turn => input.rewrite(s.turns.indexOf(turn), turn.user),
    quote: t => input.quote(t),
    fix: (turn, kind, last) =>
      [
        last &&
          turn.user &&
          h(
            'button.main',
            { onclick: e => attempt(() => send(s, turn.user), e.currentTarget) },
            icon('retry'),
            _`再试一次`,
          ),
        last &&
          kind === 'long' &&
          s.commands.some(x => x.name === 'compact') &&
          h(
            'button',
            { onclick: () => attempt(() => send(s, [{ type: 'text', text: '/compact' }])) },
            icon('squeeze'),
            _`压缩前面的内容`,
          ),
        last && h('button', { onclick: () => seat.open(null) }, _`新开一个对话`),
      ].filter(Boolean),
  };
  const view = transcript(s, act);
  input = composer(s, {
    sent: () => (stick = true),
    // 从改的那一句前面分出去，在新对话里发
    rewrite: async (turn, blocks) => {
      const chat = turn > 0 ? await fork(s, turn - 1) : (await create(c.agent, c.issue)).chat,
        made = await restore(chat);
      seat.open(chat.id);
      return send(made, blocks);
    },
  });
  const stop = h('div.cstop', { hidden: true }),
    down = h(
      'button.cdown',
      { hidden: true, title: _`到最下面`, 'aria-label': _`到最下面`, onclick: () => bottom(true) },
      icon('down'),
    ),
    list = h('div.clist', { tabIndex: -1 }, view.older, view.el, view.wait, stop),
    load = h('div.cload', { hidden: true }, h('i.spin'), _`正在读记录…`),
    el = h('div.croom' + (center ? '.mid' : ''), null, h('div.cwrap', null, list, load, down), input.el);
  const bottom = smooth => {
    stick = true;
    list.scrollTo({ top: list.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
  };
  list.onscroll = () => {
    if (!list.clientHeight) return;
    const gap = list.scrollHeight - list.scrollTop - list.clientHeight;
    // 只有真的往上翻才放手：滚动通知来得晚，中间内容可能又变高了（比如图刚画完）
    if (gap < 60) stick = true;
    else if (list.scrollTop < last - 1) stick = false;
    last = list.scrollTop;
    const far = gap > 240;
    if (down.hidden === far) {
      down.hidden = !far;
      if (far) enter(down, 0, 8, 160);
    }
    s.at = stick ? null : list.scrollTop; // 切走再回来，还停在看的地方
  };
  // 往上翻时立刻放手，不和它抢滚动条
  list.onwheel = e => {
    if (e.deltaY < 0) stick = false;
  };
  picker(list, act);
  const paint = () => {
    raf = 0;
    if (!list.isConnected) return;
    view.sync();
    input.sync();
    load.hidden = s.loaded;
    const w = s.why;
    if (w && stop.of !== w) {
      stop.of = w;
      stop.replaceChildren(...trouble(s, w));
    }
    reveal(stop, !!w);
    const bare = s.loaded && !s.turns.length && !busy(s) && !w && !s.queue.length,
      old = list.querySelector('.cempty');
    if (bare && !old) list.prepend(hello(s, input));
    else if (!bare) old?.remove();
    if (stick) bottom();
  };
  const sync = () => (raf ||= requestAnimationFrame(paint));
  // 内容变长、输入区变高，都接着贴在最下面
  const keep = new ResizeObserver(() => stick && list.clientHeight && bottom());
  keep.observe(view.el);
  keep.observe(list);
  let once = false;
  return {
    el,
    s,
    input,
    sync,
    // 放进页面以后调用
    placed() {
      input.ready();
      paint();
      if (!once && s.at != null) {
        stick = false;
        list.scrollTop = s.at;
      }
      once = true;
    },
    jump(k) {
      stick = false;
      view.jump(k);
    },
  };
}
// 改名：标题原地变成输入框。回车保存，Esc 不改。
// 菜单开着的时候列表可能刚重画过，手上的标题已经不在页面上，就按 now 找现在的那个
export function retitle(c, title, now) {
  if (!title.isConnected && now) title = document.querySelector(now);
  if (!title) return;
  const i = h('input.retitle', {
    type: 'text',
    value: titleOfChat(c),
    maxLength: 80,
    'aria-label': _`名字`,
    onclick: e => e.stopPropagation(),
    ondblclick: e => e.stopPropagation(),
    onpointerdown: e => e.stopPropagation(),
    onblur: () => end(true),
    onkeydown: e => {
      e.stopPropagation();
      if (e.key === 'Escape') end(false);
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault();
        end(true);
      }
    },
  });
  let over = false;
  const end = keep => {
    if (over) return;
    over = true;
    const v = i.value.trim();
    i.replaceWith(title);
    if (keep && v && v !== titleOfChat(c)) attempt(() => rename(c, v));
  };
  title.replaceWith(i);
  i.select();
  i.focus();
}

// ---------- 刚建好、还没说话 ----------
const says = i =>
  i
    ? [_`这个需求现在做到哪了？`, _`先别动手，说说你打算怎么拆成几个小 PR`]
    : [_`带我看懂这个项目的主线`, _`最近几次提交改了什么？`, _`画布上哪些步骤最容易出问题？`];
const chips = (i, input) =>
  h(
    'div.csays',
    null,
    says(i).map(t => h('button', { onclick: () => input.fill(t) }, t)),
  );
function hello(s, input) {
  const i = s.chat.issue && issueOf({ id: s.chat.issue });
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
    chips(i, input),
  );
}
// 起不来、断了、要登录
function trouble(s, w) {
  const again = () =>
      attempt(async () => {
        s.why = null;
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
        w.text && h('p.raw', null, w.text),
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

// ---------- 新开一个对话 ----------
// 没装任何 Agent 时，先推荐这几个
const first = () =>
  ['claude-acp', 'antigravity-acp', 'codex-acp', 'deepseek-acp', 'gemini', 'kimi-code', 'minimax-code']
    .map(agentOf)
    .filter(Boolean);
export function lobby({ center, issue = null, below }) {
  const ready = usable(),
    el = h('div.croom.lobby' + (center ? '.mid' : ''));
  if (!ready.length) {
    el.append(
      h(
        'div.clist.cfirst',
        null,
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
              first().map(a => installRow(a, () => seat.redraw())),
            )
          : h('p.dim', null, _`正在看电脑上有哪些 Agent…`),
        h('button', { onclick: () => openSettings('agents') }, _`看全部 Agent`),
      ),
    );
    return { el, sync() {}, placed() {} };
  }
  const s = draftChat(issue?.id ?? null),
    input = composer(s, { sent: real => seat.open(real.id) }),
    strip = h('div.agents', { role: 'tablist', 'aria-label': _`用哪个 Agent` });
  const drawStrip = () => {
    strip.replaceChildren(
      ...ready.map(a => {
        const on = a.id === s.chat.agent;
        return h(
          'button' + (on ? '.on' : ''),
          {
            role: 'tab',
            'aria-selected': String(on),
            title: a.name,
            onclick: () => {
              if (on) return input.focus();
              useAgent(s, a.id);
              drawStrip();
              input.sync();
              input.focus();
            },
          },
          agentFace(a),
          h('span', null, a.name),
        );
      }),
    );
    slide(strip, 'agents');
  };
  const head = h(
    'div.greet',
    null,
    h('h2', null, issue ? _`为需求 #${issue.id} 新开一个对话` : _`想让 AI 做什么？`),
    h('p', null, issue ? issue.title : _`它能读这个项目的代码。要改代码，最好先提需求，再拆成小 PR。`),
  );
  const write = h('div.start', null, strip, input.el);
  if (center)
    el.append(
      h(
        'div.clist',
        null,
        head,
        write,
        chips(issue, input),
        h(
          'button.quiet.cbring',
          { onclick: () => bringIn() },
          icon('bring'),
          _`接着以前在 Claude Code 这些工具里聊过的`,
        ),
      ),
    );
  else el.append(h('div.clist', null, below || h('div.cempty', null, head, chips(issue, input))), write);
  return {
    el,
    s,
    input,
    sync: () => input.sync(),
    placed() {
      drawStrip();
      input.ready();
      input.sync();
    },
  };
}
export const copyId = c => async () => {
  if (await copy(c.session || c.id)) toast(_`会话编号已复制`);
};
