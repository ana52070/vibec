// 输入提示、悬停说明、转到定义。都是按名字在项目里查，不分析类型，所以快，也不用另装东西。
import { _ } from './i18n.js';
import { snippetCompletion } from '@codemirror/autocomplete';
import { syntaxTree } from '@codemirror/language';
import { StateEffect, StateField } from '@codemirror/state';
import { Decoration, EditorView, hoverTooltip } from '@codemirror/view';
import { app, go } from './app.js';
import { paint } from './paint.js';
import { foreign, loadSymbols, named, symbols, targets } from './symbols.js';
import { baseName, h, hub, icon, toast } from './ui.js';

const snip = (label, detail, text) => snippetCompletion(text, { label, detail, type: 'snippet', boost: 2 });
const words = s => s.split(' ').map(label => ({ label, type: 'keyword', boost: -1 }));
const LANG = {
  cpp: [
    ...words(
      'alignas auto bool break case catch char class const constexpr const_cast continue decltype default delete do double dynamic_cast else enum explicit extern false final float for friend if inline int long mutable namespace new noexcept nullptr operator override private protected public reinterpret_cast return short signed sizeof static static_assert static_cast struct switch template this throw true try typedef typename union unsigned using virtual void volatile while size_t uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t',
    ),
    snip('for', _`按下标循环`, 'for (${size_t} ${i} = 0; ${i} < ${n}; ++${i}) {\n    ${}\n}'),
    snip('forr', _`逐个取`, 'for (const auto& ${x} : ${list}) {\n    ${}\n}'),
    snip('if', _`判断`, _`if (\${条件}) {\n    \${}\n}`),
    snip('ife', _`判断，带否则`, _`if (\${条件}) {\n    \${}\n} else {\n    \n}`),
    snip('while', _`循环`, _`while (\${条件}) {\n    \${}\n}`),
    snip(
      'switch',
      _`分情况`,
      _`switch (\${值}) {\n    case \${1}:\n        \${}\n        break;\n    default:\n        break;\n}`,
    ),
    snip('try', _`接住异常`, 'try {\n    ${}\n} catch (const std::exception& e) {\n    \n}'),
    snip('class', _`类`, 'class ${Name} {\npublic:\n    ${}\n\nprivate:\n};'),
    snip('struct', _`结构体`, 'struct ${Name} {\n    ${}\n};'),
    snip('lock', _`上锁`, 'std::lock_guard<std::mutex> ${lock}(${mutex_});'),
    snip('once', _`头文件只引一次`, '#pragma once\n\n${}'),
  ],
  py: [
    ...words(
      'and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return self True try while with yield print len range enumerate str int float list dict set tuple open',
    ),
    snip('def', _`函数`, 'def ${name}(${}):\n    pass'),
    snip('class', _`类`, 'class ${Name}:\n    def __init__(self):\n        ${}'),
    snip('for', _`循环`, 'for ${x} in ${list}:\n    ${}'),
    snip('try', _`接住异常`, 'try:\n    ${}\nexcept Exception as e:\n    raise'),
    snip('with', _`打开文件`, 'with open(${path}, encoding="utf-8") as f:\n    ${}'),
    snip('main', _`直接运行时`, 'if __name__ == "__main__":\n    ${main()}'),
  ],
  js: [
    ...words(
      'async await break case catch class const continue default delete do else export extends false finally for from function if import in instanceof let new null of return static super switch this throw true try typeof undefined var void while yield',
    ),
    snip('fn', _`函数`, 'function ${name}(${}) {\n    \n}'),
    snip('for', _`逐个取`, 'for (const ${x} of ${list}) {\n    ${}\n}'),
    snip('if', _`判断`, _`if (\${条件}) {\n    \${}\n}`),
    snip('try', _`接住异常`, 'try {\n    ${}\n} catch (e) {\n    \n}'),
  ],
};
export const family = p =>
  /\.(c|cc|cpp|cxx|h|hh|hpp|hxx|ino)$/i.test(p)
    ? 'cpp'
    : /\.py$/i.test(p)
      ? 'py'
      : /\.(m?js|tsx?|jsx|vue)$/i.test(p)
        ? 'js'
        : '';
