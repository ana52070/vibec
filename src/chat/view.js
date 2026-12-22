// 对话内容怎么显示。内容不断变长，所以只改动过的那几块，不整页重画。
import { api } from '../api.js';
import { app, attempt, go } from '../app.js';
import { _ } from '../i18n.js';
import { codeView, isCode } from '../paint.js';
import { talk } from '../rich.js';
import { copy, h, icon, iconButton, signed } from '../ui.js';
import { mark } from '../agent.js';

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
export const openFile = f => go({ type: 'file', path: f.path, line: f.line });
const openUrl = url => attempt(() => api.open_url({ url }));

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
const countOf = it => {
  const n = it.content.filter(c => c.type === 'diff').map(c => diffRows(c.oldText, c.newText));
  return n.length ? [n.flat().filter(r => r[0] === '+').length, n.flat().filter(r => r[0] === '-').length] : null;
};

// ---------- 工具调用 ----------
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
const strip = t => t.replace(/^```\w*\n([^]*?)\n?```\s*$/, '$1'),
  body = it =>
    it.content
      .filter(c => c.type === 'content' && c.content?.type === 'text')
      .map(c => strip(c.content.text))
      .join('\n')
      .trim();
export const command = it => {
  const r = it.rawInput || {};
  const c = r.command ?? r.CommandLine ?? r.cmd;
  return it.kind === 'execute' && c ? (Array.isArray(c) ? c.join(' ') : String(c)) : '';
};
export const titleOf = it => {
  const t = command(it) || it.title || it.name || kindOf(it)[1],
    f = it.locations?.[0]?.path || it.content.find(c => c.type === 'diff')?.path;
  if (['read', 'edit', 'delete'].includes(it.kind) && f) return `${kindOf(it)[1]} ${short(f)}`;
  return t.split('\n')[0];
};
function pre(text) {
  const cut = text.length > 20000;
  return h('pre.tout', null, cut ? text.slice(0, 20000) + '\n…' : text);
}
function detail(it) {
  const out = [],
    cmd = command(it),
    t = body(it);
  if (cmd) out.push(pre('$ ' + cmd));
  for (const c of it.content) if (c.type === 'diff') out.push(diffBox(c));
  const pics = it.content.filter(c => c.type === 'content' && c.content?.type === 'image');
  for (const c of pics) out.push(picture(c.content));
  if (t) out.push(pre(t));
  else if (!out.length || cmd) {
    const raw =
      typeof it.rawOutput === 'string' ? it.rawOutput : it.rawOutput?.output || it.rawOutput?.formatted_output || '';
    if (raw) out.push(pre(strip(raw)));
  }
  if (!out.length && it.rawInput && Object.keys(it.rawInput).length)
    out.push(pre(JSON.stringify(it.rawInput, null, 2)));
  if (!out.length) out.push(h('p.dim', null, _`没有更多内容。`));
  return out;
}
function toolRow() {
  const row = h('button.trow', { 'aria-expanded': 'false', onclick: () => flip() }),
    box = h('div.tbody', { hidden: true }),
    el = h('div.act.tool', null, row, box);
  let it = null,
    shown = false;
  const flip = () => {
    shown = !shown;
    row.setAttribute('aria-expanded', String(shown));
    box.hidden = !shown;
    if (shown) box.replaceChildren(...detail(it));
  };
  return {
    el,
    set(x) {
      it = x;
      const n = countOf(it),
        bad = it.status === 'failed' || it.answer?.ok === false,
        f = fileOf(it.locations?.[0]?.path);
      el.className = 'act tool ' + it.status + (it.parent ? ' sub' : '') + (bad ? ' bad' : '');
      row.title = command(it) || it.title;
      row.replaceChildren(
        icon(kindOf(it)[0]),
        h('span', null, titleOf(it)),
        ...(n ? [signed(...n)] : []),
        ...(it.answer && !it.answer.ok ? [h('small', null, it.answer.text)] : []),
        ...(it.status === 'stopped' ? [h('small', null, _`没做完`)] : []),
        ...(it.status === 'failed' && it.answer?.ok !== false ? [h('small', null, _`失败`)] : []),
        ...(['pending', 'in_progress'].includes(it.status) ? [h('i.spin')] : []),
        ...(f
          ? [
              h(
                'i.tgo',
                {
                  title: _`打开这个文件`,
                  onclick: e => {
                    e.stopPropagation();
                    openFile({ ...f, line: it.locations[0].line || undefined });
                  },
                },
                icon('right'),
              ),
            ]
          : []),
      );
      if (shown) box.replaceChildren(...detail(it));
    },
  };
}

