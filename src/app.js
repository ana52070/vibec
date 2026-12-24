// 全局状态、前进后退，和“现在在看什么”。左边选，中间看，右边读细节。
import { _ } from './i18n.js';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { api } from './api.js';
import { canvas } from './canvas.js';
import { chatOf, chats } from './chat/store.js';
import { editor } from './editor.js';
import { drawNav, drawTop } from './nav.js';
import { drawPanel, toggleAside } from './panel.js';
import { closeSettings } from './settings.js';
import { drawStage } from './stage.js';
import { pref } from './prefs.js';
import { touchSymbols } from './symbols.js';
import { lastTab, moveTabs } from './tabs.js';
import { $, ask, copy, enter, hub, store, toast } from './ui.js';

// where: code | new | git {hash} | commit {path} | file {path} | issues | issue {id, tab} | pr {id, n, tab} | chat {id}，都可以带 view：从哪个视角进来的
export const app = {
  root: '',
  project: null,
  vbc: '',
  graph: null,
  problems: [],
  issues: [],
  files: [],
  changed: [],
  nodes: [],
  more: false,
  where: { type: 'code' },
  pr: null,
  blank: false,
};
let stamp = {},
  ticket = 0,
  trail = [],
  spot = -1,
  depth = 400;
const visible = list => list.filter(f => !f.startsWith('.vibec/')),
  HOME = { git: 'git', commit: 'git', file: 'files', chat: 'ai' },
  same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

export const viewOf = (w = app.where) => w.view || HOME[w.type] || 'canvas';
export const issueOf = (w = app.where) => app.issues.find(i => i.id === w.id);
export const prOf = (w = app.where) => issueOf(w)?.prs.find(p => p.n === w.n);
export const attempt = async (fn, btn) => {
  if (btn) btn.disabled = true;
  try {
    return await fn();
  } catch (e) {
    toast(e.message, { bad: true });
  } finally {
    if (btn) btn.disabled = false;
  }
};
const valid = w =>
  w &&
  !(
    (w.type === 'pr' && !prOf(w)) ||
    (w.type === 'issue' && !issueOf(w)) ||
    (w.type === 'file' && w.path && !app.files.includes(w.path)) ||
    (w.type === 'chat' && w.id && chats.ready && !chatOf(w.id))
  );

export async function openProject(path) {
  const p = await api.open({ path });
  if (editor.unsaved.length && !(await ask(_`还有没保存的文件`, editor.unsaved.join('、'), _`不保存，直接切换`)))
    return;
  closeSettings();
  Object.assign(app, {
    root: p.root,
    project: p,
    graph: null,
    problems: [],
    issues: [],
    files: [],
    changed: [],
    nodes: [],
    pr: null,
    blank: false,
  });
  editor.reset();
  stamp = {};
  trail = [];
  spot = -1;
  depth = 400;
  store.set(
    'recent',
    [{ root: p.root, name: p.name }, ...(store.get('recent') || []).filter(r => r.root !== p.root)].slice(0, 8),
  );
  await load();
  const saved = store.get('where:' + p.root);
  go(valid(saved) ? saved : { type: 'code' }, { replace: true }); // 载入的这会儿用户可能已经打开了设置，别关掉
}
async function load() {
  const root = app.root,
    git = app.project.is_git;
  app.project = await api.open({ path: root });
  const got = await Promise.allSettled([
    api.canvas({ root }),
    git ? api.issues({ root }) : [],
    git ? api.list({ root }) : [],
    git ? api.status({ root }) : [],
    git ? api.graph({ root, n: depth }) : [],
    api.stamp({ root }),
  ]);
  if (root !== app.root) return;
  const [c, i, f, s, g, st] = got.map(r => (r.status === 'fulfilled' ? r.value : null)),
    bad = got.find(r => r.status === 'rejected');
  app.graph = c ? c.graph : { functions: [] };
  app.problems = c ? c.problems : [];
  setNodes(g || []);
  app.issues = i || [];
  app.files = visible(f || []);
  app.changed = s || [];
  stamp = st || {};
  if (bad) toast(bad.reason.message, { bad: true });
}
const setNodes = list => {
  app.nodes = list;
  app.more = list.length >= depth;
};
export const loadMore = () =>
  attempt(async () => {
    depth += 600;
    setNodes(await api.graph({ root: app.root, n: depth }));
    drawStage(true);
  });

