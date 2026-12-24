// 中间：标题条 + 内容。画布、Git 树、源码、需求和 PR 页都在这里换。
import { _ } from './i18n.js';
import { handButtons } from './plugins/builtin.js';
import { api } from './api.js';
import { app, attempt, current, draw, go, handPrompt, issueOf, openProject, prOf } from './app.js';
import { canvas, second } from './canvas.js';
import { stageChat } from './chat/panel.js';
import { editor, host } from './editor.js';
import { fileIcon, isImage } from './icons.js';
import { stageIssues } from './issues.js';
import { combo, hint } from './keys.js';
import { chooseFolder, drawThreads, menu } from './nav.js';
import { codeView, isCode } from './paint.js';
import { drawPanel, inSide, openSide } from './panel.js';
import { pref } from './prefs.js';
import { stageIssue, stagePR, picked } from './pr.js';
import { drawTabs, keepTab, openTab } from './tabs.js';
import { status } from './status.js';
import { growth, tree } from './tree.js';
import { $, baseName, copy, dirName, h, icon, iconButton, store, toast } from './ui.js';

const lite = g => ({ ...g, review: undefined, functions: g.functions.map(({ code, diff, ...f }) => f) });
export const layout = () => store.get('layout:' + app.root) || {};
// kind: canvas 一块画布 | two 两块并排 | page 普通页面
export const show = (kind, ...page) => {
  const s = $('#stage');
  $('#cover')?.remove();
  s.dataset.show = kind === 'page' ? 'page' : 'canvas';
  s.classList.toggle('two', kind === 'two');
  if (kind === 'page') $('#page').replaceChildren(...page.flat().filter(Boolean));
  else {
    $('#page').replaceChildren();
    if (kind !== 'two') {
      canvas.hooks.view = second.hooks.view = null;
      $('#view').removeAttribute('data-cap');
    }
  }
  drawThreads();
};
export const bar = (title, sub, ...actions) => {
  $('#bar').className = '';
  $('#bar').replaceChildren(
    h('div.what', null, h('h1', { title }, title), sub && h('span', null, sub)),
    h('div.do', null, ...actions),
  );
};
export const notice = (text, ...actions) => {
  $('#notice').hidden = !text;
  if (text) $('#notice').replaceChildren(h('span', null, text), ...actions);
};
export const hello = (title, text, ...kids) =>
  show('page', h('div.hello', null, h('h2', null, title), text && h('p', null, text), ...kids));

export function drawStage(keep) {
  notice('');
  $('#tabs').replaceChildren();
  editor.onHead = editor.onCursor = null;
  const w = app.where,
    at = $('#page').scrollTop;
  if (!app.project) return welcome();
  if (w.type === 'pr' && prOf()) stagePR(keep);
  else if (w.type === 'issue' && issueOf()) stageIssue(keep);
  else if (w.type === 'issues') stageIssues();
  else if (w.type === 'git') stageGit(keep);
  else if (w.type === 'commit') stageCommit(keep);
  else if (w.type === 'file') stageFile();
  else if (w.type === 'chat') stageChat();
  else stageCode(keep);
  if (keep) $('#page').scrollTop = at;
}

function welcome() {
  bar('', '');
  const list = store.get('recent') || [],
    sample = h(
      'button',
      {
        onclick: e =>
          attempt(async () => {
            const at = await api.sample();
            await openProject(at);
            go({ type: 'issues' });
          }, e.currentTarget),
      },
      icon('canvas'),
      _`看看示例工程`,
    ),
    logo = $('#mark').cloneNode(true);
  logo.removeAttribute('id');
  logo.setAttribute('class', 'logo');
  show(
    'page',
    h(
      'div.hello',
      null,
      logo,
      h('h2', null, _`打开一个项目`),
      h('p', null, _`画布、需求和 PR 都跟着项目文件夹走。`),
      list.length > 0 &&
        h(
          'div.recent',
          null,
          list.map(r =>
            h(
              'button',
              { onclick: () => attempt(() => openProject(r.root)) },
              h('b', null, r.name),
              h('small', null, r.root),
            ),
          ),
        ),
      h('div.start', null, h('button.main', { onclick: chooseFolder }, icon('folder'), _`打开文件夹`), sample),
      !list.length &&
        h(
          'ol.howto',
          null,
          [
            [_`画`, _`在画布上看懂 AI 写的代码，直接画出你想要的。`],
            [_`交`, _`变成需求交给 Claude Code、Codex 这些工具，它拆成小 PR 交回来。`],
            [_`审`, _`一步一步对着图看改动，自己验收，再合进主分支。`],
          ].map(([a, b]) => h('li', null, h('b', null, a), h('span', null, b))),
        ),
    ),
  );
  api
    .has_git()
    .then(ok => {
      if (!ok && !app.project)
        notice(
          _`没找到 Git。Vibec 的 PR、合入和撤回都靠它。`,
          h(
            'button',
            { onclick: () => attempt(() => api.open_url({ url: 'https://git-scm.com/download/win' })) },
            _`去下载 Git`,
          ),
        );
    })
    .catch(() => {});
}
const needGit = () => {
  const p = app.project;
  if (p.is_git && p.has_commit) return false;
  bar(p.name, '');
  hello(
    _`这个文件夹还没有用 Git 管起来`,
    p.file_count
      ? _`PR、合入和撤回都靠 Git。会把现有的 ${p.file_count} 个文件做成第一次提交；不想提交的东西，先写进 .gitignore。`
      : _`PR、合入和撤回都靠 Git。空文件夹也可以，会先做一次空的提交。`,
    h(
      'button.main',
      {
        onclick: e =>
          attempt(async () => {
            await api.init({ root: app.root });
            await openProject(app.root);
          }, e.target),
      },
      _`建立 Git 仓库`,
    ),
  );
  return true;
};

