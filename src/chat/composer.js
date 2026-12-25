// 输入框：打字、贴图、@ 引用、/ 命令、模式和模型。上面压着它问你的事、做到哪了、排着队的话。
import { open as pickFile } from '@tauri-apps/plugin-dialog';
import { api } from '../api.js';
import { app, attempt } from '../app.js';
import { canvas } from '../canvas.js';
import { _ } from '../i18n.js';
import { fileIcon } from '../icons.js';
import { menu } from '../nav.js';
import { baseName, dirName, enter, glide, h, icon, iconButton, reveal, store, toast } from '../ui.js';
import { agentName, agentOf, answer, busy, hurry, keepDraft, option, optionName, send, stop, trust } from './store.js';
import { command, diffBox, fieldsOf, kindOf, prose, short, titleOf, tokens } from './steps.js';
import { planBar, wordsIn } from './view.js';
import { modelName } from './words.js';

const PICS = /^image\/(png|jpeg|webp|gif)$/;
const toBase64 = file =>
  new Promise((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(r.result.slice(r.result.indexOf(',') + 1));
    r.onerror = no;
    r.readAsDataURL(file);
  });
const uriOf = p => 'file:///' + encodeURI(p.replace(/\\/g, '/').replace(/^\/+/, '')),
  uri = p => uriOf(app.root + '/' + p);

