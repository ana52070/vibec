import { getCurrentWindow } from '@tauri-apps/api/window';
import { api } from './api.js';
import { app, draw, go, goView, move, openProject, tick } from './app.js';
import { editor } from './editor.js';
import { findUses, openFind } from './find.js';
import { inSide, openSide, toggleAside } from './panel.js';
import { uncover } from './outside.js';
import { forward, toStop } from './pr.js';
import { apply, setPref, themeNow, zoomBy } from './prefs.js';
import { search } from './search.js';
import { closeSettings, openSettings, settingsOpen } from './settings.js';
import { seeOnCanvas } from './stage.js';
import { closeTabs, cycle, reopenTab } from './tabs.js';
import { dock } from './dock.js';
import { _, lang } from './i18n.js';
import { COMMANDS, commandOf } from './keys.js';
import { chooseFolder, drawTop, menu, toggleNav } from './nav.js';
import { findTools, newTerminal, running, startBuiltin, toggleTerminal } from './plugins/builtin.js';
import { commandRun, isOn } from './plugins/registry.js';
import { emit, loadPlugins } from './plugins/sandbox.js';
import { closeTab, cycleTab, home, projectChanged, startChat, visible, whereChanged } from './chat/panel.js';
import { working } from './chat/store.js';
import { watch } from './update.js';
import { $, ask, clamp, hub, iconButton, reshape, store, toast } from './ui.js';

Object.assign(hub, {
  redraw: () => app.project && draw(),
  arrived: whereChanged,
  menu,
  search,
  uses: findUses,
  see: seeOnCanvas,
  docked: drawTop,
  commands,
});
startBuiltin();
startChat();
apply();
document.body.classList.toggle('nonav', !!store.get('nonav'));
document.body.classList.toggle('closed', !!store.get('closed'));
$('#panel').inert = !!store.get('closed');
const win = getCurrentWindow();
$('#win').append(
  iconButton('min', _`最小化`, () => win.minimize()),
  iconButton('max', _`最大化`, () => win.toggleMaximize()),
  iconButton('close', _`关闭`, () => win.close()),
);
win.onCloseRequested(async e => {
  const n = editor.unsaved,
    terms = dock.list.some(p => p.id.startsWith('term') && !p.done),
    talks = working().length;
  if (!n.length && !terms && !talks) return;
  e.preventDefault();
  if (talks && !(await ask(_`关掉 Vibec？`, _`还有 ${talks} 个 AI 对话正在干活，会被停下。`, _`关掉`))) return;
  if (terms) {
    const k = (await running()).length;
    if (k && !(await ask(_`关掉 Vibec？`, _`还有 ${k} 个终端开着，里面的程序会被结束。`, _`关掉`))) return;
  }
  if (!n.length) return win.destroy();
  const a = await ask(_`还有没保存的文件`, n.join('、'), _`保存并关闭`, _`取消`, _`不保存`);
  if (a === _`不保存` || (a && (await editor.saveAll()))) win.destroy();
});

// 拖中缝调宽度，双击放大。右栏放着对话时要宽些，整页对话时只放资料要窄些，所以各记一份
const split = $('#split');
const WIDTH = { '': ['side', 'panel'], chat: ['side-chat', 'side-chat'], info: ['side-ai', 'side-ai'] }; // [样式里的名字, 存的名字]
const width = (name, v) => v && document.body.style.setProperty('--' + name, v + 'px');
for (const [name, key] of Object.values(WIDTH)) width(name, store.get(key));
// 以前就拖得比现在的默认还宽的，对话也照那个宽度
if (!store.get('side-chat') && store.get('panel') > clamp(innerWidth * 0.38, 480, 720))
  width('side-chat', store.get('panel'));
split.onpointerdown = e => {
  split.setPointerCapture(e.pointerId);
  document.body.classList.remove('wide');
  split.onpointermove = m => {
    const [name, key] = WIDTH[document.body.dataset.side || ''],
      left = document.body.classList.contains('nonav') ? 384 : 640, // 和 style.css 的 --room 一致
      v = clamp(innerWidth - m.clientX - 8, 340, Math.max(340, innerWidth - left));
    width(name, v);
    store.set(key, v);
  };
};
split.onpointerup = split.onpointercancel = () => (split.onpointermove = null);
split.ondblclick = () => reshape(() => document.body.classList.toggle('wide'));