const KIND = {
  fn: 'function',
  method: 'method',
  class: 'class',
  struct: 'class',
  enum: 'enum',
  const: 'constant',
  var: 'variable',
  type: 'type',
};
export const KIND_NAME = {
  fn: _`函数`,
  method: _`成员函数`,
  class: _`类`,
  struct: _`结构体`,
  enum: _`枚举`,
  const: _`常量`,
  var: _`变量`,
  type: _`类型`,
};
const option = s => ({
  label: s.name,
  type: KIND[s.kind] || 'text',
  detail: s.owner || baseName(s.path),
  info: () => h('div.cinfo', null, code(s.sig || s.name), h('small', null, `${s.path}:${s.line}`)),
  boost: foreign(s.path) ? -3 : s.kind === 'var' ? 0 : 1,
});
const code = t => {
  const c = h('code');
  c.innerHTML = paint(t).join('\n');
  return c;
};
const once = list => {
  const seen = new Set();
  return list.filter(o => !seen.has(o.label) && seen.add(o.label));
};

// 点或者箭头前面那个变量是什么类型：往上找它的声明
function typeOf(v, text) {
  if (v === 'this') return [...text.matchAll(/^[^\n/#]*?\b(\w+)::~?\w+\s*\(/gm)].pop()?.[1] || '';
  const m = [
    ...text.matchAll(
      new RegExp(
        `\\b([A-Za-z_]\\w*)(?:<\\s*(?:const\\s+)?([A-Za-z_][\\w:]*)[^;{}()]*>)?(?:\\s*[&*]+\\s*|\\s+)${v}\\b`,
        'g',
      ),
    ),
  ]
    .filter(m => !/^(return|new|delete|else|case|goto|using|namespace|typename)$/.test(m[1]))
    .pop();
  if (!m) return '';
  return (/_ptr$|^(optional|vector|deque|queue)$/.test(m[1]) ? m[2] || '' : m[1]).split('::').pop();
}
export const suggest = path => ctx => {
  const { state, pos } = ctx,
    line = state.doc.lineAt(pos),
    before = line.text.slice(0, pos - line.from),
    fam = family(path());
  const inc = fam === 'cpp' && /#\s*include\s*["<]([\w./-]*)$/.exec(before);
  if (inc)
    return {
      from: pos - inc[1].length,
      validFor: /^[\w./-]*$/,
      options: app.files
        .filter(f => /\.(h|hh|hpp|hxx)$/i.test(f))
        .map(f => ({ label: f.replace(/^.*?(?:^|\/)include\//, ''), type: 'file', detail: baseName(f) })),
    };
  if (/Comment|String/.test(syntaxTree(state).resolveInner(pos, -1).name) && !ctx.explicit) return null;
  const word = ctx.matchBefore(/[A-Za-z_]\w*/),
    from = word ? word.from : pos,
    lead = before.slice(0, from - line.from),
    member = /([A-Za-z_]\w*)?\s*(\.|->|::)$/.exec(lead);
  if (!word && !member && !ctx.explicit) return null;
  if (/\d$/.test(lead)) return null;
  loadSymbols();
  const list = symbols(),
    text = state.doc.length < 400000 ? state.doc.toString() : line.text,
    near = [...new Set((text.slice(0, from) + ' ' + text.slice(pos)).match(/[A-Za-z_]\w{2,}/g) || [])].map(label => ({
      label,
      type: 'text',
      boost: -2,
    }));
  if (member) {
    const owner = member[2] === '::' ? member[1] : typeOf(member[1], text.slice(0, from)),
      own = owner && list.filter(s => s.owner.split('::').pop() === owner),
      more = own?.length ? own : list.filter(s => s.kind === 'method' || s.owner);
    return { from, validFor: /^\w*$/, options: once([...more.map(option), ...(own?.length ? [] : near)]) };
  }
  const same = s => !fam || family(s.path) === fam;
  return {
    from,
    validFor: /^\w*$/,
    options: once([
      ...(LANG[fam] || []).filter(o => o.type === 'snippet'),
      ...(fam ? list.filter(same).map(option) : []),
      ...(LANG[fam] || []).filter(o => o.type !== 'snippet').map(o => ({ ...o })),
      ...near,
    ]),
  };
};

// ---------- 光标下的是谁 ----------
export function wordAt(state, pos) {
  const r = state.wordAt(pos);
  if (!r) return null;
  const name = state.sliceDoc(r.from, r.to);
  if (!/^[A-Za-z_]\w*$/.test(name)) return null;
  const line = state.doc.lineAt(pos),
    lead = line.text.slice(0, r.from - line.from),
    m = /([A-Za-z_]\w*)?\s*(\.|->|::)$/.exec(lead);
  return {
    name,
    from: r.from,
    to: r.to,
    owner: m ? (m[2] === '::' ? m[1] || '' : typeOf(m[1], state.sliceDoc(0, r.from))) : '',
  };
}
const includeAt = (state, pos) => {
  const m = /#\s*include\s*["<]([^">]+)[">]/.exec(state.doc.lineAt(pos).text);
  return m && app.files.filter(f => f === m[1] || f.endsWith('/' + m[1]));
};
const canGo = (state, pos) => {
  const inc = includeAt(state, pos);
  if (inc) {
    const l = state.doc.lineAt(pos),
      a = l.text.search(/["<]/);
    return inc.length ? { from: l.from + a + 1, to: l.from + l.text.search(/[">]\s*(\/\/.*)?$/) } : null;
  }
  const w = wordAt(state, pos);
  return w && named(w.name).length ? w : null;
};
export async function gotoDef(view, path, pos = view.state.selection.main.head) {
  const inc = includeAt(view.state, pos);
  if (inc) return inc[0] ? go({ type: 'file', path: inc[0] }) : toast(_`这个头文件不在项目里`);
  const w = wordAt(view.state, pos);
  if (!w) return;
  await loadSymbols();
  const here = view.state.doc.lineAt(pos).number,
    all = targets(w.name, w.owner, path),
    rest = all.filter(s => s.path !== path || s.line !== here); // 已经站在定义上，就去看声明
  if (!all.length) return toast(_`项目里没找到 ${w.name} 的定义`);
  if (!rest.length) return toast(_`这里就是定义`);
  const full = rest.filter(s => s.def),
    list = full.length ? full : rest,
    open = s => go({ type: 'file', path: s.path, line: s.line });
  if (list.length === 1) return open(list[0]);
  const c = view.coordsAtPos(pos);
  hub.menu({ x: c.left, y: c.bottom }, [
    { head: _`${w.name} 有 ${list.length} 处` },
    ...list.slice(0, 20).map(s => ({
      icon: 'fn',
      text: s.owner ? `${s.owner}::${s.name}` : s.name,
      sub: `${s.path}:${s.line}`,
      run: () => open(s),
    })),
  ]);
}

export const hover = path =>
  hoverTooltip(
    async (view, pos) => {
      const w = wordAt(view.state, pos);
      if (!w) return null;
      await loadSymbols();
      const s = targets(w.name, w.owner, path())[0];
      if (!s) return null;
      const f = app.graph?.functions.find(f => f.file === s.path && Math.abs(f.line - s.line) < 3),
        more = named(w.name).filter(x => x.def).length;
      return {
        pos: w.from,
        end: w.to,
        above: true,
        create: () => ({
          dom: h(
            'div.ctip',
            null,
            code(s.sig || s.name),
            h(
              'p',
              null,
              [KIND_NAME[s.kind], s.owner && _`属于 ${s.owner}`, more > 1 && _`${more} 处同名`]
                .filter(Boolean)
                .join(' · '),
            ),
            h(
              'div',
              null,
              h(
                'button.link',
                { title: _`转到定义  F12`, onclick: () => go({ type: 'file', path: s.path, line: s.line }) },
                `${s.path}:${s.line}`,
              ),
              f && h('button.link', { onclick: () => hub.see(f.id) }, icon('canvas'), _`在画布上看`),
            ),
          ),
        }),
      };
    },
    { hoverTime: 420, hideOnChange: true },
  );

// 按着 Ctrl 移到名字上，能跳的会出下划线；单击就跳
const setLink = StateEffect.define();
export const links = path => [
  StateField.define({
    create: () => Decoration.none,
    update(d, tr) {
      d = d.map(tr.changes);
      for (const e of tr.effects)
        if (e.is(setLink))
          d = e.value
            ? Decoration.set([Decoration.mark({ class: 'cm-goto' }).range(e.value.from, e.value.to)])
            : Decoration.none;
      return d;
    },
    provide: f => EditorView.decorations.from(f),
  }),
  EditorView.domEventHandlers({
    mousemove(e, v) {
      const had = v.dom.querySelector('.cm-goto');
      if (!(e.ctrlKey || e.metaKey)) {
        if (had) v.dispatch({ effects: setLink.of(null) });
        return;
      }
      loadSymbols();
      const pos = v.posAtCoords({ x: e.clientX, y: e.clientY }),
        w = pos != null && canGo(v.state, pos),
        key = w ? w.from + '-' + w.to : '';
      if ((v.linkKey || '') !== key || !!had !== !!w) {
        v.linkKey = key;
        v.dispatch({ effects: setLink.of(w || null) });
      }
    },
    keyup(e, v) {
      if (e.key === 'Control' && v.dom.querySelector('.cm-goto')) v.dispatch({ effects: setLink.of(null) });
    },
    mousedown(e, v) {
      if (e.button || !(e.ctrlKey || e.metaKey)) return false;
      const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
      if (pos == null || !canGo(v.state, pos)) return false;
      e.preventDefault();
      v.dispatch({ effects: setLink.of(null) });
      gotoDef(v, path(), pos);
      return true;
    },
  }),
];