// ---------- 去哪 ----------
export function go(where, { replace } = {}) {
  if (['issues', 'issue', 'pr'].includes(where.type) && !where.view && viewOf() === 'git')
    where = { ...where, view: 'git' };
  const w = { ...where };
  if (w.view === (HOME[w.type] || 'canvas')) delete w.view;
  if (same(w, app.where) && spot >= 0) return draw();
  if (replace && spot >= 0) trail[spot] = w;
  else {
    trail = [...trail.slice(Math.max(0, spot - 60), spot + 1), w];
    spot = trail.length - 1;
  }
  arrive(w, replace);
}
function arrive(w, auto) {
  // auto：程序自己换的页，别把用户正开着的设置关掉
  if (!auto) closeSettings();
  const old = app.where;
  app.where = w;
  ticket++;
  if (w.type !== 'pr' || old.type !== 'pr' || w.id !== old.id || w.n !== old.n) app.pr = null;
  $('.toast:has(button:not(.x)):not(.bad)')?.remove();
  store.set('where:' + app.root, w.type === 'new' ? { type: 'code' } : w);
  draw();
  hub.arrived?.();
}
const step = d => {
  let k = spot + d;
  while (trail[k] && !valid(trail[k])) k += d;
  return trail[k] ? k : -1;
};
export const canMove = d => step(d) >= 0;
export const move = d => {
  const k = step(d);
  if (k >= 0) {
    spot = k;
    arrive(trail[k]);
  }
};
// 切视角时回到这个视角里上次看的地方
export function goView(view) {
  if (viewOf() === view) return;
  const last =
    view !== 'files' &&
    [...trail.slice(0, spot + 1)].reverse().find(w => viewOf(w) === view && w.type !== 'new' && valid(w));
  go({
    ...(last ||
      {
        git: { type: 'git' },
        canvas: { type: 'code' },
        files: { type: 'file', path: view === 'files' ? lastTab() : '' },
        ai: { type: 'chat', id: chats.cur || undefined },
      }[view]),
    view,
  });
}
// 文件或文件夹改了名：打开着的、标签、前进后退全都跟着改
export function renamed(from, to) {
  const map = p => (p === from ? to : p?.startsWith(from + '/') ? to + p.slice(from.length) : p),
    fix = w => (w.path ? { ...w, path: map(w.path) } : w);
  editor.moved(map);
  moveTabs(map);
  trail = trail.map(fix);
  app.where = fix(app.where);
  app.files = app.files.map(map);
  if (app.where.type === 'file') drawStage(true);
}
export const current = () => {
  const t = ticket;
  return () => t === ticket;
};
export function draw() {
  const w = app.where;
  Object.assign(document.body.dataset, { at: w.type, tab: w.tab || '' });
  document.body.classList.toggle('alone', !app.project);
  drawTop();
  drawNav();
  drawStage();
  if (w.type === 'new' && document.body.classList.contains('closed')) toggleAside(true);
  else drawPanel();
  if (app.project) turn(w);
  hub.changed?.();
}
// 换了一页才有过渡；同一页里刷新、换提交、换文件都不闪
let page = '',
  talking = false; // 上一页是不是一个对话
function turn(w) {
  const key = [app.root, viewOf(w), ['code', 'new'].includes(w.type) ? 'code' : w.type, w.id, w.n, w.tab].join('/');
  if (key !== page && page) {
    const talks = [talking, !!w.id && w.type === 'chat'];
    if (talks[0] && talks[1])
      enter($('#page .clist'), 0, 8, 220); // 换对话：标签条和输入框不动，只换正文
    else
      for (const s of ['#bar', '#tabs', $('#stage').dataset.show === 'canvas' ? '#views' : '#page'])
        enter($(s), 0, s === '#page' ? 8 : 0, 220);
  }
  page = key;
  talking = w.type === 'chat' && !!w.id;
}

