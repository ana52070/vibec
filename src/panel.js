// 右边：竖排图标选面板。概览随中间的内容变，源码 / 目录 / 意见 / 提交各管一件事。
import { _ } from './i18n.js';
import { replier, writer, writers } from './agent.js';
import { api } from './api.js';
import { app, attempt, copyPrompt, draw, duty, go, handPrompt, issueOf, mine, prOf, put, tick } from './app.js';
import { canvas } from './canvas.js';
import { show as showChat, sideOfChat } from './chat/panel.js';
import { agentName, chatsOf, titleOfChat } from './chat/store.js';
import { editor, host } from './editor.js';
import { fileIcon } from './icons.js';
import { beats } from './issues.js';
import { drawTop } from './nav.js';
import { codeView, scrollToMark } from './paint.js';
import { rich } from './rich.js';
import { segmentLine, segments, toSegment } from './outside.js';
import { jump, showFileCard, toStop } from './pr.js';
import { diffOf, drawing, forgetDrawn, stepsIn } from './stage.js';
import { dutyIcon, prIcon } from './states.js';
import { growth, prOfRef } from './tree.js';
import { handButtons } from './plugins/builtin.js';
import { onRegistry, panelOf, panelsAt } from './plugins/registry.js';
import {
  $,
  ago,
  baseName,
  cards,
  dirName,
  enter,
  group,
  h,
  hub,
  icon,
  iconButton,
  reshape,
  signed,
  slide,
  store,
  toast,
} from './ui.js';

const SIDES = {
  info: ['info', _`概览`],
  code: ['code', _`源码`],
  outline: ['outline', _`函数、线程和共享变量`],
  talk: ['talk', _`意见`],
  changes: ['commit', _`没提交的改动`],
};
const HAVE = {
  code: ['info', 'code', 'outline', 'changes'],
  new: ['info', 'code', 'outline', 'changes'],
  git: ['info', 'code', 'changes'],
  commit: ['changes', 'info'],
  file: ['info', 'changes'],
  issues: ['info', 'changes'],
  chat: ['info', 'changes'],
  issue: ['info', 'changes'],
  'issue:drawn': ['info', 'code', 'outline', 'changes'],
  'pr:talk': ['info', 'talk', 'changes'],
  'pr:canvas': ['info', 'code', 'outline', 'talk', 'changes'],
  'pr:code': ['info', 'talk', 'changes'],
};
const side = { 'pr:canvas': 'code' },
  kindOf = (w = app.where) =>
    w.type === 'pr' ? 'pr:' + (w.tab || 'talk') : w.type === 'issue' && w.tab === 'drawn' ? 'issue:drawn' : w.type,
  now = () => {
    const k = kindOf();
    return held && have(k).includes(held) ? held : have(k).includes(side[k]) ? side[k] : HAVE[k][0];
  };
let held = null; // 插件的面板打开后一直留着，换到别的页面也不关，直到点了别的图标
const choose = name => {
  if (name.startsWith('x:')) held = name;
  else {
    held = null;
    side[kindOf()] = name;
  }
};
// AI 视角里中间就是对话，右栏不再放一份
const have = k => [
  ...HAVE[k],
  ...panelsAt('side')
    .map(p => 'x:' + p.id)
    .filter(x => k !== 'chat' || x !== 'x:chat'),
];
export const inSide = name => now() === name;
const isShut = () => document.body.classList.contains('closed');
export const openSide = (name, show) => {
  choose(name);
  show && isShut() ? toggleAside(true) : drawPanel();
}; // show：收着也要展开
// 点图标：没开就开，点正亮着的那个就缩回去
const railClick = name => {
  if (!isShut() && inSide(name)) return toggleAside(false);
  choose(name);
  isShut() ? toggleAside(true) : drawPanel();
};
export function toggleAside(on = document.body.classList.contains('closed')) {
  store.set('closed', !on);
  reshape(() => document.body.classList.toggle('closed', !on));
  $('#panel').inert = !on;
  drawTop();
  drawPanel();
  if (on && canvas.graph)
    setTimeout(() => {
      const q = selected();
      if (q) canvas.reveal(q);
    }, 260);
}

let typing = false; // 从源码里点过来的：光标留在原处，只让画布跟过去
editor.onStep = id => {
  if (!['code', 'new'].includes(app.where.type)) return;
  typing = true;
  canvas.pick({ type: 'step', id });
  canvas.reveal({ type: 'step', id });
};
let pickedNow = null;
canvas.picked = q => {
  pickedNow = canvas.pickedNow = q;
};
const selected = () => (pickedNow && canvas.exists(pickedNow) ? pickedNow : null);
const put2 = (...kids) => {
  const p = $('#panel'),
    key = kindOf() + now() + JSON.stringify(app.where),
    top = p.dataset.key === key ? p.querySelector('.body')?.scrollTop : 0;
  p.dataset.key = key;
  p.replaceChildren(...kids.flat().filter(Boolean));
  const face = kindOf() + now();
  if (p.dataset.face && p.dataset.face !== face) [...p.children].forEach(c => enter(c, 10, 0, 200));
  p.dataset.face = face;
  const b = p.querySelector('.body');
  if (b && top) b.scrollTop = top;
};
const slim = (title, sub, ...tools) =>
  h(
    'header',
    null,
    h('div', null, h('h2', { title }, title), sub && h('span.path', { title: sub }, sub)),
    h('div.tools', null, ...tools),
  );
