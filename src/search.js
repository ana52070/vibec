// Ctrl+P：文件、函数、画布上的步骤、需求和 PR 一起搜。: 跳到行，@ 本文件的函数，# 整个项目的函数和类。
import { _ } from './i18n.js';
import { STATE, app, go } from './app.js';
import { canvas, walk } from './canvas.js';
import { seat } from './chat/room.js';
import { agentName, chats, titleOfChat } from './chat/store.js';
import { editor } from './editor.js';
import { fileIcon } from './icons.js';
import { KIND_NAME } from './suggest.js';
import { loadSymbols, symbols } from './symbols.js';
import { combo } from './keys.js';
import { $, baseName, dirName, h, hub, icon } from './ui.js';

const LETTER = {
  fn: 'fn',
  method: 'fn',
  class: 'stack',
  struct: 'stack',
  enum: 'outline',
  const: 'dot',
  var: 'dot',
  type: 'code',
};
const place = (s, sub) => ({
  ic: LETTER[s.kind] || 'code',
  text: s.owner ? `${s.owner}::${s.name}` : s.name,
  sub,
  run: () => go({ type: 'file', path: s.path, line: s.line }),
});
const MODES = {
  '>': {
    hint: () => _`运行一条命令`,
    all: () =>
      hub.commands().map(c => ({ ic: c.icon || 'bolt', text: c.name, sub: combo(c.id) || c.from || '', run: c.run })),
    empty: _`没有这样的命令`,
  },
  ':': {
    hint: () => _`跳到第几行，共 ${editor.info?.lines ?? 0} 行`,
    list: q => {
      const n = parseInt(q, 10);
      return n > 0 && editor.info
        ? [
            {
              ic: 'next',
              text: _`第 ${Math.min(n, editor.info.lines)} 行`,
              sub: editor.path,
              run: () => requestAnimationFrame(() => editor.goLine(n)),
            },
          ]
        : [];
    },
    empty: _`输入行号`,
  },
  '@': {
    hint: () => _`${baseName(editor.path)} 里的函数和类`,
    all: () =>
      symbols()
        .filter(s => s.path === editor.path && s.kind !== 'var')
        .sort((a, b) => a.line - b.line)
        .map(s => place(s, _`${KIND_NAME[s.kind]} · 第 ${s.line} 行`)),
    empty: _`这个文件里没有找到函数或类`,
  },
  '#': {
    hint: () => _`按名字找函数、类、常量`,
    all: () =>
      symbols()
        .filter(s => s.def || (s.kind !== 'method' && s.kind !== 'fn'))
        .map(s => place(s, `${s.path}:${s.line}`)),
    empty: _`没有找到`,
  },
};
function everything() {
  const out = [];
  if (!app.project) return out;
  if (app.issues.length)
    out.push({ ic: 'issue', text: _`全部需求`, sub: _`列表、进度和状态`, run: () => go({ type: 'issues' }) });
  app.issues.forEach(i => {
    out.push({ ic: 'issue', text: i.title, sub: _`需求 #${i.id}`, run: () => go({ type: 'issue', id: i.id }) });
    i.prs.forEach(
      p =>
        p.status !== 'doing' &&
        out.push({
          ic: 'pr',
          text: p.desc.title,
          sub: `#${i.id} · PR ${p.n} · ${STATE[p.status]}`,
          run: () => go({ type: 'pr', id: i.id, n: p.n }),
        }),
    );
  });
  chats.list.forEach(c =>
    out.push({ ic: 'chat', text: titleOfChat(c), sub: _`对话 · ${agentName(c.agent)}`, run: () => seat.open(c.id) }),
  );
  const see = (q, fn) => () => {
    go({ type: 'code', view: 'canvas' });
    canvas.pick(q);
    canvas.focus(fn, q.type === 'step' ? q.id : null);
  };
  (app.graph?.functions || []).forEach(f => {
    out.push({ ic: 'fn', text: f.title, sub: f.file, run: see({ type: 'fn', id: f.id }, f.id) });
    walk(f.steps, l =>
      l.forEach(s => out.push({ ic: 'canvas', text: s.t, sub: f.title, run: see({ type: 'step', id: s.id }, f.id) })),
    );
  });
  app.files.forEach(f =>
    out.push({ ic: 'file', path: f, text: baseName(f), sub: dirName(f), run: () => go({ type: 'file', path: f }) }),
  );
  return out;
}
export function search(lead = '') {
  if ($('#search') || (!app.project && lead !== '>')) return;
  if (typeof lead !== 'string') lead = '';
  if ((lead === ':' || lead === '@') && !editor.path) lead = '';
  const base = everything();
  let hit = [],
    at = 0;
  const close = () => {
      d.close();
      d.remove();
    },
    use = x => {
      close();
      x.run();
    },
    list = h('div.hits', { role: 'listbox' }),
    foot = h('footer');
  const show = () => {
    const mode = MODES[input.value[0]],
      q = (mode ? input.value.slice(1) : input.value).trim().toLowerCase(),
      all = mode ? (mode.list ? mode.list(q) : mode.all()) : base,
      score = x => {
        const t = x.text.toLowerCase(),
          k = t.indexOf(q);
        return k === 0 ? 0 : k > 0 ? 1 + k / 100 : x.sub.toLowerCase().includes(q) ? 3 : 9;
      };
    hit = (
      q && !mode?.list
        ? all
            .map(x => [score(x), x])
            .filter(([s]) => s < 9)
            .sort((a, b) => a[0] - b[0] || a[1].text.length - b[1].text.length)
            .map(x => x[1])
        : all
    ).slice(0, 60);
    at = 0;
    list.dataset.none = mode ? mode.empty : _`没有找到`;
    paint();
    foot.replaceChildren(
      ...(mode
        ? [h('span', null, mode.hint())]
        : [
            ['>', _`命令`],
            [':', _`跳到行`],
            ['@', _`本文件的函数`],
            ['#', _`所有函数和类`],
          ]
            .filter(([k]) => k === '>' || k === '#' || editor.path)
            .map(([k, t]) =>
              h(
                'button',
                {
                  tabIndex: -1,
                  onclick: () => {
                    input.value = k;
                    input.focus();
                    show();
                  },
                },
                h('kbd', null, k),
                t,
              ),
            )),
    );
  };
  const paint = () => {
    list.replaceChildren(
      ...hit.map((x, k) =>
        h(
          'button' + (k === at ? '.on' : ''),
          {
            role: 'option',
            'aria-selected': String(k === at),
            tabIndex: -1,
            onclick: () => use(x),
            onpointermove: () => {
              if (at !== k) {
                at = k;
                paint();
              }
            },
          },
          x.path ? fileIcon(x.path) : icon(x.ic),
          h('b', null, x.text),
          h('small', null, x.sub),
        ),
      ),
      ...(hit.length ? [] : [h('p', null, list.dataset.none)]),
    );
    list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  };
  const input = h('input', {
    value: lead,
    placeholder: _`搜文件、函数、步骤、需求`,
    'aria-label': _`搜索`,
    spellcheck: false,
    oninput: show,
    onkeydown: e => {
      const n = hit.length;
      if (e.key === 'ArrowDown') at = (at + 1) % n;
      else if (e.key === 'ArrowUp') at = (at - 1 + n) % n;
      else if (e.key === 'Enter' && !e.isComposing && hit[at]) {
        e.preventDefault();
        return use(hit[at]);
      } else return;
      e.preventDefault();
      if (n) paint();
    },
  });
  const d = h(
    'dialog',
    {
      id: 'search',
      oncancel: e => {
        e.preventDefault();
        close();
      },
      onclick: e => e.target === d && close(),
    },
    h('label', null, icon('search'), input, h('kbd', null, 'Esc')),
    list,
    foot,
  );
  document.body.append(d);
  d.showModal();
  show();
  app.project && loadSymbols().then(() => d.isConnected && MODES[input.value[0]] && show());
}
