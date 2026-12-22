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
    on && send(on, {chat, e}); } };
  const mode = v => ({id: 'mode', name: 'Mode', category: 'mode', type: 'select', currentValue: v, options: [{value: 'default', name: 'Default', description: 'Ask before edits'}, {value: 'acceptEdits', name: 'Accept edits'}, {value: 'plan', name: 'Plan'}, {value: 'bypassPermissions', name: 'Bypass permissions'}]});
  const model = v => ({id: 'model', name: 'Model', category: 'model', type: 'select', currentValue: v, options: [{value: 'big', name: 'Opus 5.6', description: 'Most capable'}, {value: 'small', name: 'Haiku 5.5'}]});
  const opts = {};
  const begin = id => { if (live[id]) return; push(id, {k: 'state', state: 'starting'}, {k: 'state', state: 'ready', how: (logs()[id] || []).some(e => e.k === 'user') ? 'resumed' : 'new'}, {k: 'opts', options: opts[id] = [mode('default'), model('big')]}, {k: 'up', u: {sessionUpdate: 'available_commands_update', availableCommands: [{name: 'compact', description: 'Compact the conversation'}, {name: 'review', description: 'Review a pull request'}]}}); };
  const one = a => { const c = chats().find(c => c.id === a.id); if (!c) throw '没有这个对话'; return c; };
  Object.assign(f, {
    acp_agents: a => { if (window.__noagents) throw '读不到'; return structuredClone(agents()); },
    acp_install: async a => { for (const done of [30, 70, 100]) { send(a.on, {step: 'download', text: 'agent.zip', done, total: 100}); await new Promise(r => setTimeout(r, window.__installms || 40)); } Object.assign(find(a.id), {installed: has('managed'), enabled: true}); return structuredClone(find(a.id)); },
    acp_uninstall: a => { find(a.id).installed = null; return true; }, acp_enable: a => { find(a.id).enabled = a.on; return true; }, acp_env: a => { find(a.id).env = a.env; return true; },
    acp_custom: a => { const x = A(a.agent.id || 'custom:' + a.agent.name, a.agent.name, {...a.agent, id: a.agent.id || 'custom:' + a.agent.name, icon: '', source: 'custom', installed: has('custom', ''), latest: ''}), k = agents().findIndex(y => y.id === x.id); k < 0 ? agents().push(x) : agents()[k] = x; return structuredClone(x); },
    acp_remove: a => { agents().splice(agents().indexOf(find(a.id)), 1); return true; },
    chat_listen: a => { on = a.on; return true; }, chat_list: () => structuredClone([...chats()].sort((a, b) => b.updated - a.updated)),
    chat_new: a => { const i = d.issues.find(i => i.id === a.issue), c = {id: 'c' + (chats().length + 1) + '-' + Object.keys(logs()).length, agent: a.agent, title: i ? i.title : window.__lang === 'en' ? 'New chat' : '新对话', issue: a.issue, created: now(), updated: now(), session: '', turns: 0}; chats().push(c); return structuredClone(c); },
    chat_open: a => ({chat: structuredClone(one(a)), events: structuredClone(logs()[a.id] || []), live: live[a.id] || null, asks: structuredClone(asks[a.id] || [])}),
    chat_start: a => { if (window.__nostart) { push(a.id, {k: 'state', state: 'closed', code: 1, text: window.__nostart}); throw window.__nostart; } begin(a.id); return true; },
    chat_send: a => { if (live[a.id] === 'running') throw '上一轮还没做完'; begin(a.id); push(a.id, {k: 'user', blocks: a.blocks}, {k: 'turn', state: 'start'}); one(a).updated = now(); window.__reply?.(a.id, a.blocks); return true; },
    chat_cancel: a => { for (const q of asks[a.id] || []) push(a.id, {k: 'answered', req: q.req, result: {outcome: {outcome: 'cancelled'}}}); push(a.id, {k: 'turn', state: 'end', stop: 'cancelled', error: null}); return true; },
    chat_option: a => { const o = opts[a.id].find(o => o.id === a.option); o.currentValue = a.value; push(a.id, {k: 'opts', options: structuredClone(opts[a.id])}); return true; },
    chat_answer: a => { push(a.id, {k: 'answered', req: a.req, result: a.result}); window.__answered?.(a.id, a.result); return true; },
    chat_login: a => a.method === 'term' ? {program: 'C:/x/agent.exe', args: ['login'], env: [['A', '1']]} : (push(a.id, {k: 'state', state: 'ready', how: 'new'}), null),
    chat_stop: a => { push(a.id, {k: 'state', state: 'closed', code: 0, text: ''}); return true; },
    chat_rename: a => { one(a).title = a.title; return structuredClone(one(a)); }, chat_delete: a => { chats().splice(chats().indexOf(one(a)), 1); return true; },
  });
}
