// 打开的文件：一个文件一个标签。单击进来的是预览（斜体），下一个文件会替换它；双击或改了内容就固定。
import { _ } from './i18n.js';
import { api } from './api.js';
import { app, attempt, go } from './app.js';
import { editor } from './editor.js';
import { copyPath, revealInTree } from './files.js';
import { fileIcon } from './icons.js';
import { combo, hint } from './keys.js';
import { menu } from './nav.js';
import { $, $$, ask, baseName, dirName, enter, h, icon, play, store } from './ui.js';

let list = [],
  root = null; // [{path, keep}]
const at = p => list.findIndex(t => t.path === p),
  save = () => store.set('tabs:' + root, list);
function sync() {
  if (root !== app.root) {
    root = app.root;
    list = store.get('tabs:' + root) || [];
  }
  list = list.filter(t => app.files.includes(t.path) || editor.dirty(t.path));
}
export const lastTab = () => {
  sync();
  return at(editor.path) >= 0 ? editor.path : list.at(-1)?.path || '';
};

export function openTab(path) {
  sync();
  if (at(path) >= 0) return;
  const old = list.findIndex(t => !t.keep && !editor.dirty(t.path)),
    k = at(editor.path);
  if (old >= 0) list[old] = { path, keep: false };
  else list.splice(k < 0 ? list.length : k + 1, 0, { path, keep: false });
  save();
}
export function keepTab(path) {
  const t = list[at(path)];
  if (t && !t.keep) {
    t.keep = true;
    save();
    if (app.where.type === 'file') drawTabs();
  }
}
export async function closeTabs(paths) {
  for (const p of paths) {
    const k = at(p);
    if (k < 0) continue;
    if (editor.dirty(p)) {
      const a = await ask(_`还没保存`, _`${baseName(p)} 有没保存的修改。`, _`保存并关闭`, _`取消`, _`不保存`);
      if (!a) return;
      if (a === true && !(await editor.save(p))) return;
    }
    const now = at(p);
    gone.push(p);
    editor.drop(p);
    list.splice(now, 1);
    save();
    if (app.where.type === 'file' && app.where.path === p)
      go({ type: 'file', path: (list[now] || list[now - 1])?.path || '' }, { replace: true });
  }
  if (app.where.type === 'file') drawTabs();
}
// 重新打开刚关的；文件没了就往前找
const gone = [];
export function reopenTab() {
  while (gone.length) {
    const p = gone.pop();
    if (app.files.includes(p) && at(p) < 0) {
      go({ type: 'file', path: p });
      return keepTab(p);
    }
  }
}
// 文件删了：标签直接去掉，不再问要不要保存
export function dropTabs(hit) {
  sync();
  const cur = app.where.type === 'file' && hit(app.where.path || ''),
    k = at(app.where.path);
  list.filter(t => hit(t.path)).forEach(t => editor.drop(t.path));
  list = list.filter(t => !hit(t.path));
  save();
  if (cur) go({ type: 'file', path: (list[k] || list.at(-1))?.path || '' }, { replace: true });
  else if (app.where.type === 'file') drawTabs();
}
export function moveTabs(to) {
  sync();
  list = list.map(t => ({ ...t, path: to(t.path) }));
  save();
}
export const cycle = d => {
  sync();
  const k = at(app.where.path);
  if (list.length > 1) go({ type: 'file', path: list[(k + d + list.length) % list.length].path });
};

let last = { path: '', t: 0 },
  seen = '';
