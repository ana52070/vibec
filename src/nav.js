// 顶栏和左侧栏：四个视角（Git / 画布 / 文件 / AI）来回切。
import { _ } from './i18n.js';
import { open as pickFolder } from '@tauri-apps/plugin-dialog';
import { app, attempt, canMove, go, goView, mine, move, openProject, viewOf } from './app.js';
import { canvas, second } from './canvas.js';
import { newTalk, talks } from './chat/list.js';
import { aiMark } from './chat/panel.js';
import { filesSide } from './files.js';
import { issuesList } from './issues.js';
import { toggleAside } from './panel.js';
import { onPref, setPref, themeNow } from './prefs.js';
import { combo, hint } from './keys.js';
import { search } from './search.js';
import { openSettings, settingsOpen } from './settings.js';
import { prIcon } from './states.js';
import { dock } from './dock.js';
import { toggleTerminal } from './plugins/builtin.js';
import { isOn, onRegistry } from './plugins/registry.js';
import { $, enter, fold, h, icon, iconButton, leave, reshape, slide, store } from './ui.js';

export const chooseFolder = () =>
  attempt(async () => {
    const p = await pickFolder({ directory: true, title: _`打开项目文件夹` });
    if (p) await openProject(p);
  });
const VIEWS = [
  ['git', 'Git', 'git'],
  ['canvas', _`画布`, 'canvas'],
  ['files', _`文件`, 'files'],
  ['ai', 'AI', 'chat'],
];

export const toggleNav = () => {
  const off = !document.body.classList.contains('nonav');
  store.set('nonav', off);
  reshape(() => document.body.classList.toggle('nonav', off));
  drawTop();
  drawSeg();
  drawThreads();
  if (off) enter($('#seg2'), -14);
};