const big = (ic, title, sub) =>
  h(
    'div.big',
    null,
    h('i', null, typeof ic === 'string' ? icon(ic) : ic),
    h('div', null, h('h2', { title }, title), sub && h('p', { title: sub }, sub)),
  );
const wide = () =>
  iconButton('wide', _`放大 / 缩小这一栏`, () => reshape(() => document.body.classList.toggle('wide')));
const line = (no, text, sub, run, on) =>
  h(
    'button.ln' + (on ? '.on' : ''),
    { onclick: run, title: text },
    no,
    h('span', null, text),
    sub && h('small', null, sub),
  );
const num = n => h('i.num', null, String(n));

function drawRail() {
  if (!app.project) return;
  const cur = now(),
    n = app.changed.filter(c => !c.vibec).length,
    t = app.where.type,
    p = t === 'pr' && prOf();
  $('#rail').replaceChildren(
    ...have(kindOf()).map(k => {
      const x = !SIDES[k] && panelOf(k.slice(2)),
        [ic, name] = SIDES[k] || [x.icon, x.title],
        label = k === 'info' && t === 'new' ? _`写需求` : name,
        own = x && x.mark?.(),
        mark = own
          ? own.n
          : k === 'changes'
            ? n
            : k === 'talk' && p
              ? p.comments.filter(c => c.round === p.round && p.status === 'review').length
              : 0;
      return h(
        'button' + (k === cur && !isShut() ? '.on' : ''),
        {
          role: 'tab',
          'aria-selected': String(k === cur && !isShut()),
          title: label,
          'aria-label': label,
          onclick: () => railClick(k),
        },
        typeof ic === 'string' ? icon(k === 'info' && t === 'new' ? 'write' : ic) : ic.cloneNode(true),
        mark > 0 && h('i' + (own?.hot ? '.hot' : ''), null, mark > 99 ? '99+' : String(mark)),
      );
    }),
  );
  slide($('#rail'), 'rail');
}
hub.rail = drawRail;
export function drawPanel(soft) {
  // soft：后台刷新引起的重画，不打断正在打字的人
  if (!app.project) return;
  drawRail();
  const cur = now(),
    t = app.where.type,
    p = t === 'pr' && prOf(),
    side = t === 'chat' ? 'info' : cur === 'x:chat' ? 'chat' : '';
  // 放着对话时宽一些，换成别的滑回去
  if ((document.body.dataset.side || '') !== side) reshape(() => (document.body.dataset.side = side));
  if (cur.startsWith('x:')) return panelPlugin(cur.slice(2));
  leavePlugin();
  if (
    soft &&
    $('#panel').contains(document.activeElement) &&
    document.activeElement.value &&
    !document.activeElement.closest('#editor') &&
    t !== 'new'
  )
    return;
  if (cur === 'changes') return panelChanges();
  if (cur === 'outline') return panelOutline();
  if (cur === 'talk') return panelTalk(p);
  if (cur === 'code')
    return t === 'pr' ? codeOfPR() : t === 'git' ? codeOfCommit() : ((typing ||= !!soft), panelCode()); // 刷新时重新对一遍行号，光标不动
  ({
    code: infoProject,
    new: panelNew,
    git: infoGit,
    commit: infoGit,
    file: infoFile,
    issues: infoIssues,
    chat: () => put2(sideOfChat()),
    issue: infoIssue,
    pr: infoPR,
  })[t](soft);
}

// 插件的面板：已经开着就别动它，不然里面的东西会被冲掉
let plug = null;
const leavePlugin = () => {
  if (plug) {
    const p = plug;
    plug = null;
    p.end?.();
  }
};
function panelPlugin(id) {
  if (plug?.id === id && plug.box.isConnected) return;
  leavePlugin();
  const p = panelOf(id),
    box = h('div.plugin');
  put2(box);
  plug = { id, box };
  plug.end = p.mount(box);
}
onRegistry(() => {
  if (plug && !panelOf(plug.id)) leavePlugin();
  if (app.project) drawPanel(true);
});

