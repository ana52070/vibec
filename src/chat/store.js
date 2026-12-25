// 和 Agent 的对话：后台推来一条条事件，这里归并成一轮一轮的内容。只管数据，不碰页面。
import { Channel } from '@tauri-apps/api/core';
import { api } from '../api.js';
import { app } from '../app.js';
import { _ } from '../i18n.js';
import { store } from '../ui.js';
import { modelName, reword } from './words.js';

export const chats = { list: [], agents: null, cur: null, ready: false }; // cur：右栏里开着的那个
const live = new Map(), // 对话 id → 这次打开后的内容
  heard = [];
export const onChat = fn => heard.push(fn); // fn(会话, 这次变了什么)
const tell = (s, what) => heard.forEach(fn => fn(s, what));

export const session = id => live.get(id);
export const agentOf = id => chats.agents?.find(a => a.id === id);
export const agentName = id => agentOf(id)?.name || id;
// 常用的排前面，“交给 AI”第一次默认用第一个
export const HOT = [
  'claude-acp',
  'codex-acp',
  'antigravity-acp',
  'deepseek-acp',
  'gemini',
  'opencode',
  'kimi-code',
  'minimax-code',
  'qwen-code',
];
export const byHot = (a, b) =>
  (HOT.indexOf(a.id) + 1 || 99) - (HOT.indexOf(b.id) + 1 || 99) || a.name.localeCompare(b.name);
export const usable = () => (chats.agents || []).filter(a => a.installed && a.enabled).sort(byHot);
// 需求的对话跟着需求叫，需求改名它也改；自己起过名的不动
const PLAIN = /^(新对话|New chat)$/;
export const titleOfChat = c =>
  (c.issue && PLAIN.test(c.title) && app.issues.find(i => i.id === c.issue)?.title) || c.title || _`新对话`;
export const chatsOf = issue => chats.list.filter(c => c.issue === issue);
export const busy = s => s && ['starting', 'running'].includes(s.state);
export const working = () => [...live.values()].filter(busy);
export const asking = () => [...live.values()].filter(s => s.asks.length);
export const chatOf = id => chats.list.find(c => c.id === id);
export const canDo = (c, what) => (session(c.id)?.can || agentOf(c.agent)?.can)?.[what] !== false; // 没连过时先当它会
export const unread = c => c.ended > (c.seen || 0) && !busy(session(c.id));

export const agentsChanged = () => tell(null, 'agents');

// 没写完的话存在本机，重开还在。图片太大，不存
const draftKey = id => 'say:' + (id || app.root);
export const keepDraft = s => {
  const files = s.draft.files.filter(f => !f.data && !f.body);
  store.set(draftKey(s.id), s.draft.text.trim() || files.length ? { text: s.draft.text, files } : null);
};
const blank = chat => ({
  id: chat.id,
  chat,
  root: app.root,
  turns: [],
  tools: new Map(),
  options: [],
  commands: [],
  usage: null,
  state: 'idle', // idle 没启动 | starting | ready | running | closed 出错停了
  why: null,
  asks: [],
  queue: [],
  draft: store.get(draftKey(chat.id)) || { text: '', files: [] },
  loaded: false,
  can: null,
});
export function open(chat) {
  if (!live.has(chat.id)) live.set(chat.id, blank(chat));
  return live.get(chat.id);
}

// ---------- 把事件归并进来 ----------
const turnNow = s => s.turns.at(-1) || newTurn(s, null, 0);
const newTurn = (s, user, t) => {
  const x = { user, items: [], t0: t, t1: 0, stop: '', error: null, model: '', usage: null };
  s.turns.push(x);
  return x;
};
const touch = it => {
  it.rev = (it.rev || 0) + 1;
  return it;
};
const add = (turn, it) => {
  turn.items.push(touch(it));
  return it;
};
const text = c => (c?.type === 'text' ? c.text : c?.type === 'resource_link' ? c.uri : c?.resource?.text || '');