export function drawTop() {
  const p = app.project,
    dark = themeNow() === 'dark',
    slim = document.body.classList.contains('nonav');
  $('#left').replaceChildren(
    ...(p
      ? [
          iconButton('sidebar', hint(slim ? _`展开左侧栏` : _`收起左侧栏`, 'nav'), toggleNav),
          iconButton('search', hint(_`搜索`, 'search'), () => search()),
          h('span.grow'),
          iconButton('back', hint(_`后退`, 'back'), () => move(-1), { disabled: !canMove(-1) }),
          iconButton('next', hint(_`前进`, 'next'), () => move(1), { disabled: !canMove(1) }),
        ]
      : []),
  );
  $('#right').replaceChildren(
    iconButton('theme', dark ? _`换成浅色` : _`换成黑框`, () => setPref('theme', dark ? 'light' : 'dark')),
    iconButton('gear', hint(_`设置`, 'settings'), () => openSettings(), { 'aria-pressed': String(settingsOpen()) }),
    p && isOn('terminal')
      ? iconButton('terminal', hint(_`终端`, 'terminal'), toggleTerminal, { 'aria-pressed': String(dock.open) })
      : '',
    p
      ? iconButton('aside', hint(_`右侧面板`, 'aside'), () => toggleAside(), {
          'aria-pressed': String(!document.body.classList.contains('closed')),
        })
      : '',
  );
  $('#project').hidden = !p;
  $('#branch').hidden = !p || !p.is_git;
  if (!p) return;
  $('#project').replaceChildren(p.name, icon('down'));
  $('#project').title = p.root;
  $('#project').onclick = e =>
    menu(e.currentTarget, [
      ...(store.get('recent') || [])
        .filter(r => r.root !== app.root)
        .map(r => ({ text: r.name, sub: r.root, run: () => attempt(() => openProject(r.root)) })),
      { text: _`打开别的文件夹…`, run: chooseFolder },
    ]);
  $('#branch').replaceChildren(icon('git'), p.branch || _`没有分支`);
  $('#branch').title = _`看 Git 树`;
  $('#branch').onclick = () => go({ type: 'git' });
}
// 下拉菜单：上下键选，Esc 关。第一项写 {find: '提示'} 就多一个查找框，选项多的时候用
export function menu(from, items) {
  const old = $('#menu');
  if (old) {
    old.close();
    if (old.from === from) return;
  }
  const box = h(
    'div',
    { id: 'menu', role: 'menu' },
    items.filter(Boolean).map(x =>
      x.find
        ? h('input', { type: 'text', placeholder: x.find, 'aria-label': x.find, oninput: e => sift(e.target.value) })
        : x.sep
          ? h('hr')
          : x.head
            ? h('header', null, x.head)
            : x.note // 只是说明，点不了
              ? h('div.mnote', null, h('b', null, x.note), x.sub && h('small', null, x.sub))
              : h(
                  'button' + (x.on ? '.on' : '') + (x.bad ? '.bad' : ''),
                  {
                    role: 'menuitem',
                    disabled: !!x.off,
                    onclick: () => {
                      box.close();
                      x.run();
                    },
                  },
                  x.icon && icon(x.icon),
                  x.node && h('i.node.' + x.node),
                  h(
                    'span',
                    null,
                    h('b', x.font && { style: `font-family:"${x.font}"` }, x.text),
                    x.sub && h('small', null, x.sub),
                  ),
                  x.right && h('em', null, x.right),
                ),
    ),
  );
  const spot =
    from instanceof Event ? from : from.x != null && !from.nodeType ? { clientX: from.x, clientY: from.y } : null;
  if (spot) from = spot.target?.closest?.('button,.tab') || document.activeElement || document.body;
  const sift = q => {
    q = q.trim().toLowerCase();
    let head = null,
      n = 0;
    for (const e of box.children) {
      if (e.tagName === 'HEADER') {
        if (head) head.hidden = !n;
        head = e;
        n = 0;
      } else if (e.tagName === 'BUTTON') {
        e.hidden = !!q && !e.textContent.toLowerCase().includes(q);
        if (!e.hidden) n++;
      }
    }
    if (head) head.hidden = !n;
  };
  const away = e => {
    if (!box.contains(e.target) && (spot || !from.contains(e.target))) box.close();
  };
  box.from = spot || from;
  box.close = () => {
    box.removeAttribute('id');
    box.classList.add('menu');
    leave(box, -4);
    removeEventListener('pointerdown', away, true);
  };
  box.onkeydown = e => {
    const all = [...box.querySelectorAll('button:enabled:not([hidden])')],
      k = all.indexOf(document.activeElement);
    if (e.key === 'Enter' && k < 0 && !e.isComposing) {
      e.preventDefault();
      return all[0]?.click();
    }
    if (e.key === 'Escape') {
      e.stopPropagation();
      box.close();
      from.focus();
    }
    if (e.key === 'ArrowDown') all[(k + 1) % all.length]?.focus();
    if (e.key === 'ArrowUp') all[(k - 1 + all.length) % all.length]?.focus();
    if (/^Arrow(Up|Down)$/.test(e.key)) e.preventDefault();
  };
  document.body.append(box);
  box.className = 'menu' + (spot && !items.some(x => x && x.sub && x.icon === 'fn') ? ' small' : '');
  const r = spot ? { left: spot.clientX, bottom: spot.clientY - 4 } : from.getBoundingClientRect();
  box.style.left = Math.min(r.left, innerWidth - box.offsetWidth - 10) + 'px';
  // 下面放不下就开在上面，不盖住按钮自己
  const low = !spot && r.bottom + 6 + box.offsetHeight > innerHeight - 10 && r.top - 16 > box.offsetHeight;
  box.style.top =
    (low ? r.top - 6 - box.offsetHeight : Math.min(r.bottom + 6, innerHeight - box.offsetHeight - 10)) + 'px';
  enter(box, 0, low ? 6 : -6, 150);
  addEventListener('pointerdown', away, true);
  (box.querySelector('input') || box.querySelector('button.on') || box.querySelector('button'))?.focus();
}
// 画布 ▾：直接挑要看哪张图
function canvasMenu(from) {
  const w = app.where,
    live = app.issues.filter(i => i.status === 'open');
  menu(from, [
    {
      icon: 'canvas',
      text: _`现在的代码`,
      sub: app.graph?.functions.length ? _`${app.graph.functions.length} 个函数` : _`还没有画布`,
      on: w.type === 'code',
      run: () => go({ type: 'code', view: 'canvas' }),
    },
    ...live.flatMap(i => [
      { head: `#${i.id}  ${i.title}` },
      {
        icon: 'pen',
        text: _`我画的图`,
        on: w.type === 'issue' && w.id === i.id && w.tab === 'drawn',
        run: () => go({ type: 'issue', id: i.id, tab: 'drawn', view: 'canvas' }),
      },
      ...i.prs
        .filter(p => p.status !== 'doing')
        .map(p => ({
          node: p.status,
          text: p.desc.title,
          right: prIcon(p),
          on: w.type === 'pr' && w.id === i.id && w.n === p.n && w.tab === 'canvas',
          run: () => go({ type: 'pr', id: i.id, n: p.n, tab: 'canvas', view: 'canvas' }),
        })),
    ]),
  ]);
}

