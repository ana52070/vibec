// 左栏的文件树：展开、右键、改名、新建、拖动搬家。只在文件列表变了才重建，平时只挪选中的那一行。
import { _ } from './i18n.js';
import { terminalAt } from './plugins/builtin.js';
import { isOn } from './plugins/registry.js';
import { api } from './api.js';
import { app, attempt, go, renamed, tick } from './app.js';
import { editor } from './editor.js';
import { closeFind, findPanel, finding, openFind } from './find.js';
import { fileIcon, folderIcon } from './icons.js';
import { hint } from './keys.js';
import { menu } from './nav.js';
import { dropTabs, keepTab } from './tabs.js';
import { ask, baseName, copy, dirName, h, icon, iconButton, store, toast } from './ui.js';

const LETTER = {
    new: ['U', _`还没进 Git 的新文件`],
    mod: ['M', _`改过，还没提交`],
    del: ['D', _`删掉了`],
    ren: ['R', _`改名了`],
  },
  by = new Intl.Collator('zh', { numeric: true, sensitivity: 'base' }).compare;
let built = {},
  dirs = new Map(),
  rows = new Map(),
  last = { path: '', at: 0 },
  clip = null,
  naming = false,
  empties = [];

const model = files => {
  const top = { dirs: new Map(), files: [] },
    dig = names =>
      names.reduce((d, n) => {
        if (!d.dirs.has(n)) d.dirs.set(n, { dirs: new Map(), files: [] });
        return d.dirs.get(n);
      }, top);
  for (const f of files) dig(f.split('/').slice(0, -1)).files.push(f);
  empties.forEach(d => dig(d.split('/')));
  return top;
};
const opened = () => new Set(store.get('open:' + app.root) || []),
  remember = () =>
    store.set(
      'open:' + app.root,
      [...dirs].filter(([, d]) => d.on).map(([k]) => k),
    );