// ---------- 现在的代码 ----------
function stageCode(keep) {
  if (needGit()) return;
  const p = app.project,
    g = app.graph;
  if (!g.functions.length && !app.blank && !store.get('draft:' + app.root)?.n) {
    bar(_`现在的代码`, p.branch);
    return hello(
      _`还没有画布`,
      app.files.length
        ? _`让 AI 读一遍代码，把主线画出来。画好以后会自动出现在这里。`
        : _`项目还是空的。先把你想要的流程画出来，再变成需求交给 AI。`,
      app.files.length > 0 && handButtons('draw', 0, 0, _`复制提示词，让 AI 画`),
      h(
        'button' + (app.files.length ? '' : '.main'),
        {
          onclick: () => {
            app.blank = true;
            draw();
          },
        },
        _`我自己从空白开始画`,
      ),
    );
  }
  show('canvas');
  const saved = store.get('draft:' + app.root),
    now = canvas.shapeOf(g),
    old = saved && saved.n && saved.shape !== now;
  if (old) {
    canvas.show({ graph: saved.graph, doc: saved.doc, mode: 'edit', layout: layout(), keep });
    notice(
      _`代码变了，画布也跟着变了。你的 ${saved.n} 处改动是画在旧画布上的。`,
      h(
        'button',
        {
          onclick: () => {
            store.set('draft:' + app.root, null);
            draw();
          },
        },
        _`丢掉改动，换成新画布`,
      ),
      h('button', { onclick: () => notice('') }, _`先不换`),
    );
  } else {
    canvas.show({
      graph: g,
      doc: saved && saved.shape === now && !keep ? saved.doc : null,
      mode: 'edit',
      layout: layout(),
      keep,
    });
    if (app.problems.length)
      notice(
        _`画布有 ${app.problems.length} 处和代码对不上`,
        h(
          'button',
          {
            title: app.problems.map(x => x.text).join('\n'),
            onclick: async () => {
              await copy(fixCanvas());
              toast(_`已复制，贴给你的 AI`);
            },
          },
          _`复制提示词，让 AI 更新画布`,
        ),
      );
  }
  codeBar();
}
const fixCanvas = () =>
  _`Vibec 画布和代码对不上了，请更新项目里的 .vibec/canvas.json，不要改代码。\n\n项目目录：${app.root}\n先运行 "${app.vbc}" guide 看「画布怎么写」，改完运行 "${app.vbc}" check 直到零问题。已有的 id 不要改。\n\n现在的问题：\n${app.problems.map(x => '- ' + x.text).join('\n')}`;