export function drawTabs() {
  sync();
  const bar = $('#bar'),
    old = $('.strip', bar),
    was = new Map(old ? $$('.tab', old).map(t => [t.dataset.path, t.getBoundingClientRect().left]) : []),
    scroll = old ? old.scrollLeft : 0,
    cur = app.where.path,
    twin = p => list.filter(t => baseName(t.path) === baseName(p)).length > 1;
  const strip = h(
    'div.strip',
    {
      role: 'tablist',
      'aria-label': _`打开的文件`,
      onwheel: e => {
        if (e.deltaY) strip.scrollLeft += e.deltaY;
      },
    },
    list.map(({ path: p, keep }) => {
      const dirty = editor.dirty(p);
      return h(
        'div.tab' + (p === cur ? '.on' : '') + (keep || dirty ? '' : '.soft') + (dirty ? '.dirty' : ''),
        {
          'data-path': p,
          role: 'tab',
          tabIndex: 0,
          title: p,
          'aria-selected': String(p === cur),
          onpointerdown: grab,
          onkeydown: e => {
            if (e.key === 'Enter') go({ type: 'file', path: p });
          },
          onauxclick: e => {
            if (e.button === 1) {
              e.preventDefault();
              closeTabs([p]);
            }
          },
          oncontextmenu: e => {
            e.preventDefault();
            e.stopPropagation();
            const all = list.map(t => t.path),
              k = at(p);
            menu(
              e,
              [
                { icon: 'close', text: _`关闭`, right: combo('close'), run: () => closeTabs([p]) },
                all.length > 1 && { text: _`关闭其他`, run: () => closeTabs(all.filter(x => x !== p)) },
                k < all.length - 1 && { text: _`关闭右边的`, run: () => closeTabs(all.slice(k + 1)) },
                all.some(x => !editor.dirty(x)) && {
                  text: _`关闭保存过的`,
                  run: () => closeTabs(all.filter(x => !editor.dirty(x))),
                },
                { text: _`全部关闭`, run: () => closeTabs(all) },
                !keep && { text: _`固定`, run: () => keepTab(p) },
                { sep: true },
                { icon: 'copy', text: _`复制路径`, run: copyPath(p, true) },
                { text: _`复制相对路径`, run: copyPath(p) },
                { sep: true },
                { icon: 'aim', text: _`在文件树里找到它`, run: () => revealInTree(p) },
                {
                  icon: 'folder',
                  text: _`在资源管理器里显示`,
                  run: () => attempt(() => api.reveal({ root, path: p })),
                },
              ].filter(Boolean),
            );
          },
        },
        fileIcon(p),
        h('span', null, baseName(p)),
        twin(p) && h('small', null, baseName(dirName(p)) || _`根目录`),
        h(
          'button.x',
          {
            title: dirty ? _`没保存。点一下关闭` : hint(_`关闭`, 'close'),
            'aria-label': _`关闭 ` + baseName(p),
            onclick: e => {
              e.stopPropagation();
              closeTabs([p]);
            },
          },
          icon('close'),
          dirty && icon('dot'),
        ),
      );
    }),
  );
  bar.className = 'strips';
  bar.replaceChildren(strip);
  strip.scrollLeft = scroll;
  const on = $('.on', strip);
  if (on && seen !== cur) on.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  seen = cur;
  if (old)
    $$('.tab', strip).forEach(t => {
      const x = was.get(t.dataset.path);
      if (x == null) enter(t, 0, 6);
      else {
        const d = x - t.getBoundingClientRect().left;
        if (Math.abs(d) > 1) play(t, { transform: `translateX(${d}px)` }, { transform: 'none' });
      }
    });
}
// 按下就切过去；拖动时和旁边的换位置
function grab(e) {
  if (e.button || e.target.closest('.x')) return;
  const p = e.currentTarget.dataset.path,
    twice = last.path === p && Date.now() - last.t < 450,
    x0 = e.clientX;
  last = { path: p, t: Date.now() };
  let on = false;
  if (p !== app.where.path) go({ type: 'file', path: p });
  if (twice) keepTab(p);
  const move = m => {
    if (!on && Math.abs(m.clientX - x0) < 6) return;
    on = true;
    const tabs = $$('#bar .tab'),
      k = at(p),
      to = tabs.findIndex((t, i) => {
        const r = t.getBoundingClientRect();
        return i < k ? m.clientX < r.left + r.width / 2 : i > k && m.clientX > r.left + r.width / 2;
      });
    tabs[k]?.classList.add('held');
    if (to >= 0 && k >= 0) {
      list.splice(to, 0, list.splice(k, 1)[0]);
      list[to].keep = true;
      save();
      drawTabs();
      $$('#bar .tab')[to].classList.add('held');
    }
  };
  const end = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', end);
    removeEventListener('pointercancel', end);
    $$('.tab.held').forEach(t => t.classList.remove('held'));
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
}