// ========== 概览 ==========
function infoProject() {
  const p = app.project,
    g = app.graph,
    shown = $('#stage').dataset.show === 'canvas' && canvas.graph,
    c = shown ? canvas.count : { fns: g.functions.length, steps: 0, threads: 0 },
    code = app.changed.filter(x => !x.vibec),
    live = app.issues.filter(i => i.status === 'open');
  const todo = [
    ...mine().map(i => {
      const d = duty(i);
      return d.p
        ? [d.p.desc.title, `#${i.id} PR ${d.p.n}`, () => go({ type: 'pr', id: i.id, n: d.p.n })]
        : [i.title, `#${i.id} ${d.text}`, () => go({ type: 'issue', id: i.id })];
    }),
    app.problems.length && [
      _`画布有 ${app.problems.length} 处和代码对不上`,
      '',
      () =>
        toast(
          app.problems
            .slice(0, 6)
            .map(x => x.text)
            .join('\n'),
        ),
    ],
    p.canvas_dirty && [_`画布文件还没提交`, '', () => openSide('changes')],
  ].filter(Boolean);
  put2(
    h(
      'div.body',
      null,
      big('canvas', p.name, p.root),
      cards([
        [c.fns, _`函数`],
        [c.steps, _`步骤`],
        [c.threads, _`线程`],
      ]),
      group(
        'issue',
        _`等你处理`,
        _`共 ${todo.length} 个`,
        todo.length ? todo.map(([t, s, f], k) => line(num(k + 1), t, s, f)) : h('p.dim', null, _`没有。`),
      ),
      live.length > 0 &&
        group(
          'pr',
          _`进行中的需求`,
          _`共 ${live.length} 个`,
          live.map(i =>
            line(h('i.num', null, '#' + i.id), i.title, dutyIcon(duty(i)), () => go({ type: 'issue', id: i.id })),
          ),
          h('button.more', { onclick: () => go({ type: 'issues' }) }, _`看全部需求`),
        ),
      p.is_git &&
        group(
          'commit',
          _`最近的提交`,
          app.nodes.length ? _`共 ${growth().commits} 个` : null,
          app.nodes
            .slice(0, 5)
            .map(n => line(icon('commit'), n.title, ago(n.at), () => go({ type: 'git', hash: n.hash }))),
        ),
      code.length > 0 &&
        group(
          'file',
          _`没提交的改动`,
          _`共 ${code.length} 个`,
          code
            .slice(0, 5)
            .map(c => line(fileIcon(c.path), baseName(c.path), '', () => go({ type: 'commit', path: c.path }))),
          code.length > 5 && h('button.more', { onclick: () => openSide('changes') }, _`看全部`),
        ),
      shown &&
        canvas.dock &&
        group(
          'pen',
          _`在画布上能做什么`,
          null,
          h(
            'dl',
            null,
            [
              [_`拖一块`, _`换位置，或者放到别的函数里`],
              [_`双击`, _`改字`],
              [_`拉蓝点`, _`连到要调用的函数`],
              ['Delete', _`删除`],
              [_`单击`, _`在右边看这一步的源码`],
            ].map(([a, b]) => [h('dt', null, a), h('dd', null, b)]),
          ),
        ),
    ),
  );
}
const details = new Map();
let gitFile = null;
async function detailOf(hash) {
  const k = app.root + hash;
  if (!details.has(k)) details.set(k, await api.show({ root: app.root, hash }));
  return details.get(k);
}
async function infoGit() {
  const hash = app.where.hash,
    node = app.nodes.find(n => n.hash === hash);
  if (!hash) return infoTree();
  let d;
  try {
    d = await detailOf(hash);
  } catch (e) {
    return put2(h('div.body', null, h('p', null, e.message)));
  }
  if (app.where.hash !== hash || !inSide('info')) return;
  const pr = (node?.refs || []).map(r => prOfRef(r.name)).find(x => x?.p?.head === hash),
    add = d.files.reduce((n, f) => n + (f.add || 0), 0),
    cut = d.files.reduce((n, f) => n + (f.cut || 0), 0);
  put2(
    h(
      'div.body',
      null,
      big(
        d.parents.length > 1 ? 'merge' : 'commit',
        d.title,
        `${d.short} · ${writers().get(hash) || d.author} · ${ago(d.at)}`,
      ),
      cards([
        [d.files.length, _`文件`],
        ['+' + add, _`加`],
        ['−' + cut, _`减`],
      ]),
      pr &&
        h(
          'button.link',
          { onclick: () => go({ type: 'pr', id: pr.i.id, n: pr.p.n }) },
          icon('pr'),
          _`这是需求 #${pr.i.id} 的 PR ${pr.p.n}，打开`,
        ),
      d.body.trim() && group('talk', _`提交说明`, null, h('p.text', null, d.body.trim())),
      group(
        'file',
        _`改了哪些文件`,
        _`共 ${d.files.length} 个`,
        d.files.map(f =>
          fileLine(f.path, f.add, f.cut, () => {
            gitFile = f.path;
            openSide('code');
          }),
        ),
      ),
    ),
  );
}
function infoTree() {
  // 分支和 PR 在左栏，这里只说长了多少、手上还有什么
  const g = growth(),
    code = app.changed.filter(c => !c.vibec),
    done = app.issues
      .flatMap(i => i.prs.filter(p => p.status === 'merged').map(p => ({ i, p })))
      .sort((a, b) => b.p.merged_at - a.p.merged_at);
  put2(
    h(
      'div.body',
      null,
      big('git', app.project.name, _`当前分支 ${app.project.branch}`),
      cards([
        [g.commits, _`提交`],
        [g.branches, _`分支`],
        [g.merged, _`合入的 PR`],
      ]),
      group(
        'file',
        _`没提交的改动`,
        _`共 ${code.length} 个`,
        code.length
          ? code.slice(0, 8).map(c => fileLine(c.path, c.add, c.cut, () => go({ type: 'commit', path: c.path })))
          : h('p.dim', null, _`都提交了。`),
      ),
      done.length > 0 &&
        group(
          'merge',
          _`最近合入`,
          _`共 ${done.length} 个`,
          done
            .slice(0, 8)
            .map(({ i, p }) =>
              line(h('i.node.merged'), p.desc.title, ago(p.merged_at), () => go({ type: 'pr', id: i.id, n: p.n })),
            ),
        ),
    ),
  );
}
const fileLine = (path, add, cut, run) =>
  h(
    'button.ln.fl',
    { title: path, onclick: run },
    fileIcon(path),
    h('span', null, baseName(path), dirName(path) && h('em', null, dirName(path))),
    signed(add || 0, cut || 0),
  );