// ---------- 其他几种 ----------
const picture = c =>
  h('img.tpic', { src: c.data ? `data:${c.mimeType || 'image/png'};base64,${c.data}` : '', alt: _`图片` });
function reply(cls) {
  const r = talk({ file: fileOf, onFile: openFile, onUrl: openUrl }),
    el = h('div.act.' + cls, null, r.el);
  return { el, set: it => r.set(it.text) };
}
function thinking() {
  const r = talk({ file: fileOf, onFile: openFile, onUrl: openUrl }),
    head = h('span', null),
    row = h(
      'button.trow',
      {
        'aria-expanded': 'false',
        onclick: () => {
          box.hidden = !box.hidden;
          row.setAttribute('aria-expanded', String(!box.hidden));
        },
      },
      icon('think'),
      head,
    ),
    box = h('div.tbody', { hidden: true }, r.el);
  return {
    el: h('div.act.tool.think', null, row, box),
    set(it) {
      // 折着的时候露出最新一句的开头，知道它在想什么
      const t = it.text.trim(),
        title = [...t.matchAll(/^\s*(?:\*\*|#+ )(.+?)(?:\*\*)?\s*$/gm)].at(-1)?.[1];
      head.textContent =
        title ||
        t
          .split('\n')
          .filter(Boolean)
          .at(-1)
          ?.replace(/[*_`#]/g, '') ||
        _`思考`;
      r.set(it.text);
    },
  };
}
function plan() {
  const el = h('div.act.plan');
  return {
    el,
    set(it) {
      const done = it.entries.filter(e => e.status === 'completed').length;
      el.replaceChildren(
        h('header', null, icon('list'), h('b', null, _`计划`), h('span', null, `${done} / ${it.entries.length}`)),
        h(
          'ol',
          null,
          it.entries.map(e =>
            h(
              'li.' + e.status,
              null,
              h('i', null, e.status === 'completed' && icon('check')),
              h('span', null, e.content),
            ),
          ),
        ),
      );
    },
  };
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
    set(it) {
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
  text: () => reply('reply'),
  think: thinking,
  tool: toolRow,
  plan,
  qa: asked,
  image: () => {
    const el = h('div.act');
    return { el, set: it => el.replaceChildren(picture(it.pic)) };
  },
  note: () => {
    const el = h('p.act.tnote');
    return { el, set: it => el.replaceChildren(icon('info'), it.text) };
  },
};

// ---------- 一轮：你说的话，它做的事，它的回答 ----------
export const lasts = ms => {
  const s = Math.max(1, Math.round(ms / 1000));
  return s < 60
    ? _`${s} 秒`
    : s < 3600
      ? _`${Math.floor(s / 60)} 分 ${s % 60} 秒`
      : _`${Math.floor(s / 3600)} 小时 ${Math.floor((s % 3600) / 60)} 分`;
};
const STOP = {
  cancelled: _`你停下了这一轮。`,
  max_tokens: _`回答太长，到上限停了。可以让它接着说。`,
  max_turn_requests: _`这一轮步数到上限停了。可以让它接着做。`,
  refusal: _`它拒绝了这个请求。`,
};
// 记录里的图只存了位置，显示时再读
const saved = (s, b) => {
  const img = h('img.tpic', { alt: _`图片` }),
    path = b.path?.startsWith('.vibec/') ? b.path : `.vibec/issues/chats/${s.id}/${b.path}`;
  api.image({ root: s.root, path }).then(
    data => {
      img.src = URL.createObjectURL(new Blob([data], { type: b.mimeType }));
      img.onload = () => URL.revokeObjectURL(img.src);
    },
    () => (img.alt = _`图片已经不在了`),
  );
  return img;
};
function userBox(s, blocks) {
  const words = blocks.filter(b => b.type === 'text').map(b => b.text),
    files = blocks.filter(b => b.type === 'resource_link' || b.type === 'resource'),
    pics = blocks.filter(b => b.type === 'image'),
    t = words.join('\n').trim(),
    long = t.length > 700 || t.split('\n').length > 12,
    p = h('p', null, t),
    el = h(
      'div.mine' + (long ? '.long' : ''),
      null,
      pics.length > 0 &&
        h(
          'div.pics',
          null,
          pics.map(b => (b.data ? picture(b) : saved(s, b))),
        ),
      files.length > 0 &&
        h(
          'div.refs',
          null,
          files.map(b => h('span', { title: b.uri || b.resource?.uri }, icon('file'), b.name || b.resource?.uri)),
        ),
      t && p,
      long &&
        h(
          'button.quiet',
          {
            onclick: e => {
              const on = el.classList.toggle('open');
              e.currentTarget.textContent = on ? _`收起` : _`看全部`;
            },
          },
          _`看全部`,
        ),
    );
  return el;
}
function turnBox(s, turn) {
  const work = h('div.work'),
    head = h('button.whead', { onclick: () => work.classList.toggle('open') }),
    say = h('div.final'),
    foot = h('footer.tfoot'),
    el = h('section.round', null, turn.user && userBox(s, turn.user), head, work, say, foot),
    views = new Map();
  return {
    el,
    sync(last) {
      const live = last && s.state === 'running' && !turn.t1,
        done = !live;
      // 做完以后，最后那段话是回答，前面的都是过程
      let cut = turn.items.length;
      if (done) while (cut && ['text', 'image', 'note', 'qa'].includes(turn.items[cut - 1].type)) cut--;
      turn.items.forEach((it, k) => {
        let v = views.get(it);
        if (!v) views.set(it, (v = MAKE[it.type]()));
        const home = done && k >= cut ? say : work;
        if (v.el.parentElement !== home) home.append(v.el);
        if (v.rev !== it.rev) {
          v.set(it);
          v.rev = it.rev;
        }
      });
      const steps = turn.items.slice(0, cut).filter(i => i.type === 'tool' && !i.parent).length,
        ms = turn.t1 - turn.t0,
        early = Math.max(0, turn.items.length - 8);
      el.classList.toggle('live', live);
      work.classList.toggle('done', done);
      head.hidden = done ? !cut : !early;
      head.replaceChildren(
        icon('right'),
        done
          ? (steps ? _`做了 ${steps} 步` : _`想了想`) + (turn.t0 && ms > 0 ? ' · ' + lasts(ms) : '')
          : _`前面 ${early} 步`,
      );
      const why = turn.error ? turn.error.text : done && STOP[turn.stop];
      foot.replaceChildren(
        ...(why ? [h('p' + (turn.error ? '.bad' : ''), null, icon(turn.error ? 'warn' : 'info'), why)] : []),
        ...(done && turn.items.length > cut
          ? [
              iconButton('copy', _`复制回答`, async e => {
                const b = e.currentTarget;
                await copy(
                  turn.items
                    .slice(cut)
                    .filter(i => i.type === 'text')
                    .map(i => i.text)
                    .join('\n\n'),
                );
                b.replaceChildren(icon('check'));
                setTimeout(() => b.replaceChildren(icon('copy')), 1200);
              }),
            ]
          : []),
      );
      foot.hidden = !foot.childElementCount;
    },
  };
}
// 整段对话。sync() 可以随便多叫，只会动变了的地方
export function transcript(s) {
  const el = h('div.turns'),
    wait = h('div.twait', { hidden: true }, h('i', null, mark('AI')), h('span')),
    boxes = new Map();
  let tick = 0;
  const beat = () => {
    const t = s.turns.at(-1);
    wait.lastChild.textContent =
      s.state === 'starting' ? _`正在启动…` : t?.t0 ? _`正在做 · ${lasts(Date.now() - t.t0)}` : _`正在做`;
  };
  return {
    el,
    wait,
    face(el) {
      wait.firstChild.replaceChildren(...el.childNodes);
    },
    sync() {
      s.turns.forEach((t, k) => {
        let b = boxes.get(t);
        if (!b) {
          boxes.set(t, (b = turnBox(s, t)));
          el.append(b.el);
        }
        if (k >= s.turns.length - 2 || !b.once) b.sync(k === s.turns.length - 1);
        b.once = true;
      });
      const on = s.state === 'running' || s.state === 'starting';
      wait.hidden = !on || s.asks.length > 0;
      if (on) beat();
      clearInterval(tick);
      if (on) tick = setInterval(() => (el.isConnected ? beat() : clearInterval(tick)), 1000);
    },
  };
}