const openedChat = () => inSide('x:chat');
const inFile = (fn, talk) => () =>
  app.where.type === 'chat' ? app.where.id && talk?.() : app.where.type === 'file' && app.where.path && fn();
const write = () => $('#page .cbox textarea')?.focus();
// 每条命令做什么。按键在 keys.js，设置里能改
const RUN = {
    search: () => search(),
    symbol: () => search('#'),
    find: () => {
      const t = $('#editor')?.contains(document.activeElement) ? editor.picked : '';
      openFind(t && !t.includes('\n') ? { text: t } : {});
    },
    back: () => move(-1),
    next: () => move(1),
    git: () => goView('git'),
    canvas: () => goView('canvas'),
    files: () => goView('files'),
    ai: () => goView('ai'),
    new: () => app.project.is_git && go({ type: 'new' }),
    save: () => editor.save(),
    saveAll: () => editor.saveAll(),
    palette: () => search('>'),
    terminal: toggleTerminal,
    newTerminal: () => newTerminal(),
    close: inFile(() => closeTabs([app.where.path]), closeTab),
    reopen: reopenTab,
    tab: inFile(
      () => cycle(1),
      () => cycleTab(1),
    ),
    untab: inFile(
      () => cycle(-1),
      () => cycleTab(-1),
    ),
    nav: toggleNav,
    aside: () => toggleAside(),
    chat: () =>
      app.where.type === 'chat' ? write() : visible() && openedChat() ? toggleAside(false) : openSide('x:chat', true),
    newChat: home,
  },
  ANY = {
    palette: () => search('>'),
    zoomIn: () => zoomBy(1),
    zoomOut: () => zoomBy(-1),
    zoom0: () => zoomBy(0),
    settings: () => openSettings(),
  }; // 没打开项目也能用
