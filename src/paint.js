// 源码高亮，以及只读的代码 / 差异视图。
import { _ } from './i18n.js';
import { presentableDiff } from '@codemirror/merge';
import { h, el } from './ui.js';

const CTRL = new Set(
  'if else for while do switch case default break continue return goto try catch throw co_await co_return'.split(' '),
);
const KW = new Set(
  'auto bool char class const constexpr const_cast delete double dynamic_cast enum explicit extern false final float inline int long mutable namespace new noexcept nullptr operator override private protected public reinterpret_cast short signed sizeof static static_cast struct template this true typedef typename union unsigned using virtual void volatile'.split(
    ' ',
  ),
);
const TOK =
  /(\/\/[^\n]*|\/\*[^]*?\*\/)|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])+')|(^#[^\n]*)|(\b\d[\w.']*|\.\d\w*)|([A-Za-z_]\w*)|(->)|(\s+|[^])/gm;
const esc = t => t.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
export function paint(code) {
  let out = '',
    m;
  TOK.lastIndex = 0;
  while ((m = TOK.exec(code))) {
    const w = m[0],
      rest = code.slice(TOK.lastIndex, TOK.lastIndex + 60);
    let c = '';
    if (m[1]) c = 'cm';
    else if (m[2]) c = 'st';
    else if (m[3]) c = 'pp';
    else if (m[4]) c = 'nu';
    else if (m[5])
      c = CTRL.has(w)
        ? 'kc'
        : KW.has(w)
          ? 'k'
          : /^\s*::/.test(rest) ||
              /_t$/.test(w) ||
              /^(string|vector|optional|array|deque|size_t|shared_ptr|unique_ptr|lock_guard|unique_lock|scoped_lock|mutex|thread|pair|queue)$/.test(
                w,
              )
            ? 'ty'
            : /^\s*(<[\w:, *&]*>)?\s*\(/.test(rest)
              ? 'fu'
              : /^[A-Z][A-Za-z0-9]*[a-z][A-Za-z0-9]*$/.test(w)
                ? 'ty'
                : /_$/.test(w)
                  ? 'mb'
                  : '';
    else if (m[6]) c = 'nb';
    out += c
      ? w
          .split('\n')
          .map(t => t && `<span class="${c}">${esc(t)}</span>`)
          .join('\n')
      : esc(w);
  }
  return out.split('\n');
}

// 一行里只有几个字变了，就只把那几个字标深。整行都不一样的不标，标了反而花
function tints(rows, text) {
  const at = new Map();
  for (let i = 0; i < rows.length;) {
    if (rows[i][0] !== '-') {
      i++;
      continue;
    }
    let j = i;
    while (rows[j]?.[0] === '-') j++;
    let k = j;
    while (rows[k]?.[0] === '+') k++;
    // 每条删掉的，在加上的里面挑最像的那条配对；太长的一大片不配
    let from = j;
    if (j - i <= 60 && k - j <= 60)
      for (let n = i; n < j; n++) {
        const a = text[n].trim();
        let best = null;
        if (!a) continue;
        for (let m = from; m < k; m++) {
          const b = text[m].trim();
          if (!b || a === b || a.length + b.length > 1200) continue;
          const d = presentableDiff(a, b),
            left = d.reduce((s, c) => s + c.toA - c.fromA, 0),
            right = d.reduce((s, c) => s + c.toB - c.fromB, 0),
            same = 1 - (left + right) / (a.length + b.length);
          if (same > 0.5 && same > (best?.same || 0)) best = { m, d, same };
        }
        if (best) {
          at.set(
            n,
            best.d.map(c => [c.fromA, c.toA]),
          );
          at.set(
            best.m,
            best.d.map(c => [c.fromB, c.toB]),
          );
          from = best.m + 1;
        }
      }
    i = k;
  }
  return at;
}
function tint(box, spans) {
  for (const [a, b] of spans) {
    if (a === b) continue;
    let pos = 0;
    const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT),
      hit = [];
    for (let t; (t = walk.nextNode());) {
      const s = Math.max(a, pos),
        e = Math.min(b, pos + t.data.length);
      if (s < e) hit.push([t, s - pos, e - pos]);
      pos += t.data.length;
    }
    for (const [t, s, e] of hit) {
      const m = t.splitText(s);
      m.splitText(e - s);
      const k = el('mark');
      m.replaceWith(k);
      k.append(m);
    }
  }
}

// rows: [["+"|"-"|" "|"@", 行号, 文本]]；没变的长段自动折起来，点一下展开
// 许可证、说明文档这类不是代码的，不上色
export const isCode = path =>
  !path ||
  !/(^|\/)(license|licence|copying|notice|readme|changelog|authors)[^/]*$|\.(md|txt|rst|log|csv|mit)$/i.test(path);
export function codeView(rows, { mark, lost, anchors = {}, onLine, fold = true, plain } = {}) {
  const box = el('div', 'src'),
    text = rows.map(r => r[2].replace(/\t/g, '    ')),
    ind = text.map(t => (t.trim() ? t.match(/^ */)[0].length : 0)),
    min = Math.min(...text.map((t, i) => (t.trim() && t[0] !== '#' && rows[i][0] !== '@' ? ind[i] : 99)));
  const dead = lost ? rows.findIndex(r => r[0] === '-' && r[2].trim() === lost) : -1,
    html = plain ? text.map(t => esc(t.trim())) : paint(text.map(t => t.trim()).join('\n')),
    shade = tints(rows, text),
    near = rows.map(
      (r, i) => !fold || (r[1] === mark && mark) || rows.slice(Math.max(0, i - 4), i + 5).some(x => x[0] !== ' '),
    );
  const line = i => {
    const [op, no] = rows[i];
    if (op === '@') return h('div.skip', null, rows[i][2] || '⋯');
    const c = el('span', 'c'),
      k = Math.max(0, ind[i] - min),
      d = h(
        'div' +
          (op === '+' ? '.plus' : op === '-' ? '.minus' : '') +
          (anchors[no] && op !== '-' ? '.anchor' : '') +
          ((no && no === mark) || i === dead ? '.on' : ''),
        {
          title: anchors[no] ? anchors[no].t : null,
          onclick: anchors[no] && onLine ? () => onLine(anchors[no]) : null,
        },
        h('span.n', null, op === '-' ? '−' : String(no ?? '')),
        c,
      );
    c.innerHTML = html[i] || ' ';
    if (shade.has(i)) tint(c, shade.get(i));
    c.style.paddingLeft = k + 2 + 'ch';
    c.style.textIndent = '-2ch';
    return d;
  };
  for (let i = 0; i < rows.length;) {
    if (near[i]) {
      box.append(line(i++));
      continue;
    }
    let j = i;
    while (j < rows.length && !near[j]) j++;
    if (j - i < 4) while (i < j) box.append(line(i++));
    else {
      const a = i,
        b = j,
        s = h(
          'button.skip',
          { onclick: () => s.replaceWith(...Array.from({ length: b - a }, (_, k) => line(a + k))) },
          _`${b - a} 行没变，点开看`,
        );
      box.append(s);
      i = j;
    }
  }
  return box;
}
export const scrollToMark = box => {
  const on = box.querySelector('.on') || box.querySelector('.plus,.minus');
  if (on) box.scrollTop = on.offsetTop - box.offsetTop - box.clientHeight / 3;
};