// ---------- 左栏：四个视角各有各的按钮和内容 ----------
let lastView = '',
  lastRoot = '';
const scrolls = {};
export function drawSeg() {
  const view = viewOf(),
    n = mine().length,
    ai = aiMark(),
    slim = document.body.classList.contains('nonav');
  $('#seg2').hidden = !slim || !app.project;
  for (const box of [$('#seg'), $('#seg2')]) {
    box.replaceChildren(
      ...(app.project ? VIEWS : []).map(([k, t, ic], i) => {
        const on = k === view,
          b = h(
            'button' + (on ? '.on' : ''),
            {
              role: 'tab',
              'aria-selected': String(on),
              title: hint(t, k),
              onclick: () => (on && k === 'canvas' ? canvasMenu(b) : goView(k)),
            },
            icon(ic),
            h('span', null, t),
            k === 'canvas' && on && icon('down'),
            k === 'canvas' && !on && n > 0 && h('i.dot', { title: _`${n} 个需求等你处理` }),
            k === 'ai' && !on && ai && h('i.dot', { 'data-m': ai[0], title: ai[1] }),
          );
        return b;
      }),
    );
    if (!box.hidden) slide(box, box.id);
  }
}
const LEAD = {
  git: () => [
    'commit',
    _`提交改动`,
    app.changed.filter(c => !c.vibec).length || null,
    () => go({ type: 'commit' }),
    app.where.type === 'commit',
  ],
  canvas: () => [
    'write',
    _`新需求`,
    combo('new').replace(/\+/g, ' '),
    () => go({ type: 'new' }),
    app.where.type === 'new',
  ],
  files: () => ['search', _`查找文件`, combo('search').replace(/\+/g, ' '), () => search(), false],
  ai: () => [
    'write',
    _`新对话`,
    combo('newChat').replace(/\+/g, ' '),
    newTalk,
    app.where.type === 'chat' && !app.where.id,
  ],
};
export function drawNav() {
  const side = $('#side'),
    lead = $('#lead'),
    git = app.project?.is_git,
    view = viewOf();
  drawSeg();
  lead.hidden = !app.project || (!git && view !== 'ai');
  if (!app.project) return side.replaceChildren();
  const [ic, text, right, run, on] = LEAD[view]();
  lead.className = on ? 'cur' : '';
  lead.onclick = run;
  lead.replaceChildren(
    icon(ic),
    h('span.t', null, text),
    right != null && h(typeof right === 'number' ? 'b' : 'kbd', null, String(right)),
  );
  if (lastRoot === app.root) scrolls[lastView] = side.scrollTop;
  else for (const k in scrolls) delete scrolls[k];
  const kids = (
    view === 'files'
      ? [filesSide()]
      : view === 'ai'
        ? [talks()]
        : view === 'git'
          ? [treeItem(), issuesList(), branches()]
          : [
              h(
                'div.block',
                null,
                item(
                  app.where.type === 'code',
                  { onclick: () => go({ type: 'code' }) },
                  icon('canvas'),
                  h('span.t', null, _`现在的代码`),
                ),
              ),
              git && issuesList(),
              h('div', { id: 'threads' }),
            ]
  ).filter(Boolean);
  if (!(kids.length === 1 && side.childNodes.length === 1 && side.firstChild === kids[0]))
    side.replaceChildren(...kids);
  side.scrollTop = scrolls[view] || 0;
  drawThreads();
  if (lastView && lastView !== view && lastRoot === app.root) {
    const k = VIEWS.findIndex(v => v[0] === view) > VIEWS.findIndex(v => v[0] === lastView) ? 1 : -1;
    enter(side, 18 * k, 0, 240);
    enter(lead, 18 * k, 0, 240);
  }
  lastView = view;
  lastRoot = app.root;
}
export const item = (cur, props, ...kids) =>
  h('button.item' + (cur ? '.cur' : ''), { 'aria-current': cur ? 'page' : null, ...props }, ...kids);