// 子 Agent 做的事记在派它的那一步下面，不和主线混在一起
const bossOf = (s, u) => s.tools.get(u._meta?.claudeCode?.parentToolUseId || u.parentToolCallId);
function under(boss, it) {
  boss.kids.push(touch(it));
  it.boss = boss;
  return it;
}
const wake = it => {
  for (let x = it; x; x = x.boss) touch(x);
};
function flow(s, turn, type, u) {
  // 同一段话会拆成很多片；换了别的内容，或者换了消息编号，才另起一段
  const c = u.content,
    boss = bossOf(s, u),
    last = (boss ? boss.kids : turn.items).at(-1),
    put = it => (boss ? (under(boss, it), wake(boss)) : add(turn, it));
  if (c?.type === 'image') return put({ type: 'image', pic: c });
  const t = text(c);
  if (!t) return;
  if (last?.type === type && (last.mid || '') === (u.messageId || '')) {
    last.text += t;
    wake(last);
  } else put({ type, text: t, mid: u.messageId || '', t: turn.now });
}
const ENDED = ['completed', 'failed', 'stopped'];
function tool(s, turn, u) {
  let it = s.tools.get(u.toolCallId);
  if (!it) {
    const boss = bossOf(s, u);
    it = {
      type: 'tool',
      id: u.toolCallId,
      status: 'pending',
      title: '',
      content: [],
      locations: [],
      kids: [],
      t0: turn.now,
    };
    boss ? under(boss, it) : add(turn, it);
    s.tools.set(u.toolCallId, it);
  }
  for (const k of ['title', 'kind', 'status', 'content', 'locations', 'rawInput', 'rawOutput', 'name'])
    if (u[k] != null && !(k === 'content' && !u[k].length && it.content.length)) it[k] = u[k];
  const m = u._meta;
  if (m?.claudeCode?.toolName) it.tool = m.claudeCode.toolName;
  const small = m?.contextCompaction ?? m?.jetbrains?.air?.contextCompaction;
  if (small) it.compact = { ...it.compact, ...small };
  if (ENDED.includes(it.status) && !it.t1) it.t1 = turn.now;
  wake(it);
}
function update(s, u, t) {
  // 这几种说的是整个对话，不属于哪一轮
  switch (u.sessionUpdate) {
    case 'available_commands_update':
      s.commands = u.availableCommands || [];
      return;
    case 'usage_update':
      s.usage = { used: u.used, size: u.size };
      return;
    case 'agent_message_chunk':
    case 'agent_thought_chunk':
    case 'tool_call':
    case 'tool_call_update':
    case 'plan':
      break;
    default:
      return;
  }
  const turn = turnNow(s);
  turn.now = t;
  switch (u.sessionUpdate) {
    case 'agent_message_chunk':
      return flow(s, turn, 'text', u);
    case 'agent_thought_chunk':
      return flow(s, turn, 'think', u);
    case 'tool_call':
    case 'tool_call_update':
      return tool(s, turn, u);
    case 'plan': {
      const old = turn.items.find(i => i.type === 'plan');
      if (old) {
        old.entries = u.entries;
        return touch(old);
      }
      return add(turn, { type: 'plan', entries: u.entries });
    }
  }
}
const NICE = {
  allow_once: _`允许这一次`,
  allow_always: _`以后都允许`,
  reject_once: _`不允许`,
  reject_always: _`一直不允许`,
};
export const optionName = o => NICE[o.kind] || o.name;
export function reduce(s, e) {
  switch (e.k) {
    case 'user':
      newTurn(s, e.blocks, e.t);
      break;
    case 'up':
      update(s, e.u, e.t);
      break;
    case 'ask':
      s.asks.push(e);
      if (e.params.toolCall) {
        const turn = turnNow(s);
        turn.now = e.t;
        tool(s, turn, e.params.toolCall);
      }
      break;
    case 'auto': {
      // 设了“全部允许”，后台替你点的头
      const turn = turnNow(s);
      turn.now = e.t;
      if (e.call) tool(s, turn, e.call);
      const it = s.tools.get(e.call?.toolCallId || e.tool);
      if (it) {
        it.auto = true;
        wake(it);
      }
      break;
    }
    case 'answered': {
      const k = s.asks.findIndex(a => a.req === e.req),
        a = s.asks[k];
      if (!a) break;
      s.asks.splice(k, 1);
      const r = e.result || {};
      if (a.params.toolCall) {
        const it = s.tools.get(a.params.toolCall.toolCallId),
          o = a.params.options.find(o => o.optionId === r.outcome?.optionId);
        if (it) {
          it.answer = o ? { ok: o.kind.startsWith('allow'), text: optionName(o) } : { ok: false, text: _`没有回答` };
          wake(it);
        }
      } else add(turnNow(s), { type: 'qa', ask: a.params, action: r.action, content: r.content || {} });
      break;
    }
    case 'turn':
      if (e.state === 'start') {
        s.state = 'running';
        if (e.model) turnNow(s).model = e.model;
      } else {
        const turn = turnNow(s);
        Object.assign(turn, { t1: e.t, stop: e.stop || '', error: e.error || null, usage: e.usage || null });
        const halt = list => {
          for (const it of list)
            if (it.type === 'tool') {
              halt(it.kids);
              if (ENDED.includes(it.status)) continue;
              it.status = 'stopped';
              it.t1 = e.t;
              wake(it);
            }
        };
        halt(turn.items);
        s.asks = [];
        s.state = 'ready';
        if (e.error?.auth) s.why = { ...s.why, auth: true, text: e.error.text };
      }
      break;
    case 'opts':
      s.options = reword(s.chat.agent, e.options || []);
      if (s.options.length) store.set('opts:' + s.chat.agent, s.options); // 下次新开对话，没启动前就能选
      break;
    case 'state':
      s.state = e.state;
      s.why = e.state === 'closed' || e.auth ? e : null;
      if (e.state === 'closed') {
        s.asks = [];
        const turn = s.turns.at(-1);
        if (turn && !turn.t1) turn.t1 = e.t;
      }
      if (e.how === 'fresh' && s.turns.length)
        add(turnNow(s), { type: 'note', text: _`接不回之前的会话，已经开了新的。它不记得上面的内容。` });
  }
}