function infoFile() {
  const p = app.where.path;
  if (!p)
    return put2(
      h(
        'div.body',
        null,
        big('files', app.project.name, app.root),
        cards([
          [app.files.length, _`文件`],
          [new Set(app.graph.functions.map(f => f.file)).size, _`画布上的`],
          [app.changed.filter(c => !c.vibec).length, _`改过没提交`],
        ]),
      ),
    );
  const fns = app.graph.functions.filter(f => f.file === p),
    steps = Object.keys(stepsIn(p)).length,
    ch = app.changed.find(c => c.path === p),
    see = (f, s) => {
      go({ type: 'code', view: 'canvas' });
      canvas.pick(s ? { type: 'step', id: s } : { type: 'fn', id: f });
      canvas.focus(f, s);
    };
  put2(
    h(
      'div.body',
      null,
      big(fileIcon(p), baseName(p), dirName(p) || app.project.name),
      cards([
        [fns.length, _`画布上的函数`],
        [steps, _`步骤`],
        [ch ? `+${ch.add} −${ch.cut}` : _`没有`, _`没提交的改动`],
      ]),
      ch && h('button.link', { onclick: () => go({ type: 'commit', path: p }) }, icon('commit'), _`看没提交的改动`),
      group(
        'canvas',
        _`画布上的函数`,
        _`共 ${fns.length} 个`,
        fns.length
          ? fns.map(f =>
              h(
                'div.pair',
                null,
                line(icon('fn'), f.title, _`第 ${f.line} 行`, () =>
                  editor.open(p, { line: f.line, anchors: stepsIn(p), color: 'var(--mid)' }),
                ),
                iconButton('canvas', _`在画布上看`, () => see(f.id)),
              ),
            )
          : h('p.dim', null, _`画布没画到这个文件。`),
      ),
    ),
  );
}
function infoIssues() {
  const live = app.issues.filter(i => i.status === 'open'),
    news = app.issues.flatMap(beats).sort((a, b) => b.at - a.at);
  put2(
    h(
      'div.body',
      null,
      big('issue', _`需求`, _`一个需求是一件要办成的事，AI 拆成几个小 PR 来做`),
      cards([
        [mine().length, _`轮到你`],
        [live.length, _`进行中`],
        [app.issues.length - live.length, _`结束的`],
      ]),
      news.length > 0 &&
        group(
          'info',
          _`最近动静`,
          null,
          news
            .slice(0, 14)
            .map(x =>
              line(
                icon(x.kind),
                `#${x.i.id} ${x.kind === 'issue' ? _`你提了「${x.i.title}」` : x.text}`,
                ago(x.at),
                () => go(x.to),
              ),
            ),
        ),
    ),
  );
}
const prLine = (i, p) =>
  line(
    h('i.node.' + p.status),
    p.desc?.title || `PR ${p.n}`,
    prIcon(p),
    p.status === 'doing' ? null : () => go({ type: 'pr', id: i.id, n: p.n }),
    app.where.type === 'pr' && app.where.n === p.n,
  );