function codeBar() {
  const n = canvas.items.length,
    writing = app.where.type === 'new',
    c = canvas.count;
  bar(
    writing ? _`画出你想要的` : _`现在的代码`,
    n ? _`你画了 ${n} 处改动` : _`${c.fns} 个函数，${c.steps} 步`,
    iconButton('undo', _`撤销  Ctrl+Z`, canvas.undo, { disabled: !canvas.canUndo }),
    iconButton('redo', _`重做  Ctrl+Y`, canvas.redo, { disabled: !canvas.canRedo }),
    iconButton('tidy', _`重新排整齐`, canvas.tidy),
    n > 0 && h('button', { onclick: () => canvas.reset() }, _`还原`),
    !writing && n > 0 && h('button.main', { onclick: () => go({ type: 'new' }) }, _`变成需求`),
  );
}
canvas.hooks.change = () => {
  if (!['code', 'new'].includes(app.where.type) || !app.root) return;
  const n = canvas.items.length;
  store.set('draft:' + app.root, n ? { shape: canvas.shape, graph: lite(canvas.graph), doc: canvas.doc, n } : null);
  store.set('layout:' + app.root, canvas.layout);
  codeBar();
  if (app.where.type === 'new') drawPanel(true);
};
// 用户画的图：交给后台跟需求存在一起；以前存在本机的也认
export const drawing = () => ({ graph: lite(canvas.graph), doc: canvas.doc });
const cache = new Map();
export const drawn = i => cache.get(app.root + ':' + i.id); // undefined 还没读 | null 没画
export async function loadDrawn(i) {
  const k = app.root + ':' + i.id;
  if (!cache.has(k)) {
    const old = store.get(`drawn:${app.root}:${i.id}`);
    let d = null;
    try {
      d = await api.drawing({ root: app.root, id: i.id });
    } catch (e) {
      /* 读不到就当没画 */
    }
    cache.set(k, d || old || null);
  }
  return cache.get(k);
}
export const forgetDrawn = id => cache.delete(app.root + ':' + id);

// 点画布上的东西，右栏收着也拉出来。等一下再拉：可能是在双击改字，或者正拖着它
let pulling = 0;
function pullOut() {
  clearTimeout(pulling);
  if (!document.body.classList.contains('closed') || !pref('popup')) return openSide('code');
  openSide('code');
  pulling = setTimeout(() => {
    if (['code', 'issue'].includes(app.where.type) && !$('.world [contenteditable]') && !$('#ghost'))
      openSide('code', true);
  }, 230);
}
canvas.hooks.select = q => {
  if (app.where.type === 'pr') return picked(q);
  if (q && q.type !== 'link' && ['code', 'issue'].includes(app.where.type)) pullOut();
  else if (inSide('code')) drawPanel();
};
second.hooks.select = q => app.where.type === 'pr' && picked(q);

// ---------- Git 树 ----------
function stageGit(keep) {
  if (needGit()) return;
  const g = growth(),
    old = $('.gtree');
  bar(
    _`Git 树`,
    _`${g.commits} 个提交，${g.branches} 根枝，合入 ${g.merged} 个 PR`,
    g.fresh > 0 && h('span.grew', null, _`这 7 天长了 ${g.fresh} 个`),
  );
  const at = old ? $('#page').scrollTop : null,
    t = tree();
  show('page', t);
  if (at != null) $('#page').scrollTop = at;
  const on = t.querySelector('.row.on');
  if (on && !keep) {
    on.scrollIntoView({ block: 'nearest' });
    if (old) on.focus({ preventScroll: true });
  }
}

// ---------- 文件 ----------
const fnAt = (p, n) =>
  app.graph.functions
    .filter(f => f.file === p && f.line && n >= f.line && n < f.line + (f.code?.length || 1))
    .sort((a, b) => b.line - a.line)[0];
