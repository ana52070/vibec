// 它一步一步做了什么：认出每一步是哪种事，连着的同类合成一组，画成一条时间线。
import { api } from '../api.js';
import { app, attempt, go } from '../app.js';
import { _ } from '../i18n.js';
import { fileIcon } from '../icons.js';
import { codeView, isCode } from '../paint.js';
import { talk } from '../rich.js';
import { baseName, copy, dirName, drawer, enter, h, hub, icon, iconButton, signed, zoom } from '../ui.js';

// ---------- 路径 ----------
// 绝对路径、file://、带行号的各种写法 → 项目里的相对路径
export function short(path) {
  let p = String(path || '')
    .replace(/^file:\/+/, '')
    .replace(/\\/g, '/')
    .replace(/^\/([A-Za-z]:)/, '$1');
  const root = app.root.replace(/\\/g, '/');
  if (p.toLowerCase().startsWith(root.toLowerCase() + '/')) p = p.slice(root.length + 1);
  return p.replace(/^\.vibec\/work\/\d+(-\d+)?\//, '').replace(/^\.\//, '');
}
export function fileOf(url) {
  let t = String(url || '');
  try {
    t = decodeURIComponent(t);
  } catch (e) {
    /* 不是编码过的就照原样 */
  }
  const m = /^(.*?)(?:#L(\d+).*|:(\d+)(?:[:-]\d+)*)?$/.exec(t),
    p = short(m[1]);
  return app.files.includes(p) ? { path: p, line: +(m[2] || m[3]) || undefined } : null;
}
export const openFile = f => {
  hub.beside?.(); // 从 AI 视角点出去：对话挪到右栏，接着能看
  go({ type: 'file', path: f.path, line: f.line });
};
export const openUrl = url => attempt(() => api.open_url({ url }));
export const prose = () => talk({ file: fileOf, onFile: openFile, onUrl: openUrl });

// ---------- 一次改动：只显示变了的那一段 ----------
function diffRows(a, b) {
  const x = a ? a.split('\n') : [],
    y = b ? b.split('\n') : [];
  let i = 0,
    j = 0;
  while (i < x.length && i < y.length && x[i] === y[i]) i++;
  while (j < x.length - i && j < y.length - i && x[x.length - 1 - j] === y[y.length - 1 - j]) j++;
  const from = Math.max(0, i - 2),
    rows = [];
  for (let k = from; k < i; k++) rows.push([' ', null, x[k]]);
  for (let k = i; k < x.length - j; k++) rows.push(['-', null, x[k]]);
  for (let k = i; k < y.length - j; k++) rows.push(['+', '+', y[k]]);
  for (let k = y.length - j; k < Math.min(y.length, y.length - j + 2); k++) rows.push([' ', null, y[k]]);
  return rows;
}
const LONG = 400;
export function diffBox(c) {
  const rows = diffRows(c.oldText, c.newText),
    p = short(c.path),
    more = rows.length - LONG;
  return h(
    'div.tdiff',
    null,
    rows.length
      ? codeView(rows.slice(0, LONG), { fold: false, plain: !isCode(p) })
      : h('p.dim', null, _`内容没有变化。`),
    more > 0 && h('p.dim', null, _`还有 ${more} 行没显示。`),
  );
}
const countOf = diffs => {
  const all = diffs.flatMap(c => diffRows(c.oldText, c.newText));
  return [all.filter(r => r[0] === '+').length, all.filter(r => r[0] === '-').length];
};
const diffsOf = it => it.content.filter(c => c.type === 'diff');

// ---------- 这一步是哪种事 ----------
// look 看和找 | run 命令 | edit 改文件 | agent 派子 Agent | mcp 外接工具 | shrink 压缩上下文 | other
const KIND = {
  read: ['file', _`读文件`],
  edit: ['pen', _`改文件`],
  delete: ['trash', _`删除`],
  move: ['move', _`移动`],
  search: ['search', _`查找`],
  execute: ['terminal', _`运行命令`],
  think: ['think', _`思考`],
  fetch: ['globe', _`联网`],
  switch_mode: ['bolt', _`切换模式`],
  other: ['gear', _`用工具`],
};
export const kindOf = it => KIND[it.kind] || KIND.other;
const MCP = /^mcp__(.+?)__(.+)$/;
const wire = it => MCP.exec(it.tool || '') || MCP.exec(it.name || '') || MCP.exec(it.title || '');
function sortOf(it) {
  if (it.type !== 'tool') return it.type;
  if (it.compact) return 'shrink';
  if (it.kids.length || /^(Task|Agent)$/.test(it.tool || '') || it.rawInput?.subagent_type) return 'agent';
  if (wire(it)) return 'mcp';
  if (it.kind === 'execute') return 'run';
  if (['edit', 'delete', 'move'].includes(it.kind) || diffsOf(it).length) return 'edit';
  if (['read', 'search', 'fetch'].includes(it.kind)) return 'look';
  return 'other';
}
// 用户没同意的，不等它回话就不算在做了
const live = it => ['pending', 'in_progress'].includes(it.status) && it.answer?.ok !== false;

const strip = t => t.replace(/^```\w*\n([^]*?)\n?```\s*$/, '$1'),
  // eslint-disable-next-line no-control-regex
  plain = t => t.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07/g, '').replace(/\r\n?/g, '\n');
function output(it) {
  const t = it.content
    .filter(c => c.type === 'content' && c.content?.type === 'text')
    .map(c => strip(c.content.text))
    .join('\n')
    .trim();
  if (t) return plain(t);
  const r = it.rawOutput,
    raw =
      typeof r === 'string'
        ? r
        : Array.isArray(r)
          ? r.map(x => x?.text || '').join('\n')
          : r?.output || r?.formatted_output || [r?.stdout, r?.stderr].filter(Boolean).join('\n') || r?.text || '';
  return typeof raw === 'string' ? plain(strip(raw)).trim() : '';
}
export const command = it => {
  const r = it.rawInput || {},
    c = r.command ?? r.CommandLine ?? r.cmd ?? (it.kind === 'execute' ? it.title?.replace(/^`([^]*)`$/, '$1') : '');
  return it.kind === 'execute' && c ? (Array.isArray(c) ? c.join(' ') : String(c)) : '';
};
// 退出码说明了什么。查找类命令没找到、比较不一样，也会给 1，那不算失败
function exitOf(it) {
  const r = it.rawOutput,
    n = [r?.exitCode, r?.exit_code, r?.exit, r?.code, r?.metadata?.exit].find(x => typeof x === 'number'),
    m = n == null && /^(?:Error: )?Exit code:? (\d+)/im.exec(output(it).slice(0, 400));
  return n ?? (m ? +m[1] : null);
}
const ANSWER = [
  [/(^|[|&;]\s*)(grep|rg|findstr|ag)\b[^|&;]*$/, _`没找到`],
  [/(^|[|&;]\s*)(diff|cmp|fc)\b[^|&;]*$/, _`有差异`],
  [/(^|[|&;]\s*)git diff\b[^|&;]*--(quiet|exit-code)[^|&;]*$/, _`有差异`],
  [/(^|[|&;]\s*)(test|\[)\s[^|&;]*$/, _`不成立`],
];
const CODES = {
  124: _`超时`,
  126: _`没法执行`,
  127: _`没有这个命令`,
  130: _`被中断`,
  134: _`程序异常终止`,
  137: _`被强行结束`,
  139: _`内存访问出错`,
  143: _`被结束`,
  9009: _`没有这个命令`,
};
export const answered = it => {
  if (sortOf(it) !== 'run' || exitOf(it) !== 1) return '';
  const cmd = command(it).trim();
  return ANSWER.find(([re]) => re.test(cmd))?.[1] || '';
};
export const failed = it =>
  it.type === 'tool' && ((it.status === 'failed' && !answered(it)) || it.answer?.ok === false);

export const lasts = ms => {
  const s = Math.max(1, Math.round(ms / 1000));
  return s < 60
    ? _`${s} 秒`
    : s < 3600
      ? _`${Math.floor(s / 60)} 分 ${s % 60} 秒`
      : _`${Math.floor(s / 3600)} 小时 ${Math.floor((s % 3600) / 60)} 分`;
};

// ---------- 一行标题 ----------
const first = t => String(t || '').split('\n')[0];
const pathOf = it => it.locations?.[0]?.path || diffsOf(it)[0]?.path || it.rawInput?.file_path || it.rawInput?.path;
const word = it => {
  if (it.kind === 'edit' || diffsOf(it).length) return diffsOf(it).some(c => c.oldText == null) ? _`新建` : _`改`;
  return { read: _`读`, search: _`找`, fetch: _`联网`, delete: _`删除`, move: _`移动` }[it.kind] || kindOf(it)[1];
};
// [前面的词, 说的是谁]
function wordsOf(it) {
  const r = it.rawInput || {},
    w = wire(it);
  if (w) return [w[1], w[2].replace(/_/g, ' ')];
  switch (sortOf(it)) {
    case 'run':
      return ['', first(command(it) || it.title)];
    case 'agent':
      return [_`子 Agent`, r.description || first(it.title) || r.subagent_type || ''];
    case 'edit':
      return [word(it), pathOf(it) ? short(pathOf(it)) : first(it.title)];
    case 'look': {
      const p = pathOf(it);
      if (it.kind === 'read' && p) return [word(it), short(p)];
      return [word(it), first(r.pattern || r.query || r.url || it.title || p)];
    }
    default:
      return ['', first(it.title || it.name) || kindOf(it)[1]];
  }
}
export const titleOf = it => wordsOf(it).filter(Boolean).join(' ');
// 右边那个小数字
function metric(it) {
  if (live(it)) return null;
  if (it.answer?.ok === false) return h('small.bad', null, it.answer.text);
  if (it.status === 'stopped') return h('small', null, _`没做完`);
  const code = exitOf(it);
  if (answered(it)) return h('small', null, answered(it));
  if (it.status === 'failed' || (sortOf(it) === 'run' && code > 0))
    return h('small.bad', null, code > 0 ? CODES[code] || _`退出码 ${code}` : _`失败`);
  if (sortOf(it) === 'edit' && diffsOf(it).length) return signed(...countOf(diffsOf(it)));
  const ms = it.t1 - it.t0;
  return ms >= 3000 ? h('small', null, lasts(ms)) : null;
}

// ---------- 点开看细节 ----------
export const pre = text => {
  const cut = text.length > 20000;
  return h('pre.tout', null, cut ? text.slice(0, 20000) + '\n…' : text);
};
const copyOf = (text, title) =>
  iconButton('copy', title, async e => {
    const b = e.currentTarget;
    e.stopPropagation();
    if (!(await copy(text))) return;
    b.replaceChildren(icon('check'));
    setTimeout(() => b.replaceChildren(icon('copy')), 1200);
  });
export const picture = c =>
  h('img.tpic', {
    src: c.data ? `data:${c.mimeType || 'image/png'};base64,${c.data}` : '',
    alt: _`图片`,
    onclick: e => zoom(e.currentTarget.src),
  });
// 读出来的内容带行号（12→xxx、12\txxx、12: xxx）就按源码显示
function sourceBox(it, text) {
  const p = pathOf(it),
    rows = text.split('\n').map(l => /^\s*(\d+)(?:→|\t|: ?)(.*)$/.exec(l));
  if (!p || !isCode(short(p)) || rows.filter(Boolean).length < rows.length * 0.8) return null;
  return h(
    'div.tdiff',
    null,
    codeView(
      rows
        .filter(Boolean)
        .slice(0, LONG)
        .map(m => [' ', +m[1], m[2]]),
      { fold: false },
    ),
  );
}
function detail(it) {
  const out = [],
    cmd = command(it),
    t = output(it),
    r = it.rawInput || {};
  if (cmd) {
    const code = exitOf(it);
    out.push(
      h(
        'div.tterm',
        null,
        r.description && h('p', null, r.description),
        h('div', null, h('pre', null, h('i', null, '$ '), cmd), copyOf(cmd, _`复制命令`)),
        t && h('pre.tout', null, t.length > 20000 ? t.slice(0, 20000) + '\n…' : t),
        code > 0 && h('footer', null, _`退出码 ${code}` + (CODES[code] ? ` · ${CODES[code]}` : '')),
        !t && !live(it) && h('footer', null, _`没有输出。`),
      ),
    );
  }
  for (const c of diffsOf(it)) out.push(diffBox(c));
  for (const c of it.content) if (c.type === 'content' && c.content?.type === 'image') out.push(picture(c.content));
  if (!cmd && t) {
    if (it.kind === 'switch_mode' || sortOf(it) === 'agent') {
      const say = prose();
      say.set(t);
      out.push(h('div.tsay', null, say.el));
    } else out.push(sourceBox(it, t) || pre(t));
  }
  if (!out.length && Object.keys(r).length) out.push(pre(JSON.stringify(r, null, 2)));
  if (!out.length) out.push(h('p.dim', null, live(it) ? _`还没有结果。` : _`没有更多内容。`));
  if (it.auto) out.push(h('p.tauto', null, icon('bolt'), _`按你的设置自动允许的`));
  return out;
}

// ---------- 时间线上的一行 ----------
// 圈里是图标，圈的颜色是结果：转圈在做，红的失败，灰的正常
function shell(kids) {
  const node = h('i.pnode'),
    text = h('span.ptext'),
    link = h('span.plink'),
    side = h('span.pside'),
    body = h('div.pbody'),
    box = drawer(body),
    head = h('button.phead', { 'aria-expanded': 'false', onclick: () => x.flip() }, text, link, side, icon('right')),
    el = h('div.act.prow', null, node, head, box.el);
  const x = {
    el,
    body,
    open: false,
    flip(on = !x.open) {
      if (on === x.open) return;
      x.open = on;
      if (on) kids();
      head.setAttribute('aria-expanded', String(on));
      box.set(on);
    },
    paint(ic, state, words, sides, tip = '', jump = null) {
      el.className = 'act prow ' + state;
      node.replaceChildren(state === 'live' ? h('i.spin') : icon(ic));
      const [a, b] = words;
      text.replaceChildren(...[a && h('b', null, a), a && b && ' ', b && h('span', null, b)].filter(Boolean));
      head.title = tip;
      link.replaceChildren(...(jump ? [jump] : []));
      side.replaceChildren(...sides.filter(Boolean));
      if (x.open) kids();
    },
  };
  return x;
}
const goTo = it => {
  const f = fileOf(pathOf(it));
  return (
    f &&
    h(
      'i.tgo',
      {
        title: _`打开这个文件`,
        onclick: e => {
          e.stopPropagation();
          openFile({ ...f, line: it.locations?.[0]?.line || undefined });
        },
      },
      icon('out'),
    )
  );
};
const ICON = { run: 'terminal', edit: 'pen', agent: 'robot', mcp: 'plug', other: 'gear' };
function single() {
  let it = null;
  const x = shell(() => x.body.replaceChildren(...detail(it)));
  return {
    ...x,
    get open() {
      return x.open;
    },
    set([one]) {
      it = one;
      const sort = sortOf(it);
      x.paint(
        sort === 'look' || (sort === 'edit' && it.kind !== 'edit') || sort === 'other' ? kindOf(it)[0] : ICON[sort],
        live(it) ? 'live' : failed(it) || (sort === 'run' && exitOf(it) > 0 && !answered(it)) ? 'bad' : 'ok',
        wordsOf(it),
        [metric(it)],
        command(it) || it.title,
        goTo(it),
      );
    },
  };
}
// 连着的同类：看了几个文件、跑了几条命令
function bunch() {
  let list = [];
  const inner = timeline(true),
    x = shell(() => {
      if (!inner.el.parentElement) x.body.append(inner.el);
      inner.sync(list);
    });
  return {
    ...x,
    get open() {
      return x.open;
    },
    find: it => {
      x.flip(true);
      return inner.find(it);
    },
    set(items) {
      list = items;
      const now = items.find(live),
        bad = items.filter(failed).length,
        run = sortOf(items[0]) === 'run',
        n = k => items.filter(i => i.kind === k).length,
        files = new Set(items.filter(i => i.kind === 'read').map(i => pathOf(i) || i.id)).size,
        ms = items.at(-1).t1 - items[0].t0;
      x.paint(
        run ? 'terminal' : files ? 'file' : 'search',
        now ? 'live' : 'ok',
        now
          ? wordsOf(now)
          : run
            ? [_`运行了 ${items.length} 条命令`, '']
            : [
                _`查看`,
                [
                  files && _`${files} 个文件`,
                  n('search') && _`${n('search')} 次查找`,
                  n('fetch') && _`${n('fetch')} 次联网`,
                ]
                  .filter(Boolean)
                  .join(_`，`),
              ],
        [
          now && h('small', null, `${items.indexOf(now) + 1} / ${items.length}`),
          bad > 0 && h('small.bad', null, _`${bad} 条失败`),
          !now && ms >= 3000 && h('small', null, lasts(ms)),
        ],
        items.map(titleOf).join('\n'),
      );
    },
  };
}
// 派出去的子 Agent：里面还有它自己的一条时间线
function helper() {
  let it = null;
  const inner = timeline(true),
    say = h('div'),
    x = shell(() => {
      if (!inner.el.parentElement) x.body.append(inner.el, say);
      inner.sync(it.kids);
      say.replaceChildren(...(live(it) || (!output(it) && it.kids.length) ? [] : detail(it)));
    });
  return {
    ...x,
    get open() {
      return x.open;
    },
    find: k => {
      x.flip(true);
      return inner.find(k);
    },
    set([one]) {
      it = one;
      const now = live(it) && it.kids.filter(k => k.type === 'tool').at(-1),
        n = it.kids.filter(k => k.type === 'tool').length,
        ms = it.t1 - it.t0;
      x.paint(
        'robot',
        live(it) ? 'live' : failed(it) ? 'bad' : 'ok',
        wordsOf(it),
        [
          now && h('small.pnow', null, titleOf(now)),
          failed(it) && metric(it),
          it.rawInput?.subagent_type && !now && h('small', null, it.rawInput.subagent_type),
          n > 0 && h('small', null, _`${n} 步`),
          ms >= 3000 && h('small', null, lasts(ms)),
        ],
        it.title,
      );
    },
  };
}
function thinking() {
  const say = prose(),
    x = shell(() => {
      if (!say.el.parentElement) x.body.append(say.el);
      say.set(text);
    });
  let text = '';
  return {
    ...x,
    get open() {
      return x.open;
    },
    set([it]) {
      // 折着的时候露出最新一句的开头，知道它在想什么
      text = it.text;
      const t = text.trim(),
        title = [...t.matchAll(/^\s*(?:\*\*|#+ )(.+?)(?:\*\*)?\s*$/gm)].at(-1)?.[1];
      x.paint(
        'think',
        'ok think',
        [
          _`思考`,
          title ||
            t
              .split('\n')
              .filter(Boolean)
              .at(-1)
              ?.replace(/[*_`#]/g, ''),
        ],
        [],
      );
    },
  };
}
export const planOf = entries => {
  const done = entries.filter(e => e.status === 'completed').length;
  return { done, all: entries.length, now: entries.find(e => e.status === 'in_progress') };
};
export const planList = entries =>
  h(
    'ol.plist',
    null,
    entries.map(e =>
      h('li.' + e.status, null, h('i', null, e.status === 'completed' && icon('check')), h('span', null, e.content)),
    ),
  );
function plan() {
  let it = null;
  const x = shell(() => x.body.replaceChildren(planList(it.entries)));
  return {
    ...x,
    get open() {
      return x.open;
    },
    set([one]) {
      it = one;
      const p = planOf(it.entries);
      x.paint('list', 'ok', [_`计划`, `${p.done} / ${p.all}` + (p.now ? ` · ${p.now.content}` : '')], []);
    },
  };
}
const tokens = n =>
  n == null
    ? ''
    : n < 1000
      ? String(n)
      : n < 1e6
        ? (n / 1000).toFixed(1).replace(/\.0$/, '') + 'k'
        : (n / 1e6).toFixed(2).replace(/\.?0+$/, '') + 'M';
export { tokens };
function shrunk() {
  const el = h('div.act.shrink');
  return {
    el,
    set([it]) {
      const c = it.compact,
        a = c.preTokens ?? it.rawOutput?.preTokens,
        b = c.postTokens ?? it.rawOutput?.postTokens;
      el.replaceChildren(
        h(
          'span',
          null,
          live(it) ? h('i.spin') : icon('squeeze'),
          live(it)
            ? _`对话太长了，正在压缩前面的内容…`
            : it.status === 'failed'
              ? _`没能压缩前面的内容`
              : a && b
                ? _`前面的内容压缩过了：${tokens(a)} → ${tokens(b)}`
                : _`前面的内容压缩过了，细节它可能记不全`,
        ),
      );
    },
  };
}
export function reply() {
  const r = prose(),
    el = h('div.act.reply', null, r.el);
  return { el, set: ([it]) => r.set(it.text) };
}
// 问过你的问题和你的回答
export const fieldsOf = p =>
  Object.entries(p.requestedSchema?.properties || {}).map(([k, f]) => ({
    k,
    f,
    list: (
      f.oneOf ||
      f.anyOf ||
      f.items?.anyOf ||
      f.items?.oneOf ||
      (f.enum || f.items?.enum || []).map((c, i) => ({ const: c, title: f.enumNames?.[i] }))
    ).map(o => ({
      value: o.const,
      title: o.title || String(o.const),
      text: o.description,
      preview: o._meta?.['_claude/askUserQuestionOption']?.preview,
    })),
    many: f.type === 'array',
    must: p.requestedSchema.required?.includes(k),
  }));
function asked() {
  const el = h('div.act.qa');
  return {
    el,
    set([it]) {
      const rows = fieldsOf(it.ask)
        .map(({ k, f, list }) => {
          const v = [it.content[k]].flat().filter(x => x != null && x !== '');
          return v.length
            ? h(
                'div',
                null,
                h('span', null, f.description || f.title || k),
                h(
                  'b',
                  null,
                  v
                    .map(
                      x =>
                        list.find(o => o.value === x)?.title || (x === true ? _`是` : x === false ? _`否` : String(x)),
                    )
                    .join(_`、`),
                ),
              )
            : null;
        })
        .filter(Boolean);
      el.replaceChildren(
        h('p', null, icon('talk'), it.ask.message),
        ...(it.action === 'accept' ? rows : [h('div', null, h('b', null, _`你跳过了这个问题`))]),
      );
    },
  };
}
const MAKE = {
  text: reply,
  think: thinking,
  plan,
  qa: asked,
  shrink: shrunk,
  agent: helper,
  image: () => {
    const el = h('div.act');
    return { el, set: ([it]) => el.replaceChildren(picture(it.pic)) };
  },
  note: () => {
    const el = h('p.act.tnote');
    return { el, set: ([it]) => el.replaceChildren(icon('info'), it.text) };
  },
};

// ---------- 时间线 ----------
function units(items, flat) {
  const out = [];
  for (const it of items) {
    if (it.type === 'think' && !it.text.trim()) continue;
    const sort = sortOf(it),
      last = out.at(-1);
    if (!flat && last?.sort === sort && (sort === 'look' || sort === 'run')) last.items.push(it);
    else out.push({ sort, items: [it] });
  }
  return out;
}
// flat：组里面的，不再分组。sync() 可以随便多叫，只动变了的地方
export function timeline(flat) {
  const el = h('div.pline'),
    views = new Map();
  let list = [],
    lived = false; // 第一次整个画出来不动，之后新来的一行才淡入
  return {
    el,
    sync(items) {
      list = units(items, flat);
      const keep = new Set();
      list.forEach((u, k) => {
        const id = u.items[0],
          many = u.items.length > 1,
          kind = u.sort + many;
        let v = views.get(id);
        if (v?.kind !== kind) {
          const next = many ? bunch() : (MAKE[u.sort] || single)();
          v?.el.remove();
          v = next;
          v.kind = kind;
          views.set(id, v);
        }
        keep.add(id);
        const sig = u.items.map(i => i.rev).join();
        if (v.sig !== sig) {
          v.sig = sig;
          v.set(u.items);
        }
        if (el.children[k] !== v.el) {
          const came = !v.el.isConnected;
          el.insertBefore(v.el, el.children[k] || null);
          if (came && lived) enter(v.el, 0, 8, 220);
        }
      });
      lived = el.isConnected;
      for (const [id, v] of views)
        if (!keep.has(id)) {
          v.el.remove();
          views.delete(id);
        }
      return list.length;
    },
    // 找到这一步在哪一行，藏在组里就把组打开
    find(it) {
      const u = list.find(u => u.items.some(i => i === it || i.kids?.includes(it))),
        v = u && views.get(u.items[0]);
      return v ? (v.find && u.items[0] !== it ? v.find(it) : v.el) : null;
    },
  };
}

// ---------- 数一数 ----------
const deep = items => items.flatMap(i => (i.kids?.length ? [i, ...deep(i.kids)] : [i]));
export function summary(items) {
  const top = items.filter(i => i.type === 'tool' && !i.compact),
    all = deep(top).filter(i => i.type === 'tool'),
    n = f => all.filter(f).length,
    bad = all.filter(failed);
  return {
    steps: top.length,
    bad,
    parts: [
      [n(i => sortOf(i) === 'run'), k => _`${k} 条命令`],
      [n(i => sortOf(i) === 'edit'), k => _`${k} 次编辑`],
      [n(i => i.kind === 'read'), k => _`读了 ${k} 个文件`],
      [n(i => i.kind === 'search'), k => _`${k} 次查找`],
      [n(i => i.kind === 'fetch'), k => _`${k} 次联网`],
      [n(i => sortOf(i) === 'agent'), k => _`${k} 个子 Agent`],
      [n(i => sortOf(i) === 'mcp'), k => _`${k} 次外接工具`],
    ]
      .filter(([k]) => k)
      .map(([k, f]) => f(k)),
  };
}
// 这些步骤改过哪些文件，合到一起
export function filesOf(items) {
  const map = new Map();
  for (const it of deep(items)) {
    if (it.type !== 'tool' || sortOf(it) !== 'edit' || failed(it) || live(it)) continue;
    const diffs = diffsOf(it),
      paths = diffs.length ? diffs.map(c => c.path) : [pathOf(it)];
    paths.forEach((p, k) => {
      if (!p) return;
      const path = short(p),
        f = map.get(path) || { path, add: 0, cut: 0, diffs: [], how: 'edit' };
      if (diffs[k]) {
        const [a, b] = countOf([diffs[k]]);
        f.add += a;
        f.cut += b;
        f.diffs.push(diffs[k]);
        if (diffs[k].oldText == null) f.how = 'new';
      } else if (it.kind === 'delete') f.how = 'gone';
      map.set(path, f);
    });
  }
  return [...map.values()];
}
export function fileRow(f) {
  const body = h('div.pbody'),
    box = drawer(body),
    known = app.files.includes(f.path);
  let open = false;
  const row = h(
    'button.frow',
    {
      title: f.path,
      'aria-expanded': 'false',
      onclick: () => {
        if (!f.diffs.length) return known && openFile(f);
        open = !open;
        if (open && !body.firstChild) body.append(...f.diffs.map(diffBox));
        row.setAttribute('aria-expanded', String(open));
        box.set(open);
      },
    },
    fileIcon(f.path),
    h('b', null, baseName(f.path)),
    h('small', null, dirName(f.path)),
    known &&
      h(
        'i.tgo',
        {
          title: _`打开这个文件`,
          onclick: e => {
            e.stopPropagation();
            openFile(f);
          },
        },
        icon('out'),
      ),
    f.how !== 'edit' && h('em', null, f.how === 'new' ? _`新建` : _`删除`),
    f.diffs.length > 0 && signed(f.add, f.cut),
  );
  return [row, box.el];
}