function infoIssue() {
  const i = issueOf(),
    talks = chatsOf(i.id),
    sum = k => i.prs.reduce((n, p) => n + (p.size?.[k] || 0), 0);
  put2(
    h(
      'div.body',
      null,
      big('issue', i.title, _`需求 #${i.id} · 提于 ${ago(i.created)}`),
      cards([
        [`${i.prs.filter(p => p.status === 'merged').length} / ${i.prs.length}`, _`PR 合入`],
        [sum('steps'), _`画布步骤`],
        [`+${sum('add')} −${sum('cut')}`, _`代码行`],
      ]),
      group(
        'pr',
        'PR',
        _`共 ${i.prs.length} 个`,
        i.prs.length ? i.prs.map(p => prLine(i, p)) : h('p.dim', null, _`还没有。`),
      ),
      talks.length > 0 &&
        group(
          'chat',
          _`对话`,
          String(talks.length),
          talks.map(c =>
            line(icon('talk'), titleOfChat(c), `${agentName(c.agent)} · ${ago(c.updated)}`, () => showChat(c.id)),
          ),
        ),
      i.status === 'open' && h('div.handrow', null, handButtons('issue', i.id, 0, _`复制给 AI 的提示词`)),
    ),
  );
}
function infoPR() {
  const i = issueOf(),
    p = prOf(),
    v = app.pr;
  const top = [
    big('pr', p.desc?.title || `PR ${p.n}`, _`需求 #${i.id} · PR ${p.n} · 第 ${p.round} 轮 · ${writer(p)}`),
    cards([
      [p.size.steps, _`画布步骤`],
      [`+${p.size.add} −${p.size.cut}`, _`代码行`],
      [p.size.files, _`文件`],
    ]),
  ];
  if (!v?.stops) return put2(h('div.body', null, top));
  const go2 = k => (app.where.tab === 'canvas' ? toStop(k, true) : ((v.i = k), go({ ...app.where, tab: 'canvas' }))),
    stop = s => {
      const k = v.stops.indexOf(s),
        seen = v.r.seen(s.key);
      return line(
        h('i.badge.k-' + s.mark + (seen ? '.seen' : ''), null, String(s.no)),
        s.label,
        s.kind === 'file' ? '' : v.graph.functions.find(f => f.id === s.fn)?.title.replace(/^.*::/, ''),
        () => go2(k),
        app.where.tab === 'canvas' && v.i === k,
      );
    },
    on = v.stops.filter(s => s.kind !== 'file'),
    out = v.stops.filter(s => s.kind === 'file');
  put2(
    h(
      'div.body',
      null,
      top,
      group(
        'canvas',
        _`画布改动`,
        _`共 ${on.length} 处`,
        on.length ? on.map(stop) : h('p.dim', null, _`画布没有变化。`),
      ),
      out.length > 0 && group('warn', _`画布外的改动`, _`共 ${out.length} 处`, out.map(stop)),
      p.desc.asks?.length > 0 &&
        group(
          'pen',
          _`你要的`,
          _`共 ${p.desc.asks.length} 条`,
          p.desc.asks.map((a, k) => line(num(k + 1), a.ask, '', () => jump(a.step))),
        ),
      group(
        'file',
        _`改了哪些文件`,
        _`共 ${v.r.files.length} 个`,
        v.r.files.map(f => fileLine(f[0], f[1], f[2], () => showFileCard(f[0]))),
      ),
      group(
        'pr',
        _`这个需求的 PR`,
        _`共 ${i.prs.length} 个`,
        i.prs.map(q => prLine(i, q)),
      ),
    ),
  );
}

// ========== 目录：数据在哪些线程、哪些函数里流动 ==========
function panelOutline() {
  if ($('#stage').dataset.show !== 'canvas' || !canvas.graph)
    return put2(slim(_`函数和线程`, ''), h('div.body', null, h('p.dim', null, _`还没有画布。`)));
  const o = canvas.outline(),
    see = (q, fn) => {
      canvas.pick(q, true);
      canvas.focus(fn, q.type === 'step' ? q.id : null);
    };
  put2(
    h(
      'div.body',
      null,
      big('outline', _`函数和线程`, _`${o.threads.length} 组函数，${o.shared.length} 个共享变量`),
      o.threads.map(t => {
        const g = group(
          'thread',
          t.name,
          _`共 ${t.fns.length} 个`,
          t.fns.map(f =>
            line(
              h('i.sw', { style: `background:${t.color[0]};border-color:${t.color[1]}` }),
              f.title,
              baseName(f.file),
              () => see({ type: 'fn', id: f.id }, f.id),
            ),
          ),
        );
        return g;
      }),
      o.shared.map(s =>
        group(
          'share',
          s.name,
          _`${s.steps.length} 处用到`,
          s.steps.map(x =>
            line(h('i.sw', { style: `background:${x.color};border-color:${x.color}` }), x.t, x.fn, () =>
              see({ type: 'step', id: x.id }, canvas.fnOf(x.id)),
            ),
          ),
        ),
      ),
    ),
  );
}

// ========== 源码 ==========
let last = null;
async function panelCode() {
  const keep = typing;
  typing = false;
  const q = canvas.graph && $('#stage').dataset.show === 'canvas' && selected(),
    src = q && q.type !== 'link' && canvas.source(q);
  if (q && q.type !== 'link' && !src)
    return put2(
      slim(canvas.text(q), _`新画的`),
      h('div.body', null, h('p.dim', null, _`这里还没有代码。变成需求交给 AI，合入以后就能在这里看到。`)),
    );
  const path = src?.file || editor.path;
  if (!path)
    return put2(
      slim(_`源码`, ''),
      h('div.body', null, h('p.dim', null, _`点画布上的任意一块，这里显示它的源码，可以直接改。`)),
    );
  const at = kindOf(),
    ok = await attempt(async () => {
      await editor.open(
        path,
        src ? { line: src.line, keep, anchors: canvas.anchors(src.fn.id), color: canvas.color(src.fn.id) } : {},
      );
      return true;
    });
  if (!ok || kindOf() !== at || !inSide('code')) return;
  if (host.parentNode !== $('#panel')) put2(h('header', { id: 'ehead' }), host);
  editorHead(src || null);
}
function editorHead(src = last) {
  last = src;
  const e = $('#ehead');
  if (!e) return;
  const p = editor.path,
    dirty = editor.dirty(p);
  e.replaceChildren(
    ...slim(
      src && src.file === p ? src.fn.title : baseName(p),
      p,
      editor.readonly
        ? h('span.state', { title: editor.readonly }, _`只能看`)
        : h(
            'button' + (dirty ? '.main' : ''),
            { disabled: !dirty, title: 'Ctrl+S', onclick: () => editor.save() },
            dirty ? _`保存` : _`已保存`,
          ),
      iconButton('files', _`打开整个文件`, () => go({ type: 'file', path: p, line: src?.line })),
      wide(),
    ).childNodes,
  );
}
let was = {};
editor.onDirty = () => {
  const p = editor.path,
    d = editor.dirty(p),
    flip = was.p !== p || was.d !== d;
  was = { p, d };
  editorHead();
  if (app.where.type === 'file' && editor.onHead) editor.onHead(flip);
  if (flip && !d) tick(true);
};