// ---------- 它在等你回答 ----------
function permission(s, a) {
  const it = { content: [], locations: [], ...s.tools.get(a.params.toolCall.toolCallId), ...a.params.toolCall },
    cmd = command(it),
    diffs = (it.content || []).filter(c => c.type === 'diff'),
    words = (it.content || []).filter(c => c.content?.type === 'text').map(c => c.content.text),
    done = o => () => {
      card.inert = true;
      attempt(() => answer(s, a, { outcome: { outcome: 'selected', optionId: o.optionId } })).finally(
        () => (card.inert = false),
      );
    };
  // 改哪个文件、在哪个目录里跑，都写明白再让人同意
  const r = it.rawInput || {},
    dir = r.cwd || r.workdir || r.Cwd,
    files = [...new Set((it.locations || []).map(l => short(l.path)))].filter(
      p => p && !diffs.some(d => short(d.path) === p),
    ),
    plan = it.kind === 'switch_mode' && (r.plan || words.join('\n\n')),
    where = [
      ...diffs.map(d => [d.oldText == null ? _`新建` : _`改`, short(d.path)]),
      ...files.map(p => [_`文件`, p]),
    ].filter(Boolean);
  const order = ['allow_once', 'allow_always', 'reject_always', 'reject_once'],
    options = [...a.params.options].sort((x, y) => order.indexOf(x.kind) - order.indexOf(y.kind)),
    main = options.find(o => o.kind === 'allow_once') || options[0];
  // 先说要干什么，再给原话；在哪个目录里跑写在命令框底下
  const run = cmd && [
    r.description && h('p', null, r.description),
    h(
      'div.askcmd',
      null,
      h('pre', null, h('i', null, '$ '), cmd),
      h('small', null, icon('folder'), dir ? short(dir) || app.project.name : app.project.name),
    ),
  ];
  // 有好几个同类选项时，名字里才有区别，用它自己的名字
  const label = o => (options.filter(x => x.kind === o.kind).length > 1 ? o.name : optionName(o));
  const text = plan && prose();
  if (text) text.set(plan);
  const title = plan ? _`它的计划，等你点头` : _`要你同意`;
  const card = h(
    'section.ask',
    { role: 'alertdialog', 'aria-label': title },
    h(
      'header',
      null,
      h('i', null, icon(plan ? 'list' : 'shield')),
      h('b', null, title),
      !plan && h('span', null, kindOf(it)[1]),
    ),
    h(
      'div.askbody',
      null,
      plan
        ? h('div.askplan', null, text.el)
        : [
            run || (!diffs.length && h('p', null, titleOf(it))),
            where.length > 0 &&
              h(
                'dl.askat',
                null,
                where.slice(0, 8).map(([a, b]) => [h('dt', null, a), h('dd', { title: b }, b)]),
              ),
            diffs.map(diffBox),
            !cmd && !diffs.length && words.map(w => h('pre.tout', null, w.slice(0, 4000))),
          ],
    ),
    h(
      'div.askrow',
      null,
      options.map(o =>
        h(
          'button' + (o === main ? '.main' : o.kind.startsWith('reject') ? '.no' : ''),
          { title: o.name, onclick: done(o) },
          label(o),
        ),
      ),
    ),
  );
  return card;
}
function question(s, a) {
  const p = a.params;
  const reply = r => {
    card.inert = true;
    return attempt(() => answer(s, a, r)).finally(() => (card.inert = false));
  };
  if (p.mode === 'url') {
    let host = '';
    try {
      host = new URL(p.url).host;
    } catch (e) {
      /* 地址不对，下面照原样给用户看 */
    }
    const card = h(
      'section.ask',
      { role: 'alertdialog', 'aria-label': _`要打开网页` },
      h('header', null, h('i', null, icon('globe')), h('b', null, _`要打开网页`), h('span', null, host)),
      h('div.askbody', null, h('p', null, p.message), h('pre.tout', null, p.url)),
      h(
        'div.askrow',
        null,
        h(
          'button.main',
          {
            onclick: async () =>
              (await attempt(() => api.open_url({ url: p.url }).then(() => true))) && reply({ action: 'accept' }),
          },
          _`在浏览器里打开`,
        ),
        h('button.no', { onclick: () => reply({ action: 'decline' }) }, _`不打开`),
      ),
    );
    return card;
  }
  const fields = fieldsOf(p),
    uid = 'q' + a.req.replace(/\W/g, ''),
    form = h(
      'form',
      {
        onsubmit: e => {
          e.preventDefault();
          give();
        },
      },
      fields.map(({ k, f, list, many }) => {
        const own = /custom/i.test(k) || f.title === 'Other', // “自己写”那一栏
          name = uid + k,
          head = own ? null : h('legend', null, f.description || f.title || (fields.length > 1 ? k : ''));
        if (list.length)
          return h(
            'fieldset',
            null,
            head,
            list.map(o =>
              h(
                'label.opt',
                null,
                h('input', {
                  type: many ? 'checkbox' : 'radio',
                  name,
                  value: o.value,
                  checked: [f.default].flat().includes(o.value),
                }),
                h(
                  'span',
                  null,
                  h('b', null, o.title),
                  o.text && h('small', null, o.text),
                  o.preview && h('pre.tout', null, o.preview),
                ),
              ),
            ),
          );
        if (f.type === 'boolean')
          return h(
            'label.opt',
            null,
            h('input', { type: 'checkbox', name, checked: !!f.default }),
            h('span', null, h('b', null, f.title || k), f.description && h('small', null, f.description)),
          );
        return h(
          'fieldset',
          null,
          head,
          h('input', {
            type: ['number', 'integer'].includes(f.type) ? 'number' : 'text',
            name,
            value: f.default ?? '',
            placeholder: own ? _`也可以自己写` : '',
            'aria-label': own ? _`自己写` : f.title || k,
          }),
        );
      }),
    ),
    give = () => {
      const content = {};
      for (const { k, f, list, many, must } of fields) {
        const all = [...form.elements].filter(x => x.name === uid + k);
        if (list.length) {
          const v = all.filter(x => x.checked).map(x => list.find(o => String(o.value) === x.value).value);
          if (v.length) content[k] = many ? v : v[0];
        } else if (f.type === 'boolean') content[k] = all[0].checked;
        else if (all[0].value.trim())
          content[k] = ['number', 'integer'].includes(f.type) ? +all[0].value : all[0].value.trim();
        if (must && content[k] === undefined) {
          all[0].focus();
          return toast(_`还有没回答的问题`);
        }
      }
      if (!Object.keys(content).length) return toast(_`先选一个，或者自己写一句`);
      reply({ action: 'accept', content });
    };
  const card = h(
    'section.ask',
    { role: 'alertdialog', 'aria-label': _`它有问题问你` },
    h('header', null, h('i', null, icon('talk')), h('b', null, _`它有问题问你`)),
    h('div.askbody', null, h('p', null, p.message), form),
    h(
      'div.askrow',
      null,
      h('button.main', { onclick: give }, _`回答`),
      h('button.no', { onclick: () => reply({ action: 'decline' }) }, _`跳过`),
    ),
  );
  return card;
}