// ---------- 每 2 秒看一眼有没有变 ----------
let busy = null; // 正在进行的那一次。强制刷新要等它完，再真的刷一次
export async function tick(force) {
  if (busy && !force) return;
  while (busy) await busy;
  busy = refresh(force);
  try {
    await busy;
  } finally {
    busy = null;
  }
}
async function refresh(force) {
  if (!app.root) return;
  const root = app.root;
  try {
    const s = await api.stamp({ root });
    if (root !== app.root) return;
    const old = stamp,
      diff = k => force || old[k] !== s[k];
    stamp = s;
    if (diff('canvas')) {
      const c = await api.canvas({ root });
      if (root !== app.root) return;
      const had = app.graph;
      app.graph = c.graph;
      app.problems = c.problems;
      app.project.has_canvas = c.graph.functions.length > 0;
      await editor.reload();
      if (['code', 'new'].includes(app.where.type)) drawStage(true);
      if (had && canvas.shapeOf(had) !== canvas.shapeOf(c.graph) && !canvas.items.length) toast(_`画布已换成最新的`);
      drawPanel(true);
    }
    if (diff('issues')) await loadIssues();
    if (app.project.is_git && (diff('git') || diff('refs') || diff('canvas'))) {
      touchSymbols();
      if (diff('refs')) editor.recompare();
      const [p, l, c, g] = await Promise.all([
        api.open({ path: root }),
        api.list({ root }),
        api.status({ root }),
        diff('git') || diff('refs') ? api.graph({ root, n: depth }) : app.nodes,
      ]);
      if (root !== app.root) return;
      Object.assign(app, { project: p, files: visible(l), changed: c });
      setNodes(g);
      drawTop();
      drawNav();
      if (['git', 'commit'].includes(app.where.type)) drawStage(true);
      drawPanel(true);
    }
    hub.changed?.();
  } catch (e) {
    /* 正在被写的文件下一轮再读 */
  }
}
async function loadIssues() {
  const old = app.issues,
    list = await api.issues({ root: app.root }),
    w = app.where;
  if (same(old, list)) return;
  app.issues = list;
  drawNav();
  for (const i of list)
    for (const p of i.prs) {
      const was = old.find(o => o.id === i.id)?.prs.find(o => o.n === p.n);
      if (p.status === 'review' && (!was || was.status !== 'review' || was.head !== p.head)) {
        const auto = p.events.at(-1)?.kind === 'rebase';
        if (w.type === 'pr' && w.id === i.id && w.n === p.n) {
          app.pr = null;
          toast(_`这个 PR 更新了，已换成新版本`);
        } else if (!auto) {
          if (pref('flash') && !document.hasFocus())
            getCurrentWindow()
              .requestUserAttention(2)
              .catch(() => {});
          toast(_`需求 #${i.id} 交来 PR ${p.n}：${p.desc.title}`, {
            action: { label: _`去看`, run: () => go({ type: 'pr', id: i.id, n: p.n }) },
          });
        }
      }
    }
  if (['issues', 'issue', 'pr', 'git'].includes(w.type)) drawStage(true);
  drawPanel(true);
}
// 后台改完状态会返回整个需求，直接换上，不等下一轮
export function put(issue) {
  const k = app.issues.findIndex(i => i.id === issue.id);
  k < 0 ? app.issues.unshift(issue) : (app.issues[k] = issue);
  drawNav();
}

export async function copyPrompt(kind, id = 0, n = 0) {
  const t = await api.prompt({ root: app.root, kind, id, n }),
    more = pref('extra').trim();
  return copy(more ? _`${t}\n\n我另外的要求：\n${more}` : t);
}
// 复制给 AI 的提示词，并告诉用户下一步
export const handPrompt = (kind, id, n) => async e => {
  if (await attempt(() => copyPrompt(kind, id, n), e.currentTarget))
    toast(kind === 'draw' ? _`已复制，贴给你的 AI。它画好后这里会自动刷新。` : _`已复制，贴给你的 AI`);
};

// 需求和 PR 的状态，全程只用这一套说法。live：等的是你
export const STATE = {
  doing: _`AI 在做`,
  review: _`等你看`,
  changes: _`等 AI 改`,
  conflict: _`等 AI 重新接上`,
  merged: _`已合入`,
};
export const waiting = () =>
  [...app.issues]
    .filter(i => i.status === 'open')
    .sort((a, b) => a.id - b.id)
    .flatMap(i => {
      const p = i.prs.find(p => p.status === 'review' && i.prs.every(q => q.n >= p.n || q.status === 'merged'));
      return p ? [{ i, p }] : [];
    });
export const nextReview = id => {
  const all = waiting(),
    x = all.find(x => x.i.id === id) || all[0];
  return x ? { type: 'pr', id: x.i.id, n: x.p.n } : null;
};
export const ready = i => i.status === 'open' && i.prs.length > 0 && i.prs.every(p => p.status === 'merged');
// 这个需求现在轮到谁：me 你 | ai 在忙 | idle 还没开工 | end 结束了
export function duty(i) {
  if (i.status !== 'open') return { who: 'end', st: i.status, text: i.status === 'done' ? _`已完成` : _`已关掉` };
  if (!i.prs.length) return { who: 'idle', st: 'idle', text: _`还没开工` };
  const p = i.prs.find(p => p.status !== 'merged');
  if (p)
    return p.status === 'review'
      ? { who: 'me', st: 'review', text: STATE.review, p }
      : { who: 'ai', st: p.status, text: p.status === 'conflict' ? _`等 AI 接上` : STATE[p.status] };
  return (
    {
      '': { who: 'me', st: 'uat', text: _`等你验收` },
      stale: { who: 'me', st: 'retest', text: _`要重测` },
      fail: { who: 'ai', st: 'fix', text: _`等 AI 修`, fix: true },
    }[i.uat?.status || ''] || { who: 'me', st: 'ready', text: _`可以合了` }
  );
}
export const mine = () => app.issues.filter(i => duty(i).who === 'me');