async function codeOfCommit() {
  const hash = app.where.hash;
  if (!hash) return put2(slim(_`源码`, ''), h('div.body', null, h('p.dim', null, _`先在树上点一个提交。`)));
  const d = await attempt(() => detailOf(hash));
  if (!d || app.where.hash !== hash) return;
  const f = d.files.find(f => f.path === gitFile) || d.files[0];
  if (!f) return put2(slim(d.title, d.short), h('div.body', null, h('p.dim', null, _`这个提交没有改文件。`)));
  const rows = await attempt(() => api.diff({ root: app.root, path: f.path, base: d.parents[0] || '', head: hash }));
  if (!rows || app.where.hash !== hash || !inSide('code')) return;
  put2(slim(baseName(f.path), f.path, wide()), diffOf(rows, f.path));
}
async function codeOfPR() {
  const p = prOf(),
    v = app.pr,
    a = v?.at;
  if (!v?.stops || !a)
    return put2(slim(_`源码`, ''), h('div.body', null, h('p.dim', null, v?.stops ? _`点画布上的任意一块。` : '')));
  if (a.file) return outside(p, v, a.file); // 差异在中间，这里放还有哪些文件、AI 怎么说
  const f = v.graph.functions.find(f => f.id === a.fn),
    s = a.step && v.U[a.step]?.s,
    m = a.step && v.r.marks[a.step],
    gone = v.r.fnm[f.id]?.kind === 'gone',
    old = m?.kind === 'gone' && v.B[a.step],
    lost = old && old.f.code?.[old.s.line - old.f.line]?.trim();
  const rows = f.diff || (f.code || []).map((t, k) => [gone ? '-' : ' ', gone ? null : f.line + k, t]),
    code = codeView(rows, {
      anchors: gone ? {} : anchorsOf(f),
      mark: m?.kind === 'gone' ? null : s?.line,
      lost,
      fold: !!f.diff,
      onLine: x => canvas.pick({ type: 'step', id: x.id }),
    });
  code.style.setProperty('--s', canvas.exists({ type: 'fn', id: f.id }) ? canvas.color(f.id) : '#999');
  put2(
    slim(f.title, `${f.file}:${f.line}`, wide()),
    !f.diff && !gone && h('div.alert.calm', null, _`这个函数的代码没有改动`),
    gone && h('div.alert', null, _`整个函数从画布上删掉了`),
    v.r.fnm[f.id]?.kind === 'quiet' && h('div.alert', null, _`代码变了，但画布上没有任何一步变化。重点看这里。`),
    code,
    foot(p, s ? s.t : f.title, f.id, a.step),
  );
  scrollToMark(code);
}
function outside(p, v, file) {
  const g = segments(v, file),
    skim = g ? g.cards.filter(c => c.quiet).length : 0,
    list = v.stops.filter(s => s.kind === 'file'),
    size = Object.fromEntries(v.r.files.map(f => [f[0], f]));
  put2(
    h(
      'div.body',
      null,
      big('files', _`画布外的改动`, _`画布没画到这些文件，是程序比对源码发现的`),
      g?.list.length > 0 &&
        group(
          'code',
          _`${baseName(file)} 分几段`,
          _`共 ${g.list.length} 段`,
          g.list.map((c, k) => {
            const x = segmentLine(g, c);
            return line(num(k + 1), x.text, x.sub, () => toSegment(k), g.list.length > 1 && k === g.at);
          }),
          skim > 0 && h('p.dim', null, _`另有 ${skim} 段可以略过，已经收起。`),
        ),
      group(
        'file',
        _`改了哪些文件`,
        _`共 ${list.length} 个`,
        list.map(s =>
          h(
            'button.ln.fl' + (s.file === file ? '.on' : ''),
            { title: s.file, onclick: () => toStop(v.stops.indexOf(s)) },
            v.r.seen(s.key) ? icon('check') : fileIcon(s.file),
            h('span', null, baseName(s.file), dirName(s.file) && h('em', null, dirName(s.file))),
            signed(size[s.file]?.[1] || 0, size[s.file]?.[2] || 0),
          ),
        ),
      ),
      p.desc.notes?.length > 0 &&
        group(
          'talk',
          _`${writer(p)} 特别说明的`,
          null,
          p.desc.notes.map((n, k) => rich(n, `side${app.where.id}/${p.n}/${k}`)),
        ),
    ),
  );
}
const anchorsOf = f => {
  const m = {};
  (function dig(l) {
    l.forEach(s => {
      if (s.line && app.pr.r.marks[s.id]?.kind !== 'gone') m[s.line] ||= s;
      for (const k of ['body', 'yes', 'no']) Array.isArray(s[k]) && dig(s[k]);
    });
  })(f.steps);
  return m;
};
const noteOf = (c, p, open) =>
  h(
    'div.note',
    null,
    h('p', null, c.text),
    c.reply &&
      h(
        'div.reply',
        null,
        h('b', null, replier(p, c.round)),
        rich(c.reply, 'side-re' + app.where.id + '/' + p.n + c.id),
      ),
    open &&
      c.round === p.round &&
      iconButton('close', _`删掉这条`, () =>
        attempt(async () => {
          put(await api.uncomment({ root: app.root, id: app.where.id, n: p.n, commentId: c.id }));
          draw2();
        }),
      ),
  );