const ICONS = {
  search: 'search',
  symbol: 'code',
  find: 'findall',
  back: 'back',
  next: 'next',
  git: 'git',
  canvas: 'canvas',
  files: 'files',
  ai: 'chat',
  new: 'pen',
  terminal: 'terminal',
  newTerminal: 'terminal',
  settings: 'gear',
  nav: 'sidebar',
  aside: 'aside',
  chat: 'chat',
  newChat: 'chat',
  close: 'close',
  zoomIn: 'plus',
  zoomOut: 'min',
};
// 命令面板里能搜到的：所有带快捷键的，加上几个没有快捷键的
function commands() {
  const more = [
    ['openFolder', _`打开项目文件夹`, 'folder', chooseFolder],
    ['theme', _`切换浅色和黑框`, 'theme', () => setPref('theme', themeNow() === 'dark' ? 'light' : 'dark')],
    ['agents', _`管理 Agent`, 'robot', () => openSettings('agents')],
    ['plugins', _`管理插件`, 'plug', () => openSettings('plugins')],
    ['keys', _`改快捷键`, 'keys', () => openSettings('keys')],
  ].map(([id, name, icon, run]) => ({ id: 'x:' + id, name, icon, run }));
  return [
    ...COMMANDS.filter(
      c => c.id !== 'palette' && (app.project || ANY[c.id]) && (isOn('terminal') || !/erminal$/.test(c.id)),
    ).map(c => ({
      ...c,
      icon: ICONS[c.id] || (c.plugin ? 'plug' : 'bolt'),
      run: ANY[c.id] || RUN[c.id] || commandRun(c.id),
    })),
    ...more,
  ];
}
addEventListener('keydown', e => {
  if (
    e.isComposing ||
    (e.target.closest?.('.xterm') && /^[a-z]$/i.test(e.key) && e.ctrlKey && !e.shiftKey && !e.altKey)
  )
    return;
  const modal = document.querySelector('dialog[open]'),
    id = commandOf(e),
    k = e.key.toLowerCase(),
    plain = !e.ctrlKey && !e.metaKey && !e.altKey,
    typing = e.target.closest?.('input,textarea,[contenteditable],dialog');
  if (id && ANY[id]) {
    e.preventDefault();
    if (!modal) ANY[id]();
    return;
  }
  if (id) {
    const done = e.defaultPrevented;
    e.preventDefault();
    if (done && id === 'save') return;
    if (app.project && !modal) {
      closeSettings();
      (RUN[id] || commandRun(id))?.();
    }
    return;
  }
  if (
    !modal &&
    !settingsOpen() &&
    app.where.type === 'file' &&
    editor.path &&
    (e.ctrlKey || e.metaKey) &&
    !e.altKey &&
    !e.defaultPrevented
  ) {
    if (k === 'g' && !e.shiftKey) {
      e.preventDefault();
      return search(':');
    }
    if (k === 'o' && e.shiftKey) {
      e.preventDefault();
      return search('@');
    }
  }
  if (((e.ctrlKey || e.metaKey) && k === 'r') || k === 'f5') return e.preventDefault();
  if (k === 'escape' && !modal && !$('#menu') && settingsOpen()) {
    e.preventDefault();
    return closeSettings();
  }
  if (k === 'escape' && !typing && !$('#menu') && uncover()) return e.preventDefault();
  if (
    typing ||
    !plain ||
    settingsOpen() ||
    app.where.type !== 'pr' ||
    app.where.tab !== 'canvas' ||
    !app.pr?.stops?.length
  )
    return;
  const n = app.pr.stops.length;
  if (k === 'enter' && !e.target.closest('button,.step')) {
    e.preventDefault();
    forward();
  }
  if (k === 'arrowright') toStop((app.pr.i + 1) % n);
  if (k === 'arrowleft') toStop((app.pr.i - 1 + n) % n);
});
addEventListener('mouseup', e => {
  if (e.button === 3 || e.button === 4) {
    e.preventDefault();
    move(e.button === 3 ? -1 : 1);
  }
});
addEventListener('contextmenu', e => {
  if (!e.target.closest('input,textarea,pre,.src')) e.preventDefault();
});
addEventListener(
  'wheel',
  e => {
    if (e.ctrlKey && !e.target.closest('.view')) e.preventDefault();
  },
  { passive: false },
);
let rootNow = '';
let told = ''; // 告诉插件：换了项目、换了正在看的文件、画布或需求变了
hub.changed = () => {
  const w = app.where,
    now = {
      project: [app.root, app.project?.branch],
      file: w.type === 'file' ? w.path : '',
      canvas: app.graph,
      issues: app.issues,
      git: app.changed,
    },
    old = told || {};
  told = now;
  if (app.root !== rootNow) {
    rootNow = app.root;
    projectChanged();
  }
  const need = {
    project: 'project.read',
    file: 'project.read',
    canvas: 'canvas.read',
    issues: 'issues.read',
    git: 'git.read',
  };
  for (const k in now)
    if (k === 'project' ? String(old[k]) !== String(now[k]) : old[k] !== now[k])
      emit(k, k === 'file' ? now.file || null : null, need[k]);
};
addEventListener('focus', () => tick());
setInterval(() => tick(), 2000);

// 界面自己出的错记进日志，用户反馈问题时能附上
const log = text => api.log_error({ text: String(text) }).catch(() => {});
addEventListener('error', e => log(`${e.message} @ ${e.filename}:${e.lineno}:${e.colno}\n${e.error?.stack || ''}`));
addEventListener('unhandledrejection', e => log(`unhandled: ${e.reason?.stack || e.reason}`));

document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
for (const [q, text] of [
  ['#seg', _`切换视角`],
  ['#seg2', _`切换视角`],
  ['#nav', _`左侧栏`],
  ['#split', _`拖动调整右栏宽度，双击放大`],
  ['#rail', _`右侧面板`],
])
  $(q).setAttribute('aria-label', text);
await api.set_lang({ code: lang }).catch(() => {});
app.vbc = await api.vbc();
const last = store.get('recent')?.[0];
draw();
if (last)
  try {
    await openProject(last.root);
  } catch (e) {
    toast(e.message, { bad: true });
  }
document.body.classList.add('ready');
loadPlugins();
findTools();
watch();
const page = store.get('settings:open');
if (page) {
  store.set('settings:open', null);
  openSettings(page);
}