export const block = (title, count, ...kids) =>
  h(
    'div.block',
    null,
    fold('nav:' + title, [h('b', null, title), count ? h('span', null, String(count)) : null], ...kids),
  );

// Git
const treeItem = () =>
  h(
    'div.block',
    null,
    item(
      app.where.type === 'git' && !app.where.hash,
      { onclick: () => go({ type: 'git' }) },
      icon('git'),
      h('span.t', null, _`整棵树`),
    ),
  );
function branches() {
  const list = app.nodes
    .flatMap(n =>
      n.refs.filter(r => r.kind !== 'tag' && !r.name.startsWith('vibec/')).map(r => ({ ...r, hash: n.hash, at: n.at })),
    )
    .sort((a, b) => b.current - a.current || (a.kind === 'remote') - (b.kind === 'remote') || b.at - a.at);
  return (
    list.length > 0 &&
    block(
      _`分支`,
      list.length,
      list.map(r =>
        item(
          app.where.type === 'git' && app.where.hash === r.hash,
          { title: r.name, onclick: () => go({ type: 'git', hash: r.hash }) },
          icon('git'),
          h('span.t', null, r.name),
          h('small', null, r.current ? _`当前` : r.kind === 'remote' ? _`远程` : ''),
        ),
      ),
    )
  );
}
// 线程：点一个，画布移过去、别的变淡，下面列出它的函数；再点一次取消
let shape = '';
export function drawThreads() {
  const box = $('#threads'),
    list = $('#stage').dataset.show === 'canvas' && canvas.graph ? canvas.threads : [],
    sole = list.find(t => t.on);
  // 左右对照时另一块跟着；左栏收着时，画布角上留一条，知道现在只看着谁
  if ($('#stage').classList.contains('two') && second.graph) {
    const t = second.threads.find(t => t.on)?.name,
      to = second.threads.some(t => t.name === sole?.name) ? sole.name : null;
    if ((t || null) !== to) second.showThread(to);
  }
  $('#only')?.remove();
  if (sole && document.body.classList.contains('nonav'))
    $('#views').append(
      h(
        'div',
        { id: 'only', style: `--f:${sole.color[0]};--s:${sole.color[1]}` },
        _`只看 ` + sole.name,
        iconButton('close', _`看全部线程`, () => canvas.showThread(null)),
      ),
    );
  if (!box) {
    shape = '';
    return;
  }
  if (!list.length) {
    shape = '';
    return box.replaceChildren();
  }
  const key = JSON.stringify(list.map(t => [t.name, t.color, t.fns]));
  if (key !== shape || !box.firstChild) {
    shape = key;
    const flip = name => canvas.showThread(canvas.threads.find(t => t.name === name)?.on ? null : name);
    box.replaceChildren(
      block(
        _`线程`,
        list.length,
        list.map(t =>
          h(
            'div.th',
            { 'data-name': t.name, style: `--f:${t.color[0]};--s:${t.color[1]}` },
            item(
              false,
              { title: _`只看这个线程`, onclick: () => flip(t.name) },
              h('i.sw'),
              h('span.t', null, t.name),
              h('small', null, _`${t.fns.length} 个函数`),
            ),
            h(
              'div.wrap.shut',
              { inert: true },
              h(
                'div',
                null,
                t.fns.map(f =>
                  item(
                    false,
                    {
                      title: f.title,
                      onclick: () => {
                        canvas.pick({ type: 'fn', id: f.id });
                        canvas.focus(f.id);
                      },
                    },
                    h('span.t', null, f.title),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
  list.forEach(t => {
    const d = [...box.querySelectorAll('.th')].find(d => d.dataset.name === t.name);
    if (!d) return;
    d.classList.toggle('on', t.on);
    d.querySelector('.item').setAttribute('aria-pressed', String(t.on));
    const w = d.querySelector('.wrap');
    w.classList.toggle('shut', !t.on);
    w.inert = !t.on;
  });
}
canvas.hooks.threads = drawThreads;
onRegistry(() => drawTop());
onPref(k => {
  if (['theme', 'zoom'].includes(k)) {
    drawTop();
    drawSeg();
  }
});