const draw2 = () => {
  drawPanel();
};
export function foot(p, label, fn, step, after) {
  const v = app.pr,
    here = p.comments.filter(c => (step ? c.step === step : fn ? c.fn === fn && !c.step : c.label === label)),
    open = p.status === 'review';
  if (!here.length && !open) return null;
  const text = h('textarea', {
      rows: 2,
      placeholder: _`哪里不对，或者想问什么`,
      onkeydown: e => {
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) add();
      },
    }),
    add = () =>
      attempt(async () => {
        if (!text.value.trim()) return text.focus();
        put(
          await api.comment({
            root: app.root,
            id: app.where.id,
            n: p.n,
            func: fn,
            step,
            label,
            text: text.value.trim(),
          }),
        );
        if (app.pr !== v) return;
        text.value = '';
        draw2();
        after && after();
      });
  return h(
    'footer.talk',
    null,
    here.map(c => noteOf(c, p, open)),
    open && h('label', null, _`对「${label}」的意见`, text),
    open && h('button', { onclick: add, title: 'Ctrl+Enter' }, _`写下意见`),
  );
}
function panelTalk(p) {
  const open = p.status === 'review',
    rounds = [...new Set(p.comments.map(c => c.round))].sort((a, b) => b - a);
  put2(
    h(
      'div.body',
      null,
      big('talk', _`意见`, _`共 ${p.comments.length} 条`),
      rounds.length
        ? rounds.map(r => {
            const l = p.comments.filter(c => c.round === r);
            return group(
              'talk',
              r === p.round && open ? _`这一轮，还没发给 AI` : _`第 ${r} 轮`,
              _`共 ${l.length} 条`,
              l.map(c =>
                h(
                  'div.said',
                  null,
                  h('button.lbl', { disabled: !app.pr?.U?.[c.step], onclick: () => jump(c.step) }, c.label),
                  noteOf(c, p, open),
                ),
              ),
            );
          })
        : h('p.dim', null, _`还没有。在“画布改动”里点一步，就能针对它写意见。`),
    ),
  );
}

