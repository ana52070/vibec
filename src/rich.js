// AI 写的说明：Markdown 里可以夹 HTML。放进独立的小房间（shadow DOM）里显示，
// 它的 <style> 出不来，脚本、图片、表单一律去掉，网址只当文字。
import DOMPurify from 'dompurify';
import { Marked } from 'marked';
import { h } from './ui.js';

const TAGS =
  'div span p br hr b strong i em u s del ins mark small sub sup code pre kbd samp blockquote ul ol li dl dt dd table thead tbody tfoot tr th td caption colgroup col details summary h1 h2 h3 h4 h5 h6 figure figcaption section article header footer aside style label input svg a'.split(
    ' ',
  );
const SVG =
  'g path rect circle ellipse line polyline polygon text tspan defs marker lineargradient radialgradient stop clippath title desc'.split(
    ' ',
  );
const md = new Marked({ gfm: true, breaks: true }),
  clean = DOMPurify(window);
clean.addHook('uponSanitizeElement', (n, d) => {
  if (d.tagName === 'input' && !['radio', 'checkbox'].includes(n.getAttribute?.('type'))) n.remove();
}); // 只留纯 CSS 标签页要用的单选

// 说明里常有 vector<int> 这种写法：不是 HTML 标签的尖括号当普通字，代码段里的不动
const guard = t => {
  const ok = new Set(/<svg[\s>]/i.test(t) ? [...TAGS, ...SVG] : TAGS);
  return t
    .split(/(^ {0,3}(`{3,}|~{3,})[^]*?^ {0,3}\2[^\n]*$|(`+)[^`][^]*?\3)/m)
    .filter((_, i) => i % 4 < 2)
    .map((s, i) =>
      i % 2
        ? s
        : (s || '').replace(/<(?=\/?([A-Za-z][\w:-]*))/g, (m, name) => (ok.has(name.toLowerCase()) ? m : '&lt;')),
    )
    .join('');
};

const BASE = `:host{display:block;contain:content;font:inherit;color:inherit;line-height:1.65;overflow-wrap:anywhere}
*{box-sizing:border-box}:first-child{margin-top:0}.in>:last-child{margin-bottom:0}
.in{overflow-x:auto;padding:1px}p,ul,ol,blockquote,pre,table,details{margin:8px 0}p,li{text-wrap:pretty}.in>:is(p,ul,ol,blockquote){max-width:700px}
h1,h2,h3,h4,h5,h6{font-size:13.5px;font-weight:650;margin:14px 0 4px}h1,h2{font-size:14.5px}
ul,ol{padding-left:22px}li+li{margin-top:3px}li::marker{color:var(--muted)}
code,kbd,samp{font:12px var(--code);background:var(--press);border-radius:5px;padding:1px 5px}
pre{background:var(--wash);border:1px solid var(--line);border-radius:9px;padding:10px 13px;overflow:auto}pre code{background:none;padding:0;line-height:1.6}
blockquote{border-left:3px solid var(--rim);padding:1px 0 1px 12px;color:var(--muted);margin-inline:0}
table{border-collapse:collapse;max-width:100%}th,td{border:1px solid var(--line);padding:6px 11px;text-align:left;vertical-align:top}th{background:var(--wash);font-weight:600}
hr{border:0;border-top:1px solid var(--line);margin:14px 0}summary{cursor:pointer;font-weight:600}svg{max-width:100%;height:auto}`;

export function toHTML(text) {
  const t = document.createElement('template');
  t.innerHTML = clean.sanitize(md.parse(guard(String(text))), {
    ALLOWED_TAGS: [...TAGS, ...SVG, '#text'],
    FORCE_BODY: true,
    ALLOW_DATA_ATTR: false,
    FORBID_ATTR: ['srcset', 'src', 'background', 'action', 'formaction', 'xlink:href'],
  });
  t.content.querySelectorAll('a').forEach(a => {
    const url = a.getAttribute('href') || '',
      name = a.textContent;
    a.replaceWith(
      ...(url && url !== name && !url.startsWith('#')
        ? [...a.childNodes, ' ', h('code', null, url)]
        : url
          ? [h('code', null, name)]
          : a.childNodes),
    );
  });
  return t.innerHTML;
}
// key 是它在页面上的位置：后台刷新重画时用回同一个元素，点开的折叠不会合上
const kept = new Map();
export function rich(text, key) {
  const old = key && kept.get(key);
  if (old && old.text === text) return old.el;
  const el = h('div.rich'),
    room = el.attachShadow({ mode: 'open' }),
    style = document.createElement('style'),
    box = h('div.in');
  style.textContent = BASE;
  box.innerHTML = toHTML(text);
  room.append(style, box);
  if (key) {
    kept.set(key, { text, el });
    if (kept.size > 300) kept.delete(kept.keys().next().value);
  }
  return el;
}