// ---------- 选模式、模型 ----------
const flat = o => (o.options || []).flatMap(x => (x.options ? x.options : [x]));
const nameOf = o => {
  const x = flat(o).find(x => x.value === o.currentValue);
  return (x && (o.category === 'model' || o.id === 'model' ? modelName(x) : x.name)) || String(o.currentValue);
};
const ORDER = ['mode', 'model', 'thought_level'];
function pickers(s) {
  // 各家给的顺序不一样，统一成：模式、模型、思考
  const at = o => Math.max(ORDER.indexOf(o.category), ORDER.indexOf(o.id)),
    seen = s.options.filter(o => at(o) >= 0).sort((a, b) => at(a) - at(b)),
    rest = s.options.filter(o => !seen.includes(o)),
    set = (o, v) => attempt(() => option(s, o, v));
  const one = o => {
    const b = h(
      'button.cpick' +
        (o.category === 'model' || o.id === 'model' ? '.wide' : '') +
        (/bypass|yolo|full|danger/i.test(o.currentValue) && o.category === 'mode' ? '.hot' : ''),
      {
        title: `${o.name}${o.description ? '\n' + o.description : ''}`,
        'aria-haspopup': 'menu',
        onclick: () =>
          menu(b, [
            flat(o).length > 8 && { find: _`找一个` },
            ...o.options.flatMap(x => [
              x.options && { head: x.name },
              ...(x.options || [x]).map(v => ({
                text: v.name,
                sub: v.description,
                on: v.value === o.currentValue,
                run: () => set(o, v.value),
              })),
            ]),
          ]),
      },
      o.category === 'thought_level' && icon('think'), // 只写一个“深”字看不出说的是什么
      h('span', null, nameOf(o)),
      icon('down'),
    );
    return b;
  };
  const more =
    rest.length > 0 &&
    iconButton('gear', _`更多选项`, e =>
      menu(
        e.currentTarget,
        rest.flatMap(o =>
          o.type === 'boolean'
            ? [{ text: o.name, sub: o.description, on: !!o.currentValue, run: () => set(o, !o.currentValue) }]
            : [
                { head: o.name },
                ...flat(o).map(v => ({
                  text: v.name,
                  sub: v.description,
                  on: v.value === o.currentValue,
                  run: () => set(o, v.value),
                })),
              ],
        ),
      ),
    );
  return [...seen.map(one), more].filter(Boolean);
}

// ---------- 输入框本体 ----------
// 常说的话：存在本机，所有项目都能用
const phrases = () => store.get('phrases') || [];
const TEXTY = /^(text\/|application\/(json|xml|yaml|toml|javascript|x-sh))/,
  NAMED =
    /\.(txt|md|log|csv|json|ya?ml|toml|ini|cfg|conf|xml|c|cc|cpp|h|hpp|py|js|ts|rs|go|java|cs|sh|bat|ps1|cmake|sql|proto|launch|urdf|xacro)$/i;
