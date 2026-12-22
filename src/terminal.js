// 真终端：每个标签一个进程，画面交给 xterm.js。第一次打开终端时才加载这个文件。
import { _ } from './i18n.js';
import { Channel } from '@tauri-apps/api/core';
import { FitAddon } from '@xterm/addon-fit';
import { SearchAddon } from '@xterm/addon-search';
import { Unicode11Addon } from '@xterm/addon-unicode11';
import { WebLinksAddon } from '@xterm/addon-web-links';
import { WebglAddon } from '@xterm/addon-webgl';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { api } from './api.js';
import { app, attempt, go } from './app.js';
import { dock } from './dock.js';
import { commandOf } from './keys.js';
import { onPref, pref, themeNow } from './prefs.js';
import { baseName, copy, h, icon, iconButton, toast } from './ui.js';

const LIGHT = {
  background: '#ffffff',
  foreground: '#2b2522',
  cursor: '#2b2522',
  cursorAccent: '#ffffff',
  selectionBackground: '#cfe0ff',
  black: '#2b2522',
  red: '#c0332b',
  green: '#1a7f37',
  yellow: '#946200',
  blue: '#1f5fd0',
  magenta: '#8a3fc0',
  cyan: '#0f7480',
  white: '#8d837b',
  brightBlack: '#6f655e',
  brightRed: '#d1453b',
  brightGreen: '#2b9348',
  brightYellow: '#a87400',
  brightBlue: '#3b7bea',
  brightMagenta: '#a05cd6',
  brightCyan: '#1b8d9a',
  brightWhite: '#544b45',
};
const DARK = {
  background: '#18181b',
  foreground: '#e8e6e1',
  cursor: '#e8e6e1',
  cursorAccent: '#18181b',
  selectionBackground: '#3d4b66',
  black: '#2a2a2f',
  red: '#f0776c',
  green: '#7fc796',
  yellow: '#e2b469',
  blue: '#7fa9f5',
  magenta: '#c79bea',
  cyan: '#6cc5cf',
  white: '#cfccc4',
  brightBlack: '#8a8892',
  brightRed: '#ff958b',
  brightGreen: '#9ddcb0',
  brightYellow: '#f2ca86',
  brightBlue: '#a0c0ff',
  brightMagenta: '#dbb6f7',
  brightCyan: '#8fdbe4',
  brightWhite: '#ffffff',
};
const isDark = () => (pref('termTheme') === 'auto' ? themeNow() === 'dark' : pref('termTheme') === 'dark');
const family = () =>
  (pref('codeFont') ? `"${pref('codeFont')}",` : '') + '"Cascadia Mono",Consolas,"Microsoft YaHei",monospace';
const look = () => ({
  theme: isDark() ? DARK : LIGHT,
  fontSize: pref('termSize'),
  fontFamily: family(),
  scrollback: pref('termLines'),
});
const live = new Set();
onPref(k => {
  if (['theme', 'termTheme', 'termSize', 'termLines', 'codeFont'].includes(k))
    for (const t of live) {
      Object.assign(t.term.options, look());
      t.el.classList.toggle('dark', isDark());
      t.fit();
    }
});

export const running = () => [...live].filter(t => !t.pane.done);
let serial = 0;