async function stageFile() {
  const p = app.where.path,
    same = current();
  if (!p) {
    drawTabs();
    return show(
      'page',
      h(
        'div.idle',
        null,
        icon('files'),
        h('h2', null, _`从左边选一个文件`),
        h(
          'dl',
          null,
          [
            [combo('search'), _`按名字找文件`],
            [combo('find'), _`在所有文件里搜内容`],
            [_`单击`, _`先看看，下一个文件会顶替它`],
            [_`双击`, _`固定成一个标签`],
            [_`右键`, _`新建、改名、删除、复制路径`],
            [combo('tab'), _`在标签之间切换`],
            [combo('close'), _`关掉标签`],
          ]
            .filter(x => x[0])
            .map(([a, b]) => [h('dt', null, h('kbd', null, a)), h('dd', null, b)]),
        ),
      ),
    );
  }
  openTab(p);
  drawTabs();
  const parts = p.split('/'),
    crumbs = h(
      'div.crumbs',
      null,
      parts.map((s, i) => [
        i > 0 && icon('right'),
        h('span' + (i === parts.length - 1 ? '.end' : ''), null, i === parts.length - 1 && fileIcon(p), s),
      ]),
    ),
    tools = h('div.do');
  $('#tabs').replaceChildren(crumbs, tools);
  if (
    !(await attempt(async () => {
      await editor.open(p, { line: app.where.line || 0, at: app.where.at, anchors: stepsIn(p), color: 'var(--mid)' });
      return true;
    })) ||
    !same()
  )
    return;
  if (editor.empty && editor.readonly) {
    const img = isImage(p) && (await attempt(() => api.image({ root: app.root, path: p })));
    if (same())
      show(
        'page',
        img
          ? picture(img, p)
          : h('div.idle', null, fileIcon(p), h('h2', null, baseName(p)), h('p', null, editor.readonly)),
      );
    return;
  }
  const fns = app.graph.functions.filter(f => f.file === p && f.line),
    jump = f => editor.open(p, { line: f.line, anchors: stepsIn(p), color: 'var(--mid)' });
  let at = null;
  const buttons = () => {
    const dirty = editor.dirty(p);
    tools.replaceChildren(
      ...[
        editor.readonly && h('span.state', { title: editor.readonly }, _`只能看`),
        at &&
          h(
            'button.quiet',
            {
              title: _`在画布上看 ` + at.title,
              onclick: () => {
                seeOnCanvas(at.id);
              },
            },
            icon('canvas'),
            _`在画布上看`,
          ),
        app.changed.some(c => c.path === p) &&
          h('button.quiet', { onclick: () => go({ type: 'commit', path: p }) }, icon('commit'), _`看改动`),
        dirty && h('button.main', { title: hint(_`保存`, 'save'), onclick: () => editor.save() }, _`保存`),
      ].filter(Boolean),
    );
  };
  // 路径后面接着光标所在的函数，点它可以跳到别的函数
  const where = n => {
    const f = fnAt(p, n) || undefined;
    if (f === at) return;
    at = f;
    crumbs.querySelector('.now')?.remove();
    if (fns.length)
      crumbs.append(
        h(
          'span.now',
          null,
          icon('right'),
          h(
            'button',
            {
              title: _`这个文件里画在画布上的函数`,
              onclick: e =>
                menu(
                  e.currentTarget,
                  fns.map(x => ({
                    icon: 'fn',
                    text: x.title,
                    right: _`第 ${x.line} 行`,
                    on: x === f,
                    run: () => jump(x),
                  })),
                ),
            },
            icon('fn'),
            f ? f.title : _`选函数`,
          ),
        ),
      );
    buttons();
  };
  if (host.parentNode !== $('#page') || $('#stage').dataset.show !== 'page') show('page', host, status);
  else drawThreads();
  status.draw();
  where(editor.line);
  editor.onCursor = where;
  editor.onHead = flip => {
    if (!flip) return;
    if (editor.dirty(p)) keepTab(p);
    drawTabs();
    buttons();
  };
}
export const seeOnCanvas = id => {
  go({ type: 'code', view: 'canvas' });
  canvas.pick({ type: 'fn', id });
  canvas.focus(id);
};
let blob = '';
function picture(bytes, p) {
  if (blob) URL.revokeObjectURL(blob);
  const ext = p.split('.').pop().toLowerCase();
  blob = URL.createObjectURL(
    new Blob([bytes], { type: 'image/' + ({ jpg: 'jpeg', svg: 'svg+xml', ico: 'x-icon' }[ext] || ext) }),
  );
  const note = h('p'),
    i = h('img', {
      alt: baseName(p),
      onload: () => (note.textContent = `${i.naturalWidth} × ${i.naturalHeight}`),
      onerror: () => (note.textContent = _`这张图片打不开`),
      src: blob,
    });
  return h('div.picture', null, i, note);
}
export const stepsIn = path => {
  const m = {};
  if (app.graph)
    for (const f of app.graph.functions)
      if (f.file === path)
        (function dig(l) {
          l.forEach(s => {
            if (s.line) m[s.line] ||= s;
            for (const k of ['body', 'yes', 'no']) Array.isArray(s[k]) && dig(s[k]);
          });
        })(f.steps);
  return m;
};

// ---------- 没提交的改动 ----------
async function stageCommit() {
  const same = current(),
    f = app.changed.some(c => c.path === app.where.path) ? app.where.path : app.changed[0]?.path;
  if (!f) {
    bar(_`没提交的改动`, '');
    return hello(_`都提交了`, _`工作目录和上次提交一样。`);
  }
  bar(baseName(f), dirName(f) || _`没提交的改动`);
  const rows = await attempt(() => api.diff({ root: app.root, path: f, base: null, head: null }));
  if (same() && rows) show('page', diffOf(rows, f));
}
export const diffOf = (rows, path) =>
  rows.length
    ? codeView(rows, { fold: false, plain: !isCode(path) })
    : h('p.none', null, _`没有能显示的文字改动，可能是二进制文件、改名或者权限变化。`);
