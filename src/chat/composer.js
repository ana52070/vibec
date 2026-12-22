// 输入框：打字、贴图、@ 引用、/ 命令、模式和模型。上面压着它问你的事。
import { api } from '../api.js';
import { app, attempt } from '../app.js';
import { canvas } from '../canvas.js';
import { _ } from '../i18n.js';
import { fileIcon } from '../icons.js';
import { menu } from '../nav.js';
import { $, baseName, dirName, enter, h, icon, iconButton, toast } from '../ui.js';
import { answer, busy, option, optionName, send, start, stop } from './store.js';
import { command, diffBox, fieldsOf, kindOf, titleOf } from './view.js';

const PICS = /^image\/(png|jpeg|webp|gif)$/;
const toBase64 = file =>
  new Promise((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(r.result.slice(r.result.indexOf(',') + 1));
    r.onerror = no;
    r.readAsDataURL(file);
  });
const uri = p => 'file:///' + encodeURI((app.root + '/' + p).replace(/\\/g, '/').replace(/^\/+/, ''));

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
  const order = ['allow_once', 'allow_always', 'reject_always', 'reject_once'],
    options = [...a.params.options].sort((x, y) => order.indexOf(x.kind) - order.indexOf(y.kind)),
    main = options.find(o => o.kind === 'allow_once') || options[0];
  // 有好几个同类选项时，名字里才有区别，用它自己的名字
  const label = o => (options.filter(x => x.kind === o.kind).length > 1 ? o.name : optionName(o));
  const card = h(
    'section.ask',
    { role: 'alertdialog', 'aria-label': _`要你同意` },
    h('header', null, icon('shield'), h('b', null, _`要你同意`), h('span', null, kindOf(it)[1])),
    h(
      'div.askbody',
      null,
      cmd ? h('pre.tout', null, cmd) : h('p', null, titleOf(it)),
      diffs.map(diffBox),
      !cmd && !diffs.length && words.map(w => h('pre.tout', null, w.slice(0, 4000))),
    ),
    h(
      'div.askrow',
      null,
      options.map(o => h('button' + (o === main ? '.main' : ''), { title: o.name, onclick: done(o) }, label(o))),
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
      h('header', null, icon('globe'), h('b', null, _`要打开网页`), h('span', null, host)),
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
        h('button', { onclick: () => reply({ action: 'decline' }) }, _`不打开`),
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
    h('header', null, icon('talk'), h('b', null, _`它有问题问你`)),
    h('div.askbody', null, h('p', null, p.message), form),
    h(
      'div.askrow',
      null,
      h('button.main', { onclick: give }, _`回答`),
      h('button', { onclick: () => reply({ action: 'decline' }) }, _`跳过`),
    ),
  );
  return card;
}