// 打开一个终端标签。start(cols, rows, onData, onExit) 真正起进程，返回它的编号
export function openPane({ title, ic = 'terminal', tag = '', hint = '', start, again }) {
  const el = h('div.term' + (isDark() ? '.dark' : '')),
    term = new Terminal({
      ...look(),
      allowProposedApi: true,
      cursorBlink: true,
      drawBoldTextInBrightColors: false,
      minimumContrastRatio: 4.5,
      rightClickSelectsWord: false,
      macOptionIsMeta: true,
    });
  const fitter = new FitAddon(),
    finder = new SearchAddon();
  term.loadAddon(fitter);
  term.loadAddon(finder);
  term.loadAddon(new Unicode11Addon());
  term.unicode.activeVersion = '11';
  term.loadAddon(
    new WebLinksAddon((e, url) => {
      if (e.ctrlKey || e.metaKey) attempt(() => api.open_url({ url }));
      else toast(_`按住 Ctrl 再点，用浏览器打开`);
    }),
  );
  let id = null,
    dead = false,
    early = '';
  const pane = {
    id: 'term' + ++serial,
    title,
    icon: ic,
    tag,
    hint,
    el,
    focus: () => term.focus(),
    menu: tabMenu,
    async close() {
      dead = true;
      if (id != null) api.term_kill({ id }).catch(() => {});
      live.delete(me);
      requestAnimationFrame(() => term.dispose());
    },
  };
  const fit = () => {
    if (el.offsetWidth > 40 && el.offsetHeight > 20 && !el.hidden)
      try {
        fitter.fit();
      } catch (e) {
        /* 正在关 */
      }
  };
  const me = {
    pane,
    term,
    el,
    fit,
    send,
    get id() {
      return id;
    },
  };
  async function send(text) {
    if (id == null) early += text;
    else await api.term_write({ id, data: text });
  }

  async function run() {
    pane.done = false;
    dead = false;
    const data = new Channel(),
      exit = new Channel();
    data.onmessage = b => {
      const bytes = new Uint8Array(b);
      if (dead) return;
      term.write(bytes, () => {
        if (id != null) api.term_ack({ id, bytes: bytes.length }).catch(() => {});
      });
    };
    exit.onmessage = code => {
      id = null;
      if (dead) return;
      pane.done = true;
      term.write(
        `\r\n\x1b[2m${code ? _`程序结束了，退出码 ${code}。` : _`程序结束了。`}${_`按回车重新开始。`}\x1b[0m\r\n`,
      );
      dock.draw();
    };
    try {
      id = await start(term.cols, term.rows, data, exit);
      if (dead) return api.term_kill({ id });
      if (early) {
        const t = early;
        early = '';
        await send(t);
      }
    } catch (e) {
      pane.done = true;
      term.write(`\x1b[31m${e.message.replace(/\n/g, '\r\n')}\x1b[0m\r\n${_`按回车重试。`}\r\n`);
    }
    dock.draw();
  }
  term.onData(d => {
    if (pane.done) {
      if (d === '\r') {
        term.write('\r\n');
        run();
      }
      return;
    }
    send(d);
  });
  term.onBinary(d => send(d));
  term.onResize(({ cols, rows }) => {
    if (id != null) api.term_resize({ id, cols, rows }).catch(() => {});
  });
  term.onTitleChange(t => {
    const name = t.trim();
    if (!name || ic !== 'terminal') return;
    pane.hint = name;
    dock.draw();
  });

  // 剪贴板和快捷键：有选中时 Ctrl+C 是复制，没有就照常中断程序
  const paste = async () => {
    try {
      const t = await navigator.clipboard.readText();
      if (t) term.paste(t);
    } catch (e) {
      toast(_`读不到剪贴板，按 Ctrl+V 粘贴`, { bad: true });
    }
  };
  const copyIt = () => {
    const t = term.getSelection();
    if (!t) return false;
    copy(t);
    term.clearSelection();
    return true;
  };
  term.attachCustomKeyEventHandler(e => {
    if (e.type !== 'keydown') return true;
    const ctrl = e.ctrlKey && !e.altKey,
      k = e.key.toLowerCase();
    if (ctrl && k === 'c' && (e.shiftKey || term.hasSelection())) {
      copyIt();
      e.preventDefault();
      return false;
    }
    if (ctrl && k === 'v') {
      e.preventDefault();
      paste();
      return false;
    }
    if (ctrl && !e.shiftKey && k === 'f') {
      e.preventDefault();
      openFind();
      return false;
    }
    return !(commandOf(e) && belongsToApp(e));
  });
  el.addEventListener('contextmenu', e => {
    e.preventDefault();
    e.stopPropagation();
    if (!copyIt()) paste();
  });

  // 输出里的 src/main.cpp:12 点一下跳到编辑器
  term.registerLinkProvider({
    provideLinks(y, done) {
      const line = term.buffer.active.getLine(y - 1)?.translateToString(true) || '',
        out = [];
      for (const m of line.matchAll(
        /([\w.\-/\\:\u4e00-\u9fff]*[\w\-\u4e00-\u9fff]\.[A-Za-z][\w+]{0,7})(?:[:(](\d+))?/g,
      )) {
        const path = inProject(m[1]);
        if (!path || (!m[2] && !m[1].includes('/') && !m[1].includes('\\'))) continue;
        out.push({
          text: m[0],
          range: { start: { x: m.index + 1, y }, end: { x: m.index + m[0].length, y } },
          activate: () => go({ type: 'file', path, line: +m[2] || undefined }),
        });
      }
      done(out.length ? out : undefined);
    },
  });

  const input = h('input', {
      type: 'text',
      placeholder: _`在终端里找`,
      'aria-label': _`在终端里找`,
      oninput: () => finder.findNext(input.value, { incremental: true }),
      onkeydown: e => {
        if (e.key === 'Enter') e.shiftKey ? finder.findPrevious(input.value) : finder.findNext(input.value);
        if (e.key === 'Escape') {
          bar.hidden = true;
          finder.clearDecorations();
          term.focus();
        }
        e.stopPropagation();
      },
    }),
    bar = h(
      'div.tfind',
      { hidden: true },
      icon('search'),
      input,
      iconButton('up', _`上一个`, () => finder.findPrevious(input.value)),
      iconButton('down', _`下一个`, () => finder.findNext(input.value)),
      iconButton('close', _`关闭`, () => {
        bar.hidden = true;
        term.focus();
      }),
    );
  const openFind = () => {
    bar.hidden = false;
    const t = term.getSelection();
    if (t && !t.includes('\n')) input.value = t;
    input.focus();
    input.select();
  };
  function tabMenu() {
    return [
      { icon: 'search', text: _`在终端里找`, right: 'Ctrl+F', run: openFind },
      {
        icon: 'tidy',
        text: _`清屏`,
        run: () => {
          term.clear();
          term.focus();
        },
      },
      again && { icon: 'plus', text: _`再开一个一样的`, run: again },
      { sep: true },
      { icon: 'close', text: _`关闭`, run: () => dock.close(pane.id) },
      {
        text: _`关闭其他`,
        off: dock.list.length < 2,
        run: async () => {
          for (const p of [...dock.list]) if (p.id !== pane.id) await dock.close(p.id);
        },
      },
    ];
  }

  const screen = h('div.xt');
  el.append(screen, bar);
  live.add(me);
  dock.add(pane);
  requestAnimationFrame(() => {
    // 面板先排好版，才量得出能放几行几列
    term.open(screen);
    try {
      const gl = new WebglAddon();
      gl.onContextLoss(() => gl.dispose());
      term.loadAddon(gl);
    } catch (e) {
      /* 没有显卡加速就用普通画法 */
    }
    fit();
    run();
    term.focus();
    let wait = 0;
    new ResizeObserver(() => {
      clearTimeout(wait);
      wait = setTimeout(fit, 60);
    }).observe(screen);
  });
  return me;
}
// 终端里按 Ctrl+字母 多半是给里面程序的；只有这些还归客户端
const belongsToApp = e => /^F\d+$/.test(e.key) || e.shiftKey || e.altKey || !/^[a-z]$/i.test(e.key);

function inProject(text) {
  let p = text.replace(/\\/g, '/');
  const root = app.root.replace(/\\/g, '/') + '/';
  if (p.toLowerCase().startsWith(root.toLowerCase())) p = p.slice(root.length);
  p = p.replace(/^\.\//, '');
  if (app.files.includes(p)) return p;
  const hit = app.files.filter(f => f.endsWith('/' + p));
  return hit.length === 1 ? hit[0] : null;
}

export const openShell = ({ shell, cwd = app.root, title, ic, tag, program, args = [], env = [] } = {}) =>
  openPane({
    title: title || shell?.name || _`终端`,
    ic,
    tag: tag ?? (cwd && cwd !== app.root ? baseName(cwd.replace(/\\/g, '/')) : ''),
    hint: cwd,
    start: (cols, rows, onData, onExit) =>
      api.term_open({
        opts: {
          program: program || shell?.path || null,
          args: program ? args : shell?.args || [],
          cwd,
          cols,
          rows,
          env,
        },
        onData,
        onExit,
      }),
    again: () => openShell({ shell, cwd, title, ic, tag, program, args, env }),
  });
export const openSsh = (target, title) =>
  openPane({
    title,
    ic: 'server',
    tag: 'SSH',
    hint: 'ssh ' + title,
    start: (cols, rows, onData, onExit) => api.ssh_open({ target, cols, rows, onData, onExit }),
    again: () => openSsh(target, title),
  });
