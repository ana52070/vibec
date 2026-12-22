// 第三方插件：每个都关在自己的沙盒框架里，碰不到界面和后台。它想做什么要发消息来问，
// 这里按用户同意过的权限决定给不给。插件那一侧的写法见 docs/插件开发.md。
import { _, lang } from '../i18n.js';
import { api } from '../api.js';
import { app, go } from '../app.js';
import { canvas } from '../canvas.js';
import { dock } from '../dock.js';
import { commandOf } from '../keys.js';
import { openSide } from '../panel.js';
import { addTheme, onPref, themeNow } from '../prefs.js';
import { seeOnCanvas } from '../stage.js';
import { copy, h, icon, toast } from '../ui.js';
import { newTerminal, running } from './builtin.js';
import { addCommand, addPanel } from './registry.js';

const BASE = 'http://vibec-plugin.localhost/',
  frames = new Map(),
  loaded = new Map(); // 框架窗口 → 插件；插件 → 收尾函数
export let plugins = [];

const clean = p => {
  if (typeof p !== 'string' || !p || p.includes('..') || /^([a-z]:|[/\\])/i.test(p) || /^\.(git|vibec)(\/|$)/i.test(p))
    throw Error(`Not a project path: ${p}`);
  return p.replace(/\\/g, '/');
};
const root = () => {
  if (!app.root) throw Error('No project is open');
  return app.root;
};
const terminals = new Map(),
  unfocus = () => {
    if (document.activeElement?.tagName === 'IFRAME') document.activeElement.blur();
  };
// 名字: [要的权限, 怎么做]。没列在这里的一律不给
const CALLS = {
  'ui.toast': ['', (me, text, opt) => toast(`${me.name}：${String(text).slice(0, 300)}`, { bad: !!opt?.bad })],
  'ui.openPanel': ['', (me, id) => showPanel(`${me.id}/${id}`)],
  'ui.openFile': [
    '',
    (me, path, line) => {
      path = clean(path);
      if (!app.files.includes(path)) throw Error(`No such file: ${path}`);
      unfocus();
      go({ type: 'file', path, line: +line || undefined });
    },
  ],
  'ui.openFunction': [
    '',
    (me, id) => {
      if (!app.graph?.functions.some(f => f.id === id)) throw Error(`No such function: ${id}`);
      unfocus();
      seeOnCanvas(id);
    },
  ],
  'project.info': [
    'project.read',
    () =>
      app.project && { name: app.project.name, root: app.root, branch: app.project.branch, isGit: app.project.is_git },
  ],
  'project.files': ['project.read', () => [...app.files]],
  'project.read': [
    'project.read',
    async (me, path) => {
      const f = await api.read({ root: root(), path: clean(path) });
      return { text: f.text, hash: f.hash, encoding: f.encoding };
    },
  ],
  'project.write': [
    'project.write',
    (me, path, text, hash) =>
      api.save({ root: root(), path: clean(path), text: String(text), hash: String(hash || '') }),
  ],
  'project.create': ['project.write', (me, path) => api.make({ root: root(), path: clean(path), dir: false })],
  'git.status': ['git.read', () => app.changed.filter(c => !c.vibec)],
  'git.log': [
    'git.read',
    (me, n = 50) =>
      app.nodes
        .slice(0, Math.min(500, +n || 50))
        .map(x => ({ hash: x.hash, title: x.title, author: x.author, at: x.at, refs: x.refs })),
  ],
  'git.diff': [
    'git.read',
    (me, path, base, head) => api.diff({ root: root(), path: clean(path), base: base || null, head: head || null }),
  ],
  'canvas.get': ['canvas.read', () => JSON.parse(JSON.stringify(app.graph || { functions: [] }))],
  'canvas.selection': ['canvas.read', () => canvas.pickedNow || null],
  'issues.list': ['issues.read', () => JSON.parse(JSON.stringify(app.issues))],
  'terminal.open': [
    'terminal',
    async (me, opt = {}) => {
      const t = await newTerminal({
        title: opt.title || me.name,
        tag: me.name,
        program: opt.program,
        args: (opt.args || []).map(String),
        cwd: opt.cwd ? `${root()}/${clean(opt.cwd)}` : undefined,
      });
      terminals.set(t.pane.id, me.id);
      return t.pane.id;
    },
  ],
  'terminal.send': [
    'terminal',
    async (me, id, text) => {
      if (terminals.get(id) !== me.id) throw Error('Not your terminal');
      (await running()).find(t => t.pane.id === id)?.send(String(text));
    },
  ],
  'clipboard.write': ['clipboard.write', (me, text) => copy(String(text))],
  'settings.all': ['', me => api.plugin_settings_get({ id: me.id })],
  'storage.get': ['', (me, key) => api.plugin_storage_get({ id: me.id, key: String(key) })],
  'storage.set': [
    '',
    (me, key, value) => api.plugin_storage_set({ id: me.id, key: String(key), value: value ?? null }),
  ],
};
const allowed = (me, need) => !need || me.permissions.includes(need);