// ========== 新需求 ==========
// AI 起名之前，先拿第一句话顶着
const firstWords = t => {
  const s = t
    .trim()
    .split(/[\n。！？!?]/)[0]
    .trim();
  return s.length > 30 ? s.slice(0, 29) + '…' : s;
};
function panelNew(soft) {
  const items = canvas.graph && $('#stage').dataset.show === 'canvas' ? canvas.items : [],
    key = 'compose:' + app.root,
    d = store.get(key) || { text: '' },
    p = app.project,
    canvasFile = app.changed.filter(c => c.vibec),
    code = app.changed.filter(c => !c.vibec).length;
  const list = h(
    'div',
    { id: 'drawn' },
    group(
      'pen',
      _`你画的改动`,
      _`共 ${items.length} 处`,
      items.length
        ? items.map((x, k) =>
            line(num(k + 1), x.head, '', () => {
              canvas.focus(x.kind === 'fn' ? x.id : canvas.fnOf(x.id), x.kind === 'fn' ? null : x.id);
              canvas.pick(x.kind === 'link' ? { type: 'link', id: x.id, to: x.to } : { type: x.kind, id: x.id }, true);
            }),
          )
        : h('p.dim', null, _`可以边写边在左边画布上改，画的内容会自动写进需求。`),
    ),
  );
  const warn = h(
    'div',
    { id: 'warn' },
    canvasFile.length > 0 &&
      h(
        'div.tipbox',
        null,
        h('span', null, _`画布文件还没提交，AI 在它的工作目录里会看不到。`),
        h(
          'button',
          {
            onclick: e =>
              attempt(async () => {
                await api.commit({ root: app.root, paths: canvasFile.map(c => c.path), message: _`更新 Vibec 画布` });
                await tick(true);
              }, e.target),
          },
          _`提交画布`,
        ),
      ),
    code > 0 &&
      h(
        'div.tipbox',
        null,
        h('span', null, _`你有 ${code} 个文件没提交。AI 从上次提交的代码开始改，看不到它们。`),
        h('button', { onclick: () => openSide('changes') }, _`去看看`),
      ),
  );
  if (soft && $('#drawn')) {
    $('#drawn').replaceWith(list);
    $('#warn').replaceWith(warn);
    return;
  }
  const text = h('textarea', {
    value: [d.title, d.text].filter(Boolean).join('\n'),
    rows: 9,
    placeholder: _`想要什么效果，现场看到什么现象，有什么限制。想到哪写到哪，在画布上画过的可以不写。`,
    oninput: () => store.set(key, { text: text.value }),
  });
  const make = e =>
    attempt(async () => {
      const now = canvas.items;
      if (!now.length && !text.value.trim()) {
        text.focus();
        throw new Error(_`在画布上画一画，或者写几句说明，AI 才知道要做什么`);
      }
      const body = [
        text.value.trim(),
        now.length &&
          _`我在画布上画了想要的逻辑（代码版本 ${p.head}）：\n${now.map((x, i) => `${i + 1}. ${x.text}`).join('\n')}`,
      ]
        .filter(Boolean)
        .join('\n\n');
      const i = await api.create({
        root: app.root,
        title: firstWords(text.value) || now[0].head,
        unnamed: true,
        body,
        drawing: now.length ? drawing() : null,
      });
      forgetDrawn(i.id);
      store.set(key, null);
      store.set('draft:' + app.root, null);
      app.blank = false;
      put(i);
      const ok = await copyPrompt('issue', i.id);
      go({ type: 'issue', id: i.id }, { replace: true });
      toast(ok ? _`需求建好了，提示词已复制，贴给你的 AI` : _`需求建好了，在页面下面复制提示词`);
    }, e.currentTarget);
  put2(
    slim(
      _`新需求`,
      '',
      iconButton('close', _`先不提`, () => go({ type: 'code' })),
    ),
    h(
      'div.body.form',
      null,
      h('label', null, _`你想要什么`, text),
      h('p.dim', null, _`名字不用你起。AI 看懂并和你对齐后，会给需求和每个 PR 起名。`),
      list,
      warn,
    ),
    h('footer', null, h('button.main', { onclick: make }, _`建需求，复制提示词`)),
  );
  if (!text.value) text.focus();
}

// ========== 提交 ==========
const off = new Set();
function panelChanges() {
  const all = app.changed,
    key = 'commit:' + app.root,
    msg = h('input', {
      value: store.get(key) || '',
      placeholder: _`这次改了什么`,
      oninput: e => {
        store.set(key, e.target.value);
        check();
      },
    }),
    on = () => all.filter(c => !off.has(c.path)),
    cur = app.where.type === 'commit' ? app.where.path || all[0]?.path : '';
  const go2 = h('button.main', {
      onclick: e =>
        attempt(async () => {
          const n = on().length,
            hash = await api.commit({ root: app.root, paths: on().map(c => c.path), message: msg.value.trim() });
          store.set(key, null);
          toast(_`已提交 ${n} 个文件（${hash}）`);
          await tick(true);
          if (app.where.type === 'commit') go({ type: 'git' }, { replace: true });
          else draw();
        }, e.currentTarget),
    }),
    check = () => {
      go2.textContent = _`提交 ${on().length} 个文件`;
      go2.disabled = !on().length || !msg.value.trim();
    };
  check();
  const flip = c => {
      off.has(c.path) ? off.delete(c.path) : off.add(c.path);
      check();
    },
    KIND = { new: _`新增`, mod: '', del: _`删除`, ren: _`改名` };
  put2(
    slim(
      _`没提交的改动`,
      app.project.branch,
      all.length > 0 &&
        h(
          'button',
          {
            onclick: () => {
              const none = off.size >= all.length;
              off.clear();
              if (!none) all.forEach(c => off.add(c.path));
              panelChanges();
            },
          },
          off.size >= all.length ? _`全选` : _`全不选`,
        ),
    ),
    h(
      'div.body.flush',
      null,
      all.length
        ? all.map(c =>
            h(
              'div.pick' + (c.path === cur ? '.cur' : ''),
              null,
              h('input', {
                type: 'checkbox',
                checked: !off.has(c.path),
                'aria-label': _`提交 ` + c.path,
                onchange: () => flip(c),
              }),
              h(
                'button',
                {
                  title: c.path,
                  onclick: () => go({ type: 'commit', path: c.path }, { replace: app.where.type === 'commit' }),
                },
                h('span', null, c.vibec ? _`Vibec 画布` : baseName(c.path)),
                KIND[c.kind] && h('small', null, KIND[c.kind]),
                signed(c.add || 0, c.cut || 0),
              ),
            ),
          )
        : h('p.dim.none', null, _`都提交了。`),
    ),
    all.length > 0 && h('footer.commit', null, h('label', null, _`说明`, msg), go2),
  );
}