// ---------- 和后台打交道 ----------
let hooked = null;
const hook = () =>
  (hooked ||= (async () => {
    const on = new Channel();
    on.onmessage = ({ chat, e }) => {
      if (e.k === 'chat') return merge(e.chat);
      const s = live.get(chat);
      if (!s) return;
      if (!s.loaded) return s.early?.push(e); // 历史还没读完，先排着
      take(s, e);
    };
    await api.chat_listen({ on });
  })().catch(e => {
    hooked = null;
    throw e;
  }));
// 名字、状态、模型、用量都由后台说了算，变了就推过来
const sort = () => chats.list.sort((a, b) => b.updated - a.updated);
function merge(c) {
  const old = chatOf(c.id),
    s = live.get(c.id);
  if (old) Object.assign(old, c);
  if (s && s.chat !== old) Object.assign(s.chat, c);
  if (!old && !s) return;
  sort();
  tell(s || null, 'meta');
}
function take(s, e) {
  const was = s.state;
  reduce(s, e);
  tell(s, e.k);
  if (e.k === 'state' && e.text && e.state !== 'closed') tell(s, { error: new Error(e.text) }); // 比如记录存不进去：不断开，但要说
  if (e.k === 'turn' && e.state === 'end') {
    const go = !e.error && (e.stop !== 'cancelled' || s.hurry);
    s.hurry = false;
    if (go) flush(s);
  } else if (was !== s.state) tell(s, 'state');
  if (e.k === 'state' && e.state === 'ready') settle(s);
}
// 刚启动好：先把启动前选的模式、模型换上，再发等着的话
async function settle(s) {
  const picks = Object.entries(s.picks || {});
  s.picks = null;
  for (const [id, value] of picks)
    await api.chat_option({ id: s.id, option: id, value }).catch(x => tell(s, { error: x }));
  flush(s);
}
function flush(s) {
  if (s.sending || s.state !== 'ready' || !s.queue.length) return;
  send(s, s.queue.shift().blocks).catch(x => tell(s, { error: x }));
}