// on: {sent(真正收到的对话), rewrite(第几轮, 新的话)}
export function composer(s, on) {
  const area = h('textarea', {
      rows: 1,
      value: s.draft.text,
      'aria-label': _`写给 AI`,
      spellcheck: false,
    }),
    refs = h('div.refs'),
    asks = h('div.askbox'),
    left = h('div.askmore', { hidden: true }),
    plan = planBar(),
    line = h('div.queue'),
    again = h('div.rewrite', { hidden: true }),
    picks = h('div.cpicks'),
    gauge = h('button.gauge', { hidden: true, onclick: () => usage() }),
    leave = h('button.ctrust', { 'aria-haspopup': 'menu', onclick: () => pickTrust() }),
    go = h('button.cgo'),
    hint = h('div.chint', { hidden: true, role: 'listbox' }),
    file = h('input', {
      type: 'file',
      accept: 'image/png,image/jpeg,image/webp,image/gif',
      multiple: true,
      hidden: true,
      onchange: () => {
        addPics([...file.files]);
        file.value = '';
      },
    });
  const grow = () => {
    area.style.height = '0';
    area.style.height = Math.min(area.scrollHeight, innerHeight * 0.36) + 'px';
  };
  const drawRefs = () => {
    refs.replaceChildren(
      ...s.draft.files.map((f, k) =>
        h(
          'span' + (f.data ? '.pic' : ''),
          { title: f.path || f.name },
          f.data
            ? h('img', { src: `data:${f.mimeType};base64,${f.data}`, alt: '' })
            : f.step
              ? icon('canvas')
              : f.block?.type === 'image'
                ? icon('clip')
                : fileIcon(f.path || f.name),
          !f.data && f.name,
          h(
            'button',
            {
              'aria-label': _`去掉 ${f.name}`,
              onclick: () => {
                s.draft.files.splice(k, 1);
                drawRefs();
              },
            },
            icon('close'),
          ),
        ),
      ),
    );
    refs.hidden = !s.draft.files.length;
    keepDraft(s);
    drawGo();
  };
  const addRef = f => {
    if (!s.draft.files.some(x => (x.path || x.text) === (f.path || f.text) && !x.data)) s.draft.files.push(f);
    drawRefs();
  };
  // 拖进来、贴进来的：图片直接带上，文字文件带上内容（网页拿不到它在电脑上的位置）
  const addPics = list =>
    attempt(async () => {
      for (const f of list) {
        if (!PICS.test(f.type)) {
          if (!(TEXTY.test(f.type) || NAMED.test(f.name)) || f.size > 256 << 10) {
            toast(_`${f.name} 不能直接拖进来，用回形针里的“电脑上的文件”`, { bad: true });
            continue;
          }
          s.draft.files.push({ name: f.name, body: await f.text(), mimeType: f.type || 'text/plain' });
          continue;
        }
        if (f.size > 8 << 20) {
          toast(_`${f.name} 超过 8 MB，太大了`, { bad: true });
          continue;
        }
        s.draft.files.push({ name: f.name || _`图片`, mimeType: f.type, data: await toBase64(f) });
      }
      drawRefs();
    });

  const attach = e =>
    menu(e.currentTarget, [
      { icon: 'at', text: _`项目里的文件、函数、画布步骤`, right: '@', run: typeAt },
      { icon: 'file', text: _`电脑上的文件…`, sub: _`告诉它在哪，它自己去读`, run: outside },
      { icon: 'clip', text: _`图片…`, sub: _`也可以直接粘贴、拖进来`, run: () => file.click() },
    ]);
  const outside = () =>
    attempt(async () => {
      const got = await pickFile({ multiple: true, title: _`选要给它看的文件` });
      for (const p of [got].flat().filter(Boolean)) {
        const q = short(p);
        addRef(
          app.files.includes(q)
            ? fileRef(q)
            : { path: p.replace(/\\/g, '/'), name: baseName(p.replace(/\\/g, '/')), far: true },
        );
      }
      area.focus();
    });
  const typeAt = () => {
    area.focus();
    area.setRangeText(
      /(^|\s)$/.test(area.value.slice(0, area.selectionStart)) ? '@' : ' @',
      area.selectionStart,
      area.selectionEnd,
      'end',
    );
    area.oninput();
  };
  const say = e => {
    const list = phrases(),
      now = area.value.trim();
    menu(e.currentTarget, [
      list.length > 8 && { find: _`找一句` },
      ...list.map(t => ({ text: t, run: () => insert(t) })),
      !list.length && { head: _`把常说的话存在这里，点一下就填进来` },
      { sep: true },
      {
        icon: 'plus',
        text: _`存下现在写的这句`,
        sub: !now && _`先在输入框里写好`,
        off: !now || list.includes(now),
        run: () => {
          store.set('phrases', [now, ...list].slice(0, 40));
          toast(_`存好了，点书签图标就能用`);
        },
      },
      list.length > 0 && {
        icon: 'trash',
        text: _`删掉一句…`,
        run: () =>
          menu(more, [
            { head: _`点一下就删掉` },
            ...list.map(t => ({
              icon: 'close',
              text: t,
              run: () =>
                store.set(
                  'phrases',
                  phrases().filter(x => x !== t),
                ),
            })),
          ]),
      },
    ]);
  };
  const insert = t => {
    const a = area.value;
    area.value = s.draft.text = a.trim() ? a.replace(/\s*$/, '\n') + t : t;
    keepDraft(s);
    grow();
    drawGo();
    area.focus();
  };
  // 它要动手时问不问你。每个 Agent 各记各的，后台管着，对话开着时换也马上算数
  const pickTrust = () => {
    const id = s.chat.agent,
      on = !!agentOf(id)?.trust,
      to = v => () => v !== on && attempt(() => trust(id, v));
    menu(leave, [
      { head: _`${agentName(id)} 要跑命令、改文件时` },
      { icon: 'shield', text: _`每次问我`, sub: _`你点头它才动手`, on: !on, run: to(false) },
      { icon: 'bolt', text: _`全部允许`, sub: _`不再弹出来，直接同意。它向你提的问题照样问`, on, run: to(true) },
    ]);
  };
  const drawTrust = () => {
    const a = agentOf(s.chat.agent),
      on = !!a?.trust;
    leave.hidden = !a;
    if (leave.on === on) return;
    leave.on = on;
    leave.classList.toggle('open', on);
    leave.replaceChildren(icon(on ? 'bolt' : 'shield'), h('span', null, on ? _`全部允许` : _`每次问我`), icon('down'));
    leave.title = on ? _`它要跑命令、改文件都直接同意，不再问你` : _`它要跑命令、改文件时先问你`;
  };
  // 用了多少：点开看明细
  const usage = () => {
    const u = s.usage,
      k = s.chat.tokens || {},
      small = s.commands.find(c => c.name === 'compact');
    menu(gauge, [
      { head: _`它的记忆装了 ${Math.round((u.used / u.size) * 100)}%` },
      { note: `${tokens(u.used)} / ${tokens(u.size)}`, sub: _`装满之前它会自己压缩前面的内容` },
      k.total > 0 && { head: _`这个对话一共用了` },
      k.total > 0 && {
        note: `${tokens(k.total)} tokens`,
        sub: _`输入 ${tokens(k.input || 0)}，输出 ${tokens(k.output || 0)}，读缓存 ${tokens(k.cache_read || 0)}`,
      },
      small && { sep: true },
      small && {
        icon: 'squeeze',
        text: _`现在就压缩`,
        sub: _`腾出空间，前面的细节可能记不全`,
        off: busy(s),
        run: () => attempt(() => send(s, [{ type: 'text', text: '/compact' }])),
      },
    ]);
  };

  // 光标前面正打着 @xxx 或 /xxx 时，弹出能选的
  let list = [],
    at = 0,
    span = null;
  const close = () => {
    hint.hidden = true;
    span = null;
  };
  const find = () => {
    const left = area.value.slice(0, area.selectionStart),
      m = /(^|\s)([@/])([^\s@]*)$/.exec(left);
    if (!m || (m[2] === '/' && left.length !== m[0].trimStart().length)) return close();
    const q = m[3].toLowerCase();
    if (m[2] === '/')
      list = s.commands
        .filter(c => c.name.toLowerCase().includes(q))
        .slice(0, 30)
        .map(c => ({ ic: icon('bolt'), text: '/' + c.name, sub: c.description, put: '/' + c.name + ' ' }));
    else {
      const picked = canvas.pickedNow,
        step = picked?.type === 'step' && stepOf(picked.id),
        cur = app.where.type === 'file' && app.where.path;
      list = [
        step && !q && { ic: icon('canvas'), text: step.name, sub: _`画布上选中的`, ref: step },
        cur && !q && { ic: fileIcon(cur), text: baseName(cur), sub: _`正在看的文件`, ref: fileRef(cur) },
        ...rank(app.files, q).map(p => ({ ic: fileIcon(p), text: baseName(p), sub: dirName(p), ref: fileRef(p) })),
        ...app.graph.functions
          .filter(f => q && f.title.toLowerCase().includes(q))
          .slice(0, 6)
          .map(f => ({
            ic: icon('fn'),
            text: f.title,
            sub: f.file,
            ref: { ...fileRef(f.file), name: f.title, line: f.line },
          })),
      ].filter(Boolean);
    }
    if (!list.length) return close();
    at = 0;
    span = [area.selectionStart - m[3].length - 1, area.selectionStart];
    hint.replaceChildren(
      ...list.map((x, k) =>
        h(
          'button',
          {
            type: 'button',
            role: 'option',
            tabIndex: -1,
            onpointerdown: e => {
              e.preventDefault();
              at = k;
              choose();
            },
          },
          x.ic,
          h('b', null, x.text),
          x.sub && h('small', null, x.sub),
        ),
      ),
    );
    if (hint.hidden) {
      hint.hidden = false;
      enter(hint, 0, 6, 150);
    }
    light();
  };
  const light = () =>
    [...hint.children].forEach((b, k) => {
      b.classList.toggle('on', k === at);
      if (k === at) b.scrollIntoView({ block: 'nearest' });
    });
  const choose = () => {
    const x = list[at];
    area.setRangeText(x.put || '', span[0], span[1], 'end');
    if (x.ref) addRef(x.ref);
    close();
    s.draft.text = area.value;
    grow();
    area.focus();
  };

  const fire = () =>
    attempt(async () => {
      const t = area.value.trim(),
        files = s.draft.files;
      if (!t && !files.length) return;
      const blocks = files.map(f =>
        f.data
          ? { type: 'image', mimeType: f.mimeType, data: f.data }
          : f.block // 重新问的时候带回来的，原样发
            ? f.block
            : f.body
              ? { type: 'resource', resource: { uri: uriOf(f.name), mimeType: f.mimeType, text: f.body } }
              : f.step
                ? { type: 'text', text: f.text }
                : {
                    type: 'resource_link',
                    uri: f.far ? uriOf(f.path) : uri(f.path) + (f.line ? '#L' + f.line : ''),
                    name: f.name,
                  },
      );
      if (t) blocks.push({ type: 'text', text: t });
      const old = s.rewrite;
      s.draft = { text: '', files: [] };
      s.rewrite = null;
      area.value = '';
      grow();
      drawRefs();
      drawAgain();
      close();
      try {
        on.sent(old ? await on.rewrite(old.turn, blocks) : await send(s, blocks));
      } catch (e) {
        // 没发出去：把写的字还给用户
        if (!area.value) {
          s.draft = { text: t, files };
          s.rewrite = old;
          area.value = t;
          grow();
          drawRefs();
          drawAgain();
        }
        throw e;
      }
    });
  // 正在改以前说过的话
  const drawAgain = () => {
    const x = s.rewrite;
    if (!x) return reveal(again, false);
    again.replaceChildren(
      icon('pen'),
      h('span', null, _`改第 ${x.turn + 1} 句，发出去会分出一个新对话，原来的留着`),
      iconButton('close', _`不改了`, () => {
        s.rewrite = null;
        s.draft = { text: '', files: [] };
        area.value = '';
        grow();
        drawRefs();
        drawAgain();
      }),
    );
    reveal(again);
  };
  const drawGo = () => {
    const has = !!area.value.trim() || s.draft.files.length > 0,
      run = busy(s);
    go.className = 'cgo' + (run && !has ? ' halt' : '');
    go.title = run && !has ? _`停下` : run ? _`排队，等它做完这一轮再发` : _`发送  Enter`;
    go.setAttribute('aria-label', go.title);
    go.disabled = !run && !has;
    go.replaceChildren(icon(run && !has ? 'stop' : 'send'));
    go.onclick = () => (run && !has ? attempt(() => stop(s)) : fire());
  };
  let saving = 0;
  area.oninput = () => {
    s.draft.text = area.value;
    clearTimeout(saving);
    saving = setTimeout(() => keepDraft(s), 300);
    grow();
    find();
    drawGo();
  };
  area.onblur = () => setTimeout(close, 120);
  area.onkeydown = e => {
    if (e.isComposing) return;
    if (!hint.hidden) {
      const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (d) {
        e.preventDefault();
        at = (at + d + list.length) % list.length;
        return light();
      }
      if (['Enter', 'Tab'].includes(e.key)) {
        e.preventDefault();
        return choose();
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        return close();
      }
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      fire();
    }
    if (e.key === 'Escape' && busy(s) && !area.value) {
      e.preventDefault();
      e.stopPropagation();
      attempt(() => stop(s));
    }
  };
  area.onpaste = e => {
    const got = [...e.clipboardData.files];
    if (!got.length) return;
    e.preventDefault();
    addPics(got);
  };
  const more = iconButton('phrase', _`常说的话`, say);
  const box = h(
    'div.cbox',
    {
      ondragover: e => {
        e.preventDefault();
        box.classList.add('over');
      },
      ondragleave: e => !box.contains(e.relatedTarget) && box.classList.remove('over'),
      ondrop: e => {
        e.preventDefault();
        box.classList.remove('over');
        addPics([...e.dataTransfer.files]);
      },
      onpointerdown: e => {
        if (e.target === box) {
          e.preventDefault();
          area.focus();
        }
      },
    },
    refs,
    area,
    h('div.crow', null, iconButton('plus', _`加文件、图片`, attach), more, picks, go),
    file,
  );
  const el = h(
    'footer.composer',
    null,
    left,
    asks,
    plan.el,
    line,
    h('div.chold', null, hint, again, box, h('div.cunder', null, leave, gauge)),
  );
  let sig = '',
    lined = '';
  const cards = new Map();
  // 按住一行上下拖，换发送的顺序
  let held = null;
  const drag = (e, q) => {
    if (e.button || e.target.closest('button') || s.queue.length < 2) return;
    e.preventDefault();
    held = q;
    drawLine();
    const move = m => {
        const k = s.queue.indexOf(q),
          rows = [...line.querySelectorAll('.qrow[data-key]')],
          // 用排版位置算，不受滑动动画影响
          y0 = line.getBoundingClientRect().top - (rows[0]?.offsetTop || 0),
          to = rows.findIndex((r, i) => {
            const mid = y0 + r.offsetTop + r.offsetHeight / 2;
            return i < k ? m.clientY < mid : i > k && m.clientY > mid;
          });
        if (k < 0) return end(); // 拖着的时候它已经发出去了
        if (to < 0) return;
        s.queue.splice(to, 0, s.queue.splice(k, 1)[0]);
        drawLine();
      },
      end = () => {
        held = null;
        drawLine();
        removeEventListener('pointermove', move);
        removeEventListener('pointerup', end);
        removeEventListener('pointercancel', end);
      };
    addEventListener('pointermove', move);
    addEventListener('pointerup', end);
    addEventListener('pointercancel', end);
  };
  // 排着队的话：能改、能插到最前面马上发、能不要
  const drawLine = () => {
    line.classList.toggle('many', s.queue.length > 1);
    const now = s.queue.map(q => (q.key ||= ++keys)).join() + (held?.key || '');
    if (now === lined) return;
    lined = now;
    glide(el, '[data-key]', 'key', () =>
      line.replaceChildren(
        ...s.queue.map((q, k) =>
          h(
            'div.qrow' + (q === held ? '.held' : ''),
            { 'data-key': q.key, onpointerdown: e => drag(e, q) },
            icon('clock'),
            h(
              'span',
              { title: wordsIn(q.blocks) + (s.queue.length > 1 ? '\n' + _`拖动可以换顺序` : '') },
              wordsIn(q.blocks) || _`图片`,
            ),
            iconButton('pen', _`拿回来改`, () => {
              s.queue.splice(k, 1);
              const t = wordsIn(q.blocks);
              s.draft.files.push(...q.blocks.filter(b => b.type !== 'text').map(refOf));
              insert(t);
              drawRefs();
              drawLine();
            }),
            iconButton('send', busy(s) ? _`停下手上的，马上发这句` : _`马上发`, () => attempt(() => hurry(s, k))),
            iconButton('close', _`不发了`, () => {
              s.queue.splice(k, 1);
              drawLine();
            }),
          ),
        ),
      ),
    );
  };
  return {
    el,
    area,
    focus: () => area.focus(),
    fill(t) {
      area.value = s.draft.text = t;
      keepDraft(s);
      grow();
      drawGo();
      area.focus();
    },
    quote(t) {
      insert(
        t
          .split('\n')
          .map(l => '> ' + l)
          .join('\n') + '\n\n',
      );
      area.setSelectionRange(area.value.length, area.value.length);
    },
    // 把说过的话拿回来改；发出去时从它前面分出一个新对话
    rewrite(turn, blocks) {
      s.rewrite = { turn };
      s.draft = { text: wordsIn(blocks), files: blocks.filter(b => b.type !== 'text').map(refOf) };
      area.value = s.draft.text;
      grow();
      drawRefs();
      drawAgain();
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    },
    sync() {
      // 问你的事：一次只看一件，答完再出下一件
      const first = s.asks[0];
      for (const [req, c] of cards)
        if (req !== first?.req) {
          c.inert = true;
          reveal(c, false, () => c.remove());
          cards.delete(req);
        }
      if (first && !cards.has(first.req)) {
        const c = (first.method === 'session/request_permission' ? permission : question)(s, first);
        cards.set(first.req, c);
        c.hidden = true;
        c.dataset.key = 'ask';
        asks.append(c);
        reveal(c);
      }
      left.hidden = s.asks.length < 2;
      left.textContent = _`答完这件，后面还有 ${s.asks.length - 1} 件`;
      plan.set(s);
      drawLine();
      const now = JSON.stringify(s.options);
      if (now !== sig) {
        sig = now;
        picks.replaceChildren(...pickers(s));
        picks.hidden = !picks.childElementCount;
      }
      drawTrust();
      const u = s.usage,
        part = u?.size ? u.used / u.size : 0,
        full = Math.max(1, Math.round(part * 100));
      gauge.hidden = !part;
      gauge.style.setProperty('--part', full + '%');
      if (gauge.textContent !== full + '%') gauge.replaceChildren(h('i'), full + '%');
      gauge.classList.toggle('hot', part > 0.8);
      gauge.title = u ? _`它的记忆装了多少：${u.used.toLocaleString()} / ${u.size.toLocaleString()}` : '';
      area.placeholder = s.fresh
        ? _`想做什么？@ 引用文件，/ 用命令`
        : busy(s)
          ? _`接着写，会排队发给它`
          : _`写给它。@ 引用文件，/ 用命令`;
      drawGo();
    },
    ready() {
      grow();
      drawRefs();
      drawAgain();
    },
  };
}
let keys = 0;
// 说过的话里带的图片、文件，拿回来还是那一份
const refOf = b =>
  b.type === 'image' && b.data
    ? { name: _`图片`, mimeType: b.mimeType, data: b.data }
    : {
        name: b.name || (b.type === 'image' ? _`图片` : baseName(b.uri || b.resource?.uri || '')),
        text: b.path || b.uri || b.name,
        block: b,
      };

// ---------- 引用 ----------
const fileRef = p => ({ path: p, name: baseName(p) });
export function stepOf(id) {
  for (const f of app.graph.functions) {
    const look = list => {
      for (const x of list || []) {
        if (x.id === id) return x;
        const y = look(x.yes) || look(x.no) || look(x.body);
        if (y) return y;
      }
    };
    const x = look(f.steps);
    if (x)
      return {
        step: true,
        name: x.t,
        text: _`说的是画布上 ${f.title} 里的这一步：「${x.t}」（${f.file}${x.line ? ':' + x.line : ''}，步骤 ${x.id}）`,
      };
  }
}
function rank(files, q) {
  if (!q) return files.slice(0, 8);
  const hit = [];
  for (const p of files) {
    const n = baseName(p).toLowerCase(),
      k = n.startsWith(q) ? 0 : n.includes(q) ? 1 : p.toLowerCase().includes(q) ? 2 : -1;
    if (k >= 0) hit.push([k, p.length, p]);
  }
  return hit
    .sort((a, b) => a[0] - b[0] || a[1] - b[1])
    .slice(0, 12)
    .map(x => x[2]);
}
