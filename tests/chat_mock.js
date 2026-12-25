// 假的 Agent 后台：用 window.__agent(chat, 事件...) 推消息，和真后台走同一条通道
(f, send, d, log) => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="#75818e"/></svg>';
  const A = (id, name, o = {}) => ({id, name, description: name + ' via ACP', website: '', icon: svg, source: 'registry', installed: null, latest: '1.2.0', needs: '', enabled: true, env: [], command: '', args: [], ...o});
  const has = (how, version = '1.2.0') => ({how, version, path: 'C:/x'});
  // 检查脚本的设置比这里晚执行，所以用到时才建
  const agents = () => window.__agents ??= !window.__withagents ? [] : [
    A('claude-acp', 'Claude Agent', {installed: has('managed', '1.1.0')}), A('antigravity-acp', 'Google Antigravity', {installed: has('system')}),
    A('codex-acp', 'Codex', {needs: 'node'}), A('gemini', 'Gemini CLI'), A('goose', 'goose'), A('cline', 'Cline'), A('devin', 'Devin'), A('amp-acp', 'Amp'),
    A('cursor', 'Cursor'), A('kilo', 'Kilo'), A('fast-agent', 'fast-agent', {needs: 'uv'})].map(a => window.__withagents === 2 ? {...a, installed: null} : a);
  const find = id => agents().find(a => a.id === id), chats = () => window.__chats ??= [], logs = () => window.__logs ??= {}, live = {}, asks = {};
  let on = null;
  const now = () => Date.now();
  const push = window.__agent = (chat, ...es) => { for (const x of es) { const e = {t: now(), ...x}; (logs()[chat] ??= []).push(e);
    if (e.k === 'state') live[chat] = e.state === 'closed' ? null : e.state; if (e.k === 'turn') live[chat] = e.state === 'start' ? 'running' : 'ready';
    if (e.k === 'ask') (asks[chat] ??= []).push(e); if (e.k === 'answered') asks[chat] = (asks[chat] || []).filter(a => a.req !== e.req);
    on && send(on, {chat, e});
    const c = chats().find(c => c.id === chat); if (!c || c.status === undefined) continue;
    if (e.k === 'user') { c.turns++; c.status = 'doing'; c.updated = e.t; if (!c.named && !c.issue && c.turns === 1) c.title = (e.blocks.find(b => b.type === 'text')?.text || '').trim().split('\n')[0].slice(0, 40) || c.title; tellChat(c); }
    if (e.k === 'turn' && e.state === 'end') { c.status = 'review'; c.ended = c.updated = e.t; c.model ||= 'Opus 5.6'; const u = e.usage; if (u) for (const [k, n] of Object.entries({input: u.inputTokens, output: u.outputTokens, cache_read: u.cachedReadTokens, total: u.totalTokens})) c.tokens[k] += n || 0; tellChat(c); }
    if (e.k === 'up' && e.u.sessionUpdate === 'session_info_update' && !c.named && !c.issue) { c.title = e.u.title; tellChat(c); } } };
  const mode = v => ({id: 'mode', name: 'Mode', category: 'mode', type: 'select', currentValue: v, options: [{value: 'default', name: 'Default', description: 'Ask before edits'}, {value: 'acceptEdits', name: 'Accept edits'}, {value: 'plan', name: 'Plan'}, {value: 'bypassPermissions', name: 'Bypass permissions'}]});
  const model = v => ({id: 'model', name: 'Model', category: 'model', type: 'select', currentValue: v, options: [{value: 'big', name: 'Opus 5.6', description: 'Most capable'}, {value: 'small', name: 'Haiku 5.5'}]});
  const opts = {};
  const begin = id => { if (live[id]) return; push(id, {k: 'state', state: 'starting'}, {k: 'state', state: 'ready', how: (logs()[id] || []).some(e => e.k === 'user') ? 'resumed' : 'new'}, {k: 'opts', options: opts[id] = [mode('default'), model('big')]}, {k: 'up', u: {sessionUpdate: 'available_commands_update', availableCommands: [{name: 'compact', description: 'Compact the conversation'}, {name: 'review', description: 'Review a pull request'}]}}); };
  // 和真后台一样：对话信息一变就推给界面
  const tellChat = c => on && send(on, {chat: c.id, e: {k: 'chat', t: now(), chat: structuredClone(c)}});
  const blankChat = o => ({title: '', issue: null, created: now(), updated: now(), session: 'sess-' + Math.random().toString(16).slice(2, 10), turns: 0, status: 'doing', pinned: 0, ended: 0, seen: 0, model: '', branch: 'master', tokens: {input: 0, output: 0, cache_read: 0, cache_write: 0, total: 0}, context: null, spent: 0, from: null, source: '', named: false, ...o});
  window.__chat = (id, o) => { const c = chats().find(c => c.id === id); Object.assign(c, o); tellChat(c); };
  const one = a => { const c = chats().find(c => c.id === a.id); if (!c) throw '没有这个对话'; return c; };
  Object.assign(f, {
    acp_agents: a => { if (window.__noagents) throw '读不到'; return structuredClone(agents()); },
    acp_install: async a => { for (const done of [30, 70, 100]) { send(a.on, {step: 'download', text: 'agent.zip', done, total: 100}); await new Promise(r => setTimeout(r, window.__installms || 40)); } Object.assign(find(a.id), {installed: has('managed'), enabled: true}); return structuredClone(find(a.id)); },
    acp_uninstall: a => { find(a.id).installed = null; return true; }, acp_enable: a => { find(a.id).enabled = a.on; return true; }, acp_trust: a => { find(a.id).trust = a.on; for (const c of chats()) if (a.on && c.agent === a.id) for (const q of [...asks[c.id] || []]) if (q.method === 'session/request_permission') { const o = q.params.options.find(o => o.kind === 'allow_once'); o && push(c.id, {k: 'answered', req: q.req, result: {outcome: {outcome: 'selected', optionId: o.optionId}}}); } return true; }, acp_env: a => { find(a.id).env = a.env; return true; },
    acp_custom: a => { const x = A(a.agent.id || 'custom:' + a.agent.name, a.agent.name, {...a.agent, id: a.agent.id || 'custom:' + a.agent.name, icon: '', source: 'custom', installed: has('custom', ''), latest: ''}), k = agents().findIndex(y => y.id === x.id); k < 0 ? agents().push(x) : agents()[k] = x; return structuredClone(x); },
    acp_remove: a => { agents().splice(agents().indexOf(find(a.id)), 1); return true; },
    chat_listen: a => { on = a.on; return true; }, chat_list: () => structuredClone([...chats()].sort((a, b) => b.updated - a.updated)),
    chat_new: a => { const i = d.issues.find(i => i.id === a.issue), c = blankChat({id: 'c' + (chats().length + 1) + '-' + Object.keys(logs()).length, agent: a.agent, title: i ? i.title : window.__lang === 'en' ? 'New chat' : '新对话', issue: a.issue}); chats().push(c); return structuredClone(c); },
    chat_open: a => ({chat: structuredClone(one(a)), events: structuredClone(logs()[a.id] || []), live: live[a.id] || null, asks: structuredClone(asks[a.id] || []), can: {fork: true, list: true, load: true, resume: true}}),
    chat_start: a => { if (window.__nostart) { push(a.id, {k: 'state', state: 'closed', code: 1, text: window.__nostart}); throw window.__nostart; } begin(a.id); return true; },
    chat_send: a => { if (live[a.id] === 'running') throw '上一轮还没做完'; begin(a.id); push(a.id, {k: 'user', blocks: a.blocks}, {k: 'turn', state: 'start'}); window.__reply?.(a.id, a.blocks); return true; },
    chat_cancel: a => { for (const q of asks[a.id] || []) push(a.id, {k: 'answered', req: q.req, result: {outcome: {outcome: 'cancelled'}}}); push(a.id, {k: 'turn', state: 'end', stop: 'cancelled', error: null}); return true; },
    chat_option: a => { const o = opts[a.id].find(o => o.id === a.option); o.currentValue = a.value; push(a.id, {k: 'opts', options: structuredClone(opts[a.id])}); return true; },
    chat_answer: a => { push(a.id, {k: 'answered', req: a.req, result: a.result}); window.__answered?.(a.id, a.result); return true; },
    chat_login: a => a.method === 'term' ? {program: 'C:/x/agent.exe', args: ['login'], env: [['A', '1']]} : (push(a.id, {k: 'state', state: 'ready', how: 'new'}), null),
    chat_stop: a => { push(a.id, {k: 'state', state: 'closed', code: 0, text: ''}); return true; },
    chat_rename: a => { Object.assign(one(a), {title: a.title, named: true}); return structuredClone(one(a)); },
    chat_mark: a => a.ids.map(id => { const c = one({id}), x = a.change; if (x.status) c.status = x.status; if (x.pinned != null) c.pinned = x.pinned ? now() : 0; if (x.seen) c.seen = now(); return structuredClone(c); }),
    chat_search: a => chats().flatMap(c => { let turn = -1; const hits = []; for (const e of logs()[c.id] || []) { if (e.k === 'user') turn++; const t = e.k === 'user' ? e.blocks.map(b => b.text || '').join(' ') : e.u?.sessionUpdate === 'agent_message_chunk' ? e.u.content.text : ''; const k = t.toLowerCase().indexOf(a.q.toLowerCase()); if (k >= 0 && hits.length < 3) hits.push({turn, who: e.k === 'user' ? 'user' : 'agent', text: t.slice(Math.max(0, k - 20), k + 60).replace(/\n/g, ' ')}); } return hits.length ? [{id: c.id, hits}] : []; }),
    chat_fork: a => { const c = one(a), log = logs()[c.id] || []; let n = -1, cut = log.length; if (a.turn != null) for (let k = 0; k < log.length; k++) if (log[k].k === 'user' && ++n > a.turn) { cut = k; break; }
      const x = blankChat({...structuredClone(c), id: 'f' + (chats().length + 1), title: c.title + '（分叉）', created: now(), updated: now(), pinned: 0, turns: a.turn == null ? c.turns : a.turn + 1, from: {chat: c.id, title: c.title, turn: a.turn}}); chats().push(x); logs()[x.id] = structuredClone(log.slice(0, cut)); return structuredClone(x); },
    chat_sessions: async a => { await new Promise(r => setTimeout(r, window.__slow || 30)); if (window.__nosessions) throw window.__nosessions; return (window.__sessions || [['s1', '修好温控的抖动', 2], ['s2', '把日志改成环形缓冲', 26], ['s3', '', 300]]).map(([session, title, h]) => ({session, title, updated: now() - h * 36e5, known: chats().find(c => c.session === session)?.id || null})); },
    chat_import: async a => { const done = [], failed = []; for (const [k, x] of a.items.entries()) { await new Promise(r => setTimeout(r, window.__slow || 20)); if (window.__badimport === x.session) failed.push({session: x.session, error: '读不出来'}); else { const c = blankChat({id: 'i-' + x.session, agent: a.agent, title: x.title || '以前的会话', session: x.session, created: x.updated, updated: x.updated, ended: x.updated, seen: x.updated, status: 'review', turns: 1, source: 'import'}); chats().push(c); logs()[c.id] = [{k: 'user', t: x.updated, blocks: [{type: 'text', text: '以前问的：' + x.title}]}, {k: 'turn', t: x.updated, state: 'start'}, {k: 'up', t: x.updated, u: {sessionUpdate: 'agent_message_chunk', content: {type: 'text', text: '以前答的'}}}, {k: 'turn', t: x.updated, state: 'end', stop: 'end_turn', error: null}]; done.push(structuredClone(c)); } send(a.on, {done: k + 1, total: a.items.length}); } return {done, failed}; },
    chat_delete: a => { chats().splice(chats().indexOf(one(a)), 1); return true; },
  });
}