export async function loadAgents(refresh = false) {
  chats.agents = await api.acp_agents({ refresh });
  tell(null, 'agents');
  return chats.agents;
}
export async function loadChats() {
  const root = app.root;
  await hook();
  const list = root ? await api.chat_list({ root }) : [];
  if (root !== app.root) return;
  chats.list = list.map(c => (live.has(c.id) ? Object.assign(live.get(c.id).chat, c) : c));
  chats.ready = true;
  tell(null, 'list');
}
const adopt = chat => {
  chats.list.unshift(chat);
  sort();
  return chat;
};
export async function create(agent, issue = null) {
  await hook();
  const chat = await api.chat_new({ root: app.root, agent, issue }),
    s = open(adopt(chat));
  s.loaded = true;
  store.set('agent', agent);
  tell(null, 'list');
  return s;
}
// 这个 Agent 上次给的选项；模型换成这个对话真正用的那个
const lastOptions = chat =>
  structuredClone(store.get('opts:' + chat.agent) || []).map(o => {
    const all = (o.options || []).flatMap(x => x.options || [x]),
      own = (o.category === 'model' || o.id === 'model') && all.find(x => modelName(x) === chat.model);
    return own ? { ...o, currentValue: own.value } : o;
  });
// 打开旧对话：读回记录。正在跑的接着听
export async function restore(chat) {
  await hook();
  const s = open(chat);
  if (s.loaded || s.early) return s;
  s.early = [];
  try {
    const got = await api.chat_open({ root: s.root, id: s.id });
    for (const e of got.events) reduce(s, e);
    s.asks = got.asks || [];
    s.state = got.live || 'idle';
    s.can = got.can || null;
    s.why = null;
    if (!s.options.length) s.options = lastOptions(chat); // 没启动也能先看、先选
    const last = s.turns.at(-1);
    if (last && !last.t1 && !busy(s)) last.t1 = last.now || last.t0;
    s.loaded = true;
    s.early.forEach(e => reduce(s, e));
  } finally {
    s.early = null;
  }
  tell(s, 'loaded');
  return s;
}

// ---------- 还没开始的对话：先写、先选，发出去那一下才真的建 ----------
let fresh = null;
const lastAgent = () => {
  const list = usable(),
    old = store.get('agent');
  return (list.find(a => a.id === old) || list[0])?.id || '';
};
export function draftChat(issue = null) {
  if (!fresh || fresh.root !== app.root)
    fresh = { ...blank({ id: '', agent: '', issue, title: '' }), loaded: true, fresh: true, picks: {} };
  fresh.chat.issue = issue;
  if (!usable().some(a => a.id === fresh.chat.agent)) useAgent(fresh, lastAgent());
  return fresh;
}
export function useAgent(s, agent) {
  s.chat.agent = agent;
  s.picks = {};
  s.options = structuredClone(store.get('opts:' + agent) || []);
}
async function launch(s, blocks) {
  const { agent, issue } = s.chat,
    real = await create(agent, issue);
  Object.assign(real, { picks: s.picks, queue: [{ blocks }] });
  store.set(draftKey(''), null);
  fresh = null;
  start(real).catch(x => tell(real, { error: x }));
  return real;
}

