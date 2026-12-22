// 和 Agent 的对话：后台推来一条条事件，这里归并成一轮一轮的内容。只管数据，不碰页面。
import { Channel } from '@tauri-apps/api/core';
import { api } from '../api.js';
import { app } from '../app.js';
import { _ } from '../i18n.js';
import { store } from '../ui.js';
import { reword } from './words.js';

export const chats = { list: [], agents: null, cur: null };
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

export const agentsChanged = () => tell(null, 'agents');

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
  draft: { text: '', files: [] },
  loaded: false,
});
export function open(chat) {
  if (!live.has(chat.id)) live.set(chat.id, blank(chat));
  return live.get(chat.id);
}

// ---------- 把事件归并进来 ----------
const turnNow = s => s.turns.at(-1) || newTurn(s, null, 0);
const newTurn = (s, user, t) => {
  const x = { user, items: [], t0: t, t1: 0, stop: '', error: null };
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

function flow(turn, type, u) {
  // 同一段话会拆成很多片；换了别的内容，或者换了消息编号，才另起一段
  const c = u.content,
    last = turn.items.at(-1);
  if (c?.type === 'image') return add(turn, { type: 'image', pic: c });
  const t = text(c);
  if (!t) return;
  if (last?.type === type && (last.mid || '') === (u.messageId || '')) {
    last.text += t;
    touch(last);
  } else add(turn, { type, text: t, mid: u.messageId || '', t: turn.now });
}
function tool(s, turn, u) {
  let it = s.tools.get(u.toolCallId);
  if (!it) {
    it = add(turn, { type: 'tool', id: u.toolCallId, status: 'pending', title: '', content: [], locations: [] });
    s.tools.set(u.toolCallId, it);
  }
  for (const k of ['title', 'kind', 'status', 'content', 'locations', 'rawInput', 'rawOutput', 'name'])
    if (u[k] != null && !(k === 'content' && !u[k].length && it.content.length)) it[k] = u[k];
  const up = u._meta?.claudeCode?.parentToolUseId || u.parentToolCallId;
  if (up) it.parent = up;
  touch(it);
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
    case 'session_info_update':
      if (u.title) s.said = u.title;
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
      return flow(turn, 'text', u);
    case 'agent_thought_chunk':
      return flow(turn, 'think', u);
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
      s.fresh = newTurn(s, e.blocks, e.t);
      break;
    case 'up':
      update(s, e.u, e.t);
      break;
    case 'ask':
      s.asks.push(e);
      if (e.params.toolCall) tool(s, turnNow(s), e.params.toolCall);
      break;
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
          touch(it);
        }
      } else add(turnNow(s), { type: 'qa', ask: a.params, action: r.action, content: r.content || {} });
      break;
    }
    case 'turn':
      if (e.state === 'start') s.state = 'running';
      else {
        const turn = turnNow(s);
        Object.assign(turn, { t1: e.t, stop: e.stop || '', error: e.error || null });
        for (const it of turn.items)
          if (it.type === 'tool' && ['pending', 'in_progress'].includes(it.status)) {
            it.status = 'stopped';
            touch(it);
          }
        s.asks = [];
        s.state = 'ready';
        if (e.error?.auth) s.why = { ...s.why, auth: true, text: e.error.text };
      }
      break;
    case 'opts':
      s.options = reword(s.chat.agent, e.options || []);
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
function take(s, e) {
  const was = s.state;
  reduce(s, e);
  if (e.k === 'user' || e.k === 'turn') bump(s, e.t);
  tell(s, e.k);
  if (e.k === 'state' && e.text && e.state !== 'closed') tell(s, { error: new Error(e.text) }); // 比如记录存不进去：不断开，但要说
  if (e.k === 'turn' && e.state === 'end') {
    name(s);
    const next = s.queue[0];
    if (next && !e.error && e.stop !== 'cancelled') {
      s.queue.shift();
      send(s, next.blocks).catch(x => tell(s, { error: x }));
    }
  } else if (was !== s.state) tell(s, 'state');
}
const bump = (s, t) => {
  s.chat.updated = t;
  const c = chats.list.find(c => c.id === s.id);
  if (c) c.updated = t;
  chats.list.sort((a, b) => b.updated - a.updated);
};
// Agent 给起的名字只在用户没起过、也不属于某个需求时用
async function name(s) {
  if (!s.said || s.chat.issue || s.chat.title !== s.auto) return;
  s.auto = s.said;
  Object.assign(s.chat, await api.chat_rename({ root: s.root, id: s.id, title: s.said }).catch(() => ({})));
  tell(s, 'title');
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
  chats.list = list;
  tell(null, 'list');
}
export async function create(agent, issue = null) {
  await hook();
  const chat = await api.chat_new({ root: app.root, agent, issue }),
    s = open(chat);
  s.loaded = true;
  s.auto = chat.title;
  chats.list.unshift(chat);
  store.set('agent', agent);
  tell(null, 'list');
  return s;
}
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
    s.why = null;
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
export const start = s => api.chat_start({ root: s.root, id: s.id });
export async function send(s, blocks) {
  if (busy(s)) {
    s.queue.push({ blocks });
    return tell(s, 'queue');
  }
  const first = !s.turns.length && !s.chat.issue && s.chat.title === s.auto,
    t = blocks
      .find(b => b.type === 'text')
      ?.text.trim()
      .split('\n')[0]
      .slice(0, 40);
  s.state = 'running';
  tell(s, 'state');
  try {
    await api.chat_send({ root: s.root, id: s.id, blocks });
    if (first && t) {
      s.auto = t;
      Object.assign(s.chat, await api.chat_rename({ root: s.root, id: s.id, title: t }));
      tell(s, 'title');
    }
  } catch (e) {
    if (s.state === 'running') s.state = 'idle';
    tell(s, 'state');
    throw e;
  }
}
export async function shut(s) {
  await api.chat_stop({ id: s.id });
  s.state = 'idle';
  s.why = null;
  tell(s, 'state');
}
export const stop = s => api.chat_cancel({ id: s.id });
export const answer = (s, a, result) => api.chat_answer({ id: s.id, req: a.req, result });
export const option = (s, o, value) => api.chat_option({ id: s.id, option: o.id, value });
export async function rename(s, title) {
  s.auto = null;
  Object.assign(s.chat, await api.chat_rename({ root: s.root, id: s.id, title }));
  tell(s, 'title');
}
export async function drop(chat) {
  await api.chat_delete({ root: app.root, id: chat.id });
  live.delete(chat.id);
  chats.list = chats.list.filter(c => c.id !== chat.id);
  if (chats.cur === chat.id) chats.cur = null;
  tell(null, 'list');
}
export function forget() {
  // 换项目：别的项目里正在跑的不打断，只是不再显示
  chats.list = [];
  chats.cur = null;
}