const look = () => {
  const css = getComputedStyle(document.body),
    vars = {};
  for (const k of [
    'ink',
    'accent',
    'accent-bg',
    'sheet',
    'line',
    'wash',
    'press',
    'rim',
    'muted',
    'faint',
    'red',
    'green',
    'amber',
    'blue',
    'purple',
    'ui',
    'code',
    'r',
  ])
    vars['--' + k] = css.getPropertyValue('--' + k).trim();
  return vars;
};
const tell = (win, msg) => win.postMessage({ vibec: 1, ...msg }, '*'); // 沙盒没有来源可写，只能是 *；收的人是我们自己开的框架
addEventListener('message', async e => {
  const me = frames.get(e.source),
    m = e.data;
  if (!me || m?.vibec !== 1) return; // 只认自己开的框架，不看它自称是谁
  if (m.type === 'hello')
    return tell(e.source, {
      type: 'ready',
      id: me.id,
      version: me.version,
      lang,
      theme: themeNow(),
      vars: look(),
      settings: await api.plugin_settings_get({ id: me.id }).catch(() => ({})),
    });
  if (m.type === 'key') {
    const k = new KeyboardEvent('keydown', { ...m.key, bubbles: true, cancelable: true });
    if (document.activeElement?.contentWindow === e.source && commandOf(k)) document.activeElement.dispatchEvent(k);
    return;
  } // 只有焦点真在它里面、又确实是快捷键才转
  if (m.type !== 'call') return;
  const call = Object.hasOwn(CALLS, m.name) && CALLS[m.name],
    args = Array.isArray(m.args) ? m.args : [];
  try {
    if (!call) throw Error(`Unknown call: ${m.name}`);
    if (!allowed(me, call[0])) throw Error(`Permission "${call[0]}" is not granted`);
    tell(e.source, { type: 'result', n: m.n, value: await call[1](me, ...args) });
  } catch (err) {
    tell(e.source, { type: 'result', n: m.n, error: err.message });
  }
});
// 告诉插件发生了什么；没权限的收不到相关的事
export function emit(name, value, need = '') {
  for (const [win, me] of frames) if (allowed(me, need)) tell(win, { type: 'event', name, value });
}
onPref(k => {
  if (['theme', 'accent', 'uiFont', 'codeFont'].includes(k)) emit('theme', { theme: themeNow(), vars: look() });
});

function frame(me, page, cls) {
  const f = h('iframe' + cls, { title: me.name, src: BASE + me.id + '/' + page, referrerPolicy: 'no-referrer' });
  f.setAttribute('sandbox', 'allow-scripts');
  return [
    f,
    () => {
      frames.delete(f.contentWindow);
      f.remove();
    },
  ];
}
const attach = (f, me) => frames.set(f.contentWindow, me);

function showPanel(id) {
  const p = bottoms.get(id);
  p ? p() : openSide('x:' + id, true);
}
const bottoms = new Map();

function start(p) {
  const m = p.manifest,
    c = m.contributes || {},
    ends = [],
    me = { id: p.id, name: m.name, version: m.version, permissions: m.permissions || [] },
    img = m.icon ? pic(p) : 'plug';
  if (m.main) {
    const [f, end] = frame(me, '__main__', '.hiddenframe');
    document.body.append(f);
    attach(f, me);
    ends.push(end);
  }
  for (const x of c.panels || []) {
    const id = `${p.id}/${x.id}`,
      mount = box => {
        const [f, end] = frame(me, x.page, '.pluginframe');
        box.append(f);
        attach(f, me);
        return end;
      };
    if (x.where === 'bottom') {
      const open = () => {
        if (dock.has(id)) return dock.show(id);
        const el = h('div.plugpane');
        let end = null;
        dock.add({
          id,
          title: x.title,
          icon: img,
          el,
          close() {
            end?.();
          },
        });
        end = mount(el);
      };
      bottoms.set(id, open);
      ends.push(addCommand({ id: `open:${id}`, title: _`打开 ${x.title}`, plugin: p.id, run: open }), () => {
        bottoms.delete(id);
        dock.close(id);
      });
    } else
      ends.push(
        addPanel({ id, where: 'side', title: x.title, icon: img, mount }),
        addCommand({ id: `open:${id}`, title: _`打开 ${x.title}`, plugin: p.id, run: () => showPanel(id) }),
      );
  }
  for (const x of c.commands || [])
    ends.push(
      addCommand({
        id: `${p.id}/${x.id}`,
        title: `${m.name}: ${x.title}`,
        key: x.key,
        plugin: p.id,
        run: () => {
          for (const [win, who] of frames) if (who.id === p.id) tell(win, { type: 'event', name: 'command:' + x.id });
        },
      }),
    );
  for (const x of c.themes || []) ends.push(addTheme(`${p.id}/${x.id}`, { name: x.title, from: m.name, ...x }));
  loaded.set(p.id, () => ends.reverse().forEach(f => f?.()));
}
export const pic = p => h('img.plugicon', { src: `${BASE}${p.id}/${p.manifest.icon}`, alt: '', draggable: false });
export const plugIcon = i => (typeof i === 'string' ? icon(i) : i.cloneNode(true));

// 重新读一遍插件目录：停掉的收走，新开的装上
export async function loadPlugins() {
  try {
    plugins = await api.plugins();
  } catch (e) {
    plugins = [];
    toast(e.message, { bad: true });
  }
  for (const end of loaded.values()) end();
  loaded.clear();
  for (const p of plugins)
    if (p.enabled && !p.problem)
      try {
        start(p);
      } catch (e) {
        p.problem = e.message;
      }
  return plugins;
}
export function tellPlugin(id, name, value) {
  for (const [win, me] of frames) if (me.id === id) tell(win, { type: 'event', name, value });
}
