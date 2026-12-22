// Vibec 插件 SDK。每个插件页面里先加载它，然后用全局的 vibec。说明见 docs/插件开发.md。
// Load this first in every plugin page, then use the global `vibec`. See docs/plugins.md.
(() => {
  'use strict';
  const waiting = new Map(),
    heard = new Map();
  let serial = 0,
    info = null,
    ready;
  const started = new Promise(ok => {
    ready = ok;
  });
  const post = msg => parent.postMessage({ vibec: 1, ...msg }, '*');
  const call = async (name, ...args) => {
    await started;
    return new Promise((ok, no) => {
      const n = ++serial;
      waiting.set(n, [ok, no]);
      post({ type: 'call', n, name, args });
    });
  };
  const on = (name, fn) => {
    if (!heard.has(name)) heard.set(name, new Set());
    heard.get(name).add(fn);
    return () => heard.get(name).delete(fn);
  };
  const fire = (name, value) => heard.get(name)?.forEach(fn => fn(value));
  const paint = ({ theme, vars }) => {
    const root = document.documentElement;
    root.dataset.theme = theme;
    for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v);
  };

  addEventListener('message', e => {
    const m = e.data;
    if (e.source !== parent || m?.vibec !== 1) return;
    if (m.type === 'ready') {
      info = m;
      document.documentElement.lang = m.lang;
      paint(m);
      ready();
    }
    if (m.type === 'result') {
      const [ok, no] = waiting.get(m.n) || [];
      waiting.delete(m.n);
      'error' in m ? no?.(new Error(m.error)) : ok?.(m.value);
    }
    if (m.type === 'event') {
      if (m.name === 'theme') {
        Object.assign(info, m.value);
        paint(m.value);
      }
      if (m.name === 'settings') info.settings = m.value;
      fire(m.name, m.value);
    }
  });

  // vibec.project.read('a.cpp') → 发给客户端的 'project.read'
  const group = (name, ...list) => Object.fromEntries(list.map(k => [k, (...args) => call(`${name}.${k}`, ...args)]));
  window.vibec = Object.freeze({
    ready: started.then(() => ({ id: info.id, version: info.version, lang: info.lang, theme: info.theme })),
    on,
    ui: group('ui', 'toast', 'openPanel', 'openFile', 'openFunction'),
    project: group('project', 'info', 'files', 'read', 'write', 'create'),
    git: group('git', 'status', 'log', 'diff'),
    canvas: group('canvas', 'get', 'selection'),
    issues: group('issues', 'list'),
    terminal: group('terminal', 'open', 'send'),
    clipboard: group('clipboard', 'write'),
    storage: group('storage', 'get', 'set'),
    commands: { on: (id, fn) => on(`command:${id}`, fn) },
    settings: {
      get: async key => {
        await started;
        return key === undefined ? { ...info.settings } : info.settings[key];
      },
      onChange: fn => on('settings', fn),
    },
  });
  // 焦点在插件里时，客户端的快捷键照样能用。复制粘贴这些留给页面自己
  addEventListener('keydown', e => {
    const mod = e.ctrlKey || e.metaKey || e.altKey;
    if (
      e.defaultPrevented ||
      e.isComposing ||
      !(mod || /^F\d+$/.test(e.key)) ||
      ['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)
    )
      return;
    if (e.ctrlKey && !e.shiftKey && !e.altKey && 'acvxyz'.includes(e.key.toLowerCase())) return;
    if (!(e.altKey && e.key === 'F4')) e.preventDefault();
    post({
      type: 'key',
      key: { key: e.key, code: e.code, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey, altKey: e.altKey, metaKey: e.metaKey },
    });
  });
  post({ type: 'hello' });
})();