// ---------- 选模式、模型 ----------
const flat = o => (o.options || []).flatMap(x => (x.options ? x.options : [x]));
const nameOf = o => flat(o).find(x => x.value === o.currentValue)?.name || String(o.currentValue);
const ICON = { mode: 'shield', model: 'robot', thought_level: 'think' };
function pickers(s) {
  // 各家给的顺序不一样，统一成：模式、模型、思考
  const order = Object.keys(ICON),
    at = o => Math.max(order.indexOf(o.category), order.indexOf(o.id)),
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
          menu(
            b,
            o.options.flatMap(x => [
              x.options && { head: x.name },
              ...(x.options || [x]).map(v => ({
                text: v.name,
                sub: v.description,
                on: v.value === o.currentValue,
                run: () => set(o, v.value),
              })),
            ]),
          ),
      },
      icon(ICON[o.category] || ICON[o.id]),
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
export function composer(s, sent) {
  const area = h('textarea', {
      rows: 1,
      value: s.draft.text,
      'aria-label': _`写给 AI`,
      spellcheck: false,
    }),
    refs = h('div.refs'),
    asks = h('div.askbox'),
    line = h('div.queue'),
    picks = h('div.cpicks'),
    gauge = h('span.gauge'),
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
              : fileIcon(f.path),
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
    drawGo();
  };
  const addRef = f => {
    if (!s.draft.files.some(x => (x.path || x.text) === (f.path || f.text) && !x.data)) s.draft.files.push(f);
    drawRefs();
  };
  const addPics = list =>
    attempt(async () => {
      for (const f of list) {
        if (!PICS.test(f.type)) continue;
        if (f.size > 8 << 20) {
          toast(_`${f.name} 超过 8 MB，太大了`, { bad: true });
          continue;
        }
        s.draft.files.push({ name: f.name || _`图片`, mimeType: f.type, data: await toBase64(f) });
      }
      drawRefs();
    });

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
    hint.hidden = false;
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
          : f.step
            ? { type: 'text', text: f.text }
            : { type: 'resource_link', uri: uri(f.path) + (f.line ? '#L' + f.line : ''), name: f.name },
      );
      if (t) blocks.push({ type: 'text', text: t });
      s.draft = { text: '', files: [] };
      area.value = '';
      grow();
      drawRefs();
      close();
      sent();
      try {
        await send(s, blocks);
      } catch (e) {
        // 没发出去：把写的字还给用户
        if (!area.value) {
          s.draft = { text: t, files };
          area.value = t;
          grow();
          drawRefs();
        }
        throw e;
      }
    });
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
  area.oninput = () => {
    s.draft.text = area.value;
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
    const pics = [...e.clipboardData.files].filter(f => PICS.test(f.type));
    if (!pics.length) return;
    e.preventDefault();
    addPics(pics);
  };
  const box = h(
    'div.cbox',
    {
      ondragover: e => e.preventDefault(),
      ondrop: e => {
        e.preventDefault();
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
    h(
      'div.crow',
      null,
      iconButton('at', _`引用文件或画布上的步骤`, () => {
        area.focus();
        area.setRangeText(
          /(^|\s)$/.test(area.value.slice(0, area.selectionStart)) ? '@' : ' @',
          area.selectionStart,
          area.selectionEnd,
          'end',
        );
        area.oninput();
      }),
      iconButton('clip', _`加图片，也可以直接粘贴`, () => file.click()),
      picks,
      gauge,
      go,
    ),
    file,
  );
  const el = h('footer.composer', null, asks, line, h('div.chold', null, hint, box));
  let sig = '';
  const cards = new Map();
  return {
    el,
    focus: () => area.focus(),
    fill(t) {
      area.value = s.draft.text = t;
      grow();
      drawGo();
      area.focus();
    },
    sync() {
      // 问你的事
      for (const [req, c] of cards)
        if (!s.asks.some(a => a.req === req)) {
          c.remove();
          cards.delete(req);
        }
      for (const a of s.asks)
        if (!cards.has(a.req)) {
          const c = (a.method === 'session/request_permission' ? permission : question)(s, a);
          cards.set(a.req, c);
          asks.append(c);
          enter(c, 0, 8);
        }
      // 排着队的话
      line.replaceChildren(
        ...s.queue.map((q, k) =>
          h(
            'div',
            null,
            icon('clock'),
            h('span', null, q.blocks.find(b => b.type === 'text')?.text || _`图片`),
            iconButton('close', _`不发了`, () => {
              s.queue.splice(k, 1);
              line.children[k].remove();
            }),
          ),
        ),
      );
      const now = JSON.stringify(s.options);
      if (now !== sig) {
        sig = now;
        picks.replaceChildren(...pickers(s));
      }
      const u = s.usage,
        part = u?.size ? u.used / u.size : 0;
      gauge.hidden = !part;
      gauge.textContent = Math.max(1, Math.round(part * 100)) + '%';
      gauge.classList.toggle('hot', part > 0.8);
      gauge.title = u ? _`这个对话占了它记忆的多少：${u.used.toLocaleString()} / ${u.size.toLocaleString()}` : '';
      area.placeholder = busy(s) ? _`接着写，会排队发给它` : _`写给它。@ 引用文件，/ 用命令`;
      drawGo();
    },
    ready() {
      grow();
      drawRefs();
    },
    start: () => attempt(() => start(s)),
  };
}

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