export const start = s => api.chat_start({ root: s.root, id: s.id });
// 返回真正收到这句话的对话：新开的会换成刚建好的那个
export async function send(s, blocks) {
  if (s.fresh) return launch(s, blocks);
  if (busy(s) || s.sending) {
    s.queue.push({ blocks });
    tell(s, 'queue');
    return s;
  }
  if (['idle', 'closed'].includes(s.state) && Object.keys(s.picks || {}).length) {
    // 启动前换过模式或模型：先启动、换好，再发
    const x = { blocks };
    s.queue.unshift(x);
    try {
      await start(s);
    } catch (e) {
      s.queue.splice(s.queue.indexOf(x), 1);
      throw e;
    }
    return s;
  }
  s.sending = true;
  s.state = 'running';
  tell(s, 'state');
  try {
    await api.chat_send({ root: s.root, id: s.id, blocks });
  } catch (e) {
    if (s.state === 'running') s.state = 'idle';
    tell(s, 'state');
    throw e;
  } finally {
    s.sending = false;
  }
  return s;
}
// 不等了：停下这一轮，马上发排在第 k 个的
export async function hurry(s, k) {
  s.queue.unshift(...s.queue.splice(k, 1));
  tell(s, 'queue');
  if (!busy(s)) return flush(s);
  s.hurry = true;
  await stop(s);
}
export async function shut(s) {
  await api.chat_stop({ id: s.id });
  s.state = 'idle';
  s.why = null;
  s.asks = [];
  tell(s, 'state');
}
export const stop = s => api.chat_cancel({ id: s.id });
export const answer = (s, a, result) => api.chat_answer({ id: s.id, req: a.req, result });
export async function option(s, o, value) {
  if (!s.fresh && s.state !== 'idle' && s.state !== 'closed') return api.chat_option({ id: s.id, option: o.id, value });
  // 没启动：先记着，启动好了再换
  (s.picks ||= {})[o.id] = value;
  s.options = s.options.map(x => (x.id === o.id ? { ...x, currentValue: value } : x));
  tell(s, 'opts');
}
// 这个 Agent 要动手时：true 全部允许，false 每次问我
export async function trust(id, on) {
  await api.acp_trust({ id, on });
  const a = agentOf(id);
  if (a) a.trust = on;
  tell(null, 'trust');
}
export async function rename(chat, title) {
  merge(await api.chat_rename({ root: app.root, id: chat.id, title }));
}
export async function mark(ids, change) {
  for (const c of await api.chat_mark({ root: app.root, ids: [ids].flat(), change })) merge(c);
}
// 看到了：不算未读
export function look(c) {
  if (!c?.ended || c.seen >= c.ended) return;
  c.seen = Date.now();
  api.chat_mark({ root: app.root, ids: [c.id], change: { seen: true } }).catch(() => {});
}
// 从第 turn 轮后面分出一个新对话；null 是从最后
export async function fork(s, turn = null) {
  const last = turn == null || turn >= s.turns.length - 1,
    chat = adopt(await api.chat_fork({ root: s.root, id: s.id, turn: last ? null : turn }));
  tell(null, 'list');
  return chat;
}
export async function bring(agent, items, on) {
  const ch = new Channel();
  ch.onmessage = on;
  const got = await api.chat_import({ root: app.root, agent, items, on: ch });
  await loadChats();
  return got;
}
export const sessionsOf = agent => api.chat_sessions({ root: app.root, agent });
export const searchChats = q => api.chat_search({ root: app.root, q });
export async function drop(chat) {
  await api.chat_delete({ root: app.root, id: chat.id });
  live.delete(chat.id);
  store.set(draftKey(chat.id), null);
  chats.list = chats.list.filter(c => c.id !== chat.id);
  if (chats.cur === chat.id) chats.cur = null;
  tell(null, 'list');
}
export function forget() {
  // 换项目：别的项目里正在跑的不打断，只是不再显示
  chats.list = [];
  chats.cur = null;
  chats.ready = false;
}