export const copyPath = (p, full) => async () => {
  const t = full ? `${app.root}/${p}`.replace(/\//g, '\\') : p;
  await copy(t);
  toast(_`已复制 ` + t);
};
const call = (name, args) => api[name]({ root: app.root, ...args });

function fill(node, prefix, depth, seen) {
  const pad = `--d:${depth}`,
    out = [];
  for (const [n, d] of [...node.dirs].sort((a, b) => by(a[0], b[0]))) {
    let name = n,
      sub = d;
    while (!sub.files.length && sub.dirs.size === 1) {
      const [k, v] = [...sub.dirs][0];
      name += '/' + k;
      sub = v;
    } // 只套着一个文件夹的，连成一行
    const path = prefix + name,
      key = path + '/',
      inner = h('div'),
      wrap = h('div.wrap.shut', { inert: true }, inner),
      ic = h('span.fi', null, folderIcon(name)),
      b = h(
        'button.dir',
        {
          style: pad,
          title: path,
          'data-path': path,
          role: 'treeitem',
          'aria-expanded': 'false',
          onclick: () => moved || state.set(!state.on),
          onpointerdown: grab,
          oncontextmenu: e => {
            e.preventDefault();
            e.stopPropagation();
            menu(e, dirMenu(path));
          },
        },
        icon('right'),
        ic,
        h('span', null, name),
        built.touched.has(key) && h('i.dot', { title: _`里面有没提交的改动` }),
      );
    const state = {
      on: false,
      set(on, quiet) {
        if (on === state.on) return;
        state.on = on;
        if (on && !inner.childNodes.length) inner.append(...fill(sub, key, depth + 1, seen));
        b.setAttribute('aria-expanded', String(on));
        ic.replaceChildren(folderIcon(name, on));
        wrap.inert = !on;
        wrap.classList.toggle('shut', !on);
        if (!quiet) remember();
      },
      inner,
      depth,
    };
    dirs.set(key, state);
    wrap.style.setProperty('--d', depth);
    if (seen.has(key)) state.set(true, true);
    out.push(b, wrap);
  }
  for (const f of node.files.sort((a, b) => by(baseName(a), baseName(b)))) {
    const c = built.kind.get(f),
      b = h(
        'button.file' + (c ? '.g-' + c : '') + (clip?.cut && clip.path === f ? '.cutting' : ''),
        {
          style: pad,
          title: f,
          'data-path': f,
          role: 'treeitem',
          onclick: () => moved || click(f),
          onpointerdown: grab,
          oncontextmenu: e => {
            e.preventDefault();
            e.stopPropagation();
            menu(e, fileMenu(f));
          },
        },
        h('span.fi', null, fileIcon(f)),
        h('span', null, baseName(f)),
        c && h('em', { title: LETTER[c][1] }, LETTER[c][0]),
      );
    rows.set(f, b);
    out.push(b);
  }
  return out;
}

// ---------- 右键 ----------
const outer = p => [
  { icon: 'folder', text: _`在资源管理器里显示`, run: () => attempt(() => call('reveal', { path: p })) },
  {
    icon: 'terminal',
    text: _`在终端里打开`,
    run: () =>
      isOn('terminal')
        ? terminalAt(app.files.includes(p) ? dirName(p) : p)
        : attempt(() => call('terminal', { path: p })),
  },
];
const paths = p => [
  { icon: 'copy', text: _`复制路径`, run: copyPath(p, true) },
  { text: _`复制相对路径`, run: copyPath(p) },
];
const paste = d => ({
  icon: 'paste',
  text: _`粘贴`,
  right: 'Ctrl+V',
  off: !clip,
  sub: clip ? baseName(clip.path) : '',
  run: () => pasteInto(d),
});
const fresh = d => [
  { icon: 'newfile', text: _`新建文件`, run: () => create(d, false) },
  { icon: 'newdir', text: _`新建文件夹`, run: () => create(d, true) },
];
const fileMenu = f =>
  [
    {
      icon: 'file',
      text: _`固定打开`,
      run: () => {
        go({ type: 'file', path: f });
        keepTab(f);
      },
    },
    app.changed.some(c => c.path === f) && {
      icon: 'commit',
      text: _`看没提交的改动`,
      run: () => go({ type: 'commit', path: f }),
    },
    { sep: true },
    ...fresh(dirName(f)),
    { sep: true },
    { icon: 'cut', text: _`剪切`, right: 'Ctrl+X', run: () => take(f, true) },
    { icon: 'copy', text: _`复制`, right: 'Ctrl+C', run: () => take(f) },
    paste(dirName(f)),
    { sep: true },
    ...paths(f),
    { sep: true },
    ...outer(f),
    { sep: true },
    { icon: 'pen', text: _`重命名`, right: 'F2', run: () => rename(f) },
    { icon: 'trash', text: _`删除`, right: 'Delete', bad: true, run: () => remove(f) },
  ].filter(Boolean);
const dirMenu = d => [
  ...fresh(d),
  { sep: true },
  { icon: 'search', text: _`在这个文件夹里搜`, run: () => openFind({ include: d + '/' }) },
  { sep: true },
  { icon: 'cut', text: _`剪切`, right: 'Ctrl+X', run: () => take(d, true) },
  { icon: 'copy', text: _`复制`, right: 'Ctrl+C', run: () => take(d) },
  paste(d),
  { sep: true },
  ...paths(d),
  { sep: true },
  ...outer(d),
  { sep: true },
  { icon: 'pen', text: _`重命名`, right: 'F2', run: () => rename(d) },
  { icon: 'trash', text: _`删除`, right: 'Delete', bad: true, run: () => remove(d) },
];
const rootMenu = () => [
  ...fresh(''),
  { sep: true },
  paste(''),
  { sep: true },
  {
    icon: 'copy',
    text: _`复制项目路径`,
    run: async () => {
      await copy(app.root);
      toast(_`已复制 ` + app.root);
    },
  },
  ...outer(''),
];

// ---------- 动文件 ----------
async function sync() {
  try {
    empties = (await call('empty_dirs', {})) || [];
  } catch (e) {
    empties = [];
  }
  built.files = null;
  await tick(true);
}
function take(p, cut) {
  clip = { path: p, cut: !!cut };
  built.node?.querySelectorAll('.cutting').forEach(b => b.classList.remove('cutting'));
  if (cut) rowOf(p)?.classList.add('cutting');
}
const rowOf = p => [...built.node.querySelectorAll('.tree [data-path]')].find(b => b.dataset.path === p);
export async function moveTo(from, to) {
  // 改名和搬家是一回事：没保存的字、标签、前进后退都跟过去
  if (from === to) return true;
  return attempt(async () => {
    await call('rename', { from, to });
    renamed(from, to);
    const map = opened();
    store.set(
      'open:' + app.root,
      [...map].map(k => (k.startsWith(from + '/') ? to + k.slice(from.length) : k)),
    );
    await sync();
    return true;
  });
}
const intoDir = async (from, d) => {
  const to = (d ? d + '/' : '') + baseName(from);
  if (to === from) return;
  if ((d + '/').startsWith(from + '/')) return toast(_`不能放进它自己里面`);
  if (await moveTo(from, to)) {
    expand(d);
    toast(_`${baseName(from)} 搬到了 ${d || _`最外层`}`, { action: { label: _`撤销`, run: () => moveTo(to, from) } });
  }
};
async function pasteInto(d) {
  if (!clip) return;
  const { path, cut } = clip;
  if (cut) {
    clip = null;
    return intoDir(path, d);
  }
  await attempt(async () => {
    const p = await call('copy', { from: path, toDir: d });
    expand(d);
    await sync();
    if (app.files.includes(p)) go({ type: 'file', path: p });
  });
}
async function remove(p) {
  const inside = app.files.filter(f => f.startsWith(p + '/')).length,
    lost = editor.unsaved.filter(f => f === p || f.startsWith(p + '/'));
  if (
    !(await ask(
      _`删除 ${baseName(p)}？`,
      [
        inside > 0 && _`里面有 ${inside} 个文件。`,
        lost.length > 0 && _`${lost.length} 个文件还有没保存的修改。`,
        _`会放进回收站，可以找回来。`,
      ]
        .filter(Boolean)
        .join(''),
      _`删除`,
    ))
  )
    return;
  await attempt(async () => {
    await call('trash', { path: p });
    dropTabs(f => f === p || f.startsWith(p + '/'));
    await sync();
    toast(_`${baseName(p)} 已放进回收站`);
  });
}
const expand = d => {
  for (const [k, s] of [...dirs]) if (d && (d + '/').startsWith(k)) s.set(true);
  const seen = opened();
  if (d)
    d.split('/').reduce((p, n) => {
      seen.add(p + n + '/');
      return p + n + '/';
    }, '');
  store.set('open:' + app.root, [...seen]);
};
// 在树里直接打字起名
function typeName(before, value, icon0, depth, done) {
  naming = true;
  let over = false;
  const err = h('small'),
    box = h(
      'div.naming',
      { style: `--d:${depth}` },
      h('span.fi', null, icon0),
      h(
        'div',
        null,
        h('input', {
          type: 'text',
          value,
          spellcheck: false,
          'aria-label': _`名字`,
          oninput: () => (err.textContent = ''),
          onkeydown: e => {
            e.stopPropagation();
            if (e.key === 'Enter' && !e.isComposing) end(true);
            if (e.key === 'Escape') end(false);
          },
          onblur: () => end(true),
        }),
        err,
      ),
    ),
    input = box.querySelector('input');
  const end = async ok => {
    if (over) return;
    const v = input.value.trim();
    if (ok && v && v !== value && /[\\:*?"<>|]|^\/|\/$|\/\/|(^|\/)\.\.?(\/|$)/.test(v)) {
      err.textContent = _`名字里不能有 \\ : * ? " < > |`;
      if (document.activeElement !== input) {
        over = true;
        naming = false;
        box.remove();
        done(null);
      }
      return;
    }
    over = true;
    naming = false;
    box.remove();
    done(ok && v && v !== value ? v : null);
  };
  before(box);
  input.focus();
  const dot = value.lastIndexOf('.');
  input.setSelectionRange(0, dot > 0 ? dot : value.length);
  box.scrollIntoView({ block: 'nearest' });
}
function create(d, dir) {
  if (d) expand(d);
  const s = d ? dirs.get(d + '/') || [...dirs].find(([k]) => k.startsWith(d + '/'))?.[1] : null,
    box = s ? s.inner : built.node.querySelector('.tree');
  typeName(
    e => box.prepend(e),
    '',
    dir ? folderIcon('') : fileIcon(''),
    s ? s.depth + 1 : 0,
    v =>
      v &&
      attempt(async () => {
        const p = (d ? d + '/' : '') + v;
        await call('make', { path: p, dir });
        expand(dir ? p : dirName(p));
        await sync();
        if (!dir) {
          go({ type: 'file', path: p });
          keepTab(p);
        } else rowOf(p)?.focus();
      }),
  );
}
// 菜单开着的时候树可能刚重画过，所以现找这一行
function rename(p) {
  const b = rowOf(p);
  if (!b) return;
  const dir = b.matches('.dir'),
    depth = +b.style.getPropertyValue('--d');
  b.hidden = true;
  typeName(
    e => b.after(e),
    baseName(p),
    dir ? folderIcon(baseName(p)) : fileIcon(p),
    depth,
    async v => {
      b.hidden = false;
      b.focus();
      if (v) {
        const to = (dirName(p) ? dirName(p) + '/' : '') + v;
        if (await moveTo(p, to)) rowOf(to)?.focus();
      }
    },
  );
}

// 单击预览，双击固定
function click(f) {
  const twice = last.path === f && Date.now() - last.at < 450;
  last = { path: f, at: Date.now() };
  go({ type: 'file', path: f });
  if (twice) keepTab(f);
}
// 拖到别的文件夹上：停一会儿自动展开，松手就搬
let moved = false;
function grab(e) {
  if (e.button) return;
  const from = e.currentTarget.dataset.path,
    x0 = e.clientX,
    y0 = e.clientY,
    tree = built.node.querySelector('.tree');
  let ghost = null,
    goal = null,
    wait = 0;
  moved = false;
  const aim = m => {
    const el = document.elementFromPoint(m.clientX, m.clientY),
      b = el?.closest?.('.tree [data-path]'),
      d = b ? (b.matches('.dir') ? b.dataset.path : dirName(b.dataset.path)) : el?.closest?.('.explorer') ? '' : null;
    if (d === goal) return;
    goal = d;
    tree.querySelectorAll('.drop').forEach(x => x.classList.remove('drop'));
    tree.classList.toggle('drop-root', d === '');
    clearTimeout(wait);
    if (!d) return;
    rowOf(d)?.classList.add('drop');
    wait = setTimeout(() => dirs.get(d + '/')?.set(true), 650);
  };
  const move = m => {
    if (!ghost && Math.hypot(m.clientX - x0, m.clientY - y0) < 6) return;
    if (!ghost) {
      moved = true;
      ghost = h('div.fghost', null, fileIcon(from), baseName(from));
      document.body.append(ghost);
      document.body.classList.add('carrying');
    }
    ghost.style.transform = `translate(${m.clientX + 12}px,${m.clientY + 8}px)`;
    aim(m);
  };
  const end = m => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', end);
      removeEventListener('pointercancel', end);
      removeEventListener('keydown', esc, true);
      clearTimeout(wait);
      ghost?.remove();
      document.body.classList.remove('carrying');
      tree.classList.remove('drop-root');
      tree.querySelectorAll('.drop').forEach(x => x.classList.remove('drop'));
      if (ghost && m?.type === 'pointerup' && goal != null) intoDir(from, goal);
      setTimeout(() => (moved = false));
    },
    esc = k => {
      if (k.key === 'Escape') {
        k.stopPropagation();
        end();
      }
    };
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
  addEventListener('keydown', esc, true);
}

export function filesSide() {
  return finding() ? findPanel() : filesTree();
}
export function filesTree() {
  if (!naming && (built.files !== app.files || built.changed !== app.changed || built.root !== app.root)) {
    if (built.root !== app.root) {
      empties = [];
      clip = null;
    }
    const seen = opened(),
      focus = built.node?.contains(document.activeElement) && document.activeElement.dataset?.path;
    if (built.root === app.root) for (const [k, d] of dirs) if (d.on) seen.add(k);
    dirs = new Map();
    rows = new Map();
    built = {
      files: app.files,
      changed: app.changed,
      root: app.root,
      kind: new Map(app.changed.map(c => [c.path, c.kind])),
      touched: new Set(),
    };
    for (const c of app.changed)
      c.path
        .split('/')
        .slice(0, -1)
        .reduce((p, d) => {
          built.touched.add(p + d + '/');
          return p + d + '/';
        }, '');
    const tree = h(
      'div.tree',
      { role: 'tree', onkeydown: keys },
      app.files.length || empties.length
        ? fill(model(app.files), '', 0, seen)
        : h('p', null, _`这个文件夹里还没有文件`),
    );
    built.node = h(
      'div.explorer',
      {
        oncontextmenu: e => {
          e.preventDefault();
          menu(e, rootMenu());
        },
      },
      h(
        'header',
        null,
        h('span', { title: app.root }, app.project.name),
        iconButton('newfile', _`新建文件`, () => create(here(), false)),
        iconButton('newdir', _`新建文件夹`, () => create(here(), true)),
        iconButton('findall', hint(_`在所有文件里搜`, 'find'), () => openFind()),
        iconButton('aim', _`找到正在看的文件`, () => reveal(app.where.path, true)),
        iconButton('shrink', _`全部收起`, () => {
          dirs.forEach(d => d.set(false, true));
          remember();
        }),
      ),
      tree,
    );
    if (focus) requestAnimationFrame(() => rowOf(focus)?.focus());
  }
  requestAnimationFrame(() => reveal(app.where.path));
  return built.node;
}
// 新建在哪：选中的文件夹，或者正在看的文件旁边
const here = () => {
  const b = document.activeElement?.closest?.('.tree [data-path]');
  return b
    ? b.matches('.dir')
      ? b.dataset.path
      : dirName(b.dataset.path)
    : app.where.path
      ? dirName(app.where.path)
      : '';
};
let shown = '';
function reveal(path, force) {
  rows.forEach((b, f) => f === shown && b.classList.remove('cur'));
  if (!path) {
    shown = '';
    return;
  }
  const moved = path !== shown || force;
  shown = path;
  if (moved) for (let k; (k = [...dirs].find(([p, d]) => !d.on && path.startsWith(p)));) k[1].set(true, true);
  const b = rows.get(path);
  if (!b) return;
  b.classList.add('cur');
  if (moved) b.scrollIntoView({ block: 'nearest' });
}
export const revealInTree = p => {
  closeFind();
  go({ type: 'file', path: p });
  requestAnimationFrame(() => reveal(p, true));
};
function keys(e) {
  const at = document.activeElement,
    all = [...built.node.querySelectorAll('.tree button')].filter(b => !b.closest('.shut')),
    k = all.indexOf(at),
    dir = at.matches('.dir'),
    on = at.getAttribute('aria-expanded') === 'true',
    p = at.dataset.path,
    c = e.ctrlKey || e.metaKey;
  if (k < 0) return;
  if (c && !e.shiftKey && !e.altKey && 'xcv'.includes(e.key.toLowerCase())) {
    ({ x: () => take(p, true), c: () => take(p), v: () => pasteInto(dir ? p : dirName(p)) })[e.key.toLowerCase()]();
    return e.preventDefault();
  }
  if (c) return;
  if (e.key === 'F2') rename(p);
  else if (e.key === 'Delete') remove(p);
  else if (e.key === 'ArrowDown') all[k + 1]?.focus();
  else if (e.key === 'ArrowUp') all[k - 1]?.focus();
  else if (e.key === 'ArrowRight' && dir) on ? all[k + 1]?.focus() : at.click();
  else if (e.key === 'ArrowLeft') dir && on ? at.click() : at.closest('.wrap')?.previousElementSibling?.focus();
  else return;
  e.preventDefault();
}
