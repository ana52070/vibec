// AI 写的说明：Markdown 里可以夹 HTML。放进独立的小房间（shadow DOM）里显示，
// 它的 <style> 出不来，脚本、图片、表单一律去掉，网址只当文字。
import DOMPurify from 'dompurify';
import { Marked } from 'marked';
import { draw, drawn } from './chart.js';
import { _ } from './i18n.js';
import { paint } from './paint.js';
import { copy, h, icon, zoom } from './ui.js';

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

export function toHTML(text, links) {
  // links：对话里的网址和文件名能点；PR 说明里只当文字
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
    if (links && url && !url.startsWith('#')) {
      const b = h('button.a', { title: url }, ...a.childNodes);
      b.dataset.url = url;
      return a.replaceWith(b);
    }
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
// ```mermaid 画成图：先按源码放着，画好了换上。画不出来就留源码，写明原因
const CHART = `.chart{position:relative;margin:8px 0;border:1px solid var(--line);border-radius:9px;background:var(--sheet,#fff);overflow:hidden}
.chart .see{display:grid;place-items:center;padding:16px;overflow:auto;max-height:460px;cursor:zoom-in}.chart img{display:block;max-width:100%;height:auto}
.chart pre{margin:0;border:0;border-radius:0}.chart.src .see,.chart:not(.src) pre{display:none}
.chart .tip{padding:7px 13px;border-top:1px solid var(--line);font-size:12px;color:var(--muted)}
.chart .tools{position:absolute;right:6px;top:6px;display:flex;gap:4px;opacity:0;transition:opacity .13s}.chart:is(:hover,:focus-within) .tools{opacity:1}`;
const TOOL = `.cp{all:unset;box-sizing:border-box;display:grid;place-items:center;width:26px;height:26px;border-radius:7px;background:var(--sheet);border:1px solid var(--line);color:var(--muted);cursor:pointer}
.cp:hover{color:var(--ink)}.cp:focus-visible{outline:2px solid var(--blue);opacity:1}.cp svg{width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:1.3;stroke-linecap:round;stroke-linejoin:round}`;
const tool = (ic, title, onclick) => h('button.cp', { title, 'aria-label': title, onclick }, icon(ic));
const copier = src =>
  tool('copy', _`复制`, async e => {
    const b = e.currentTarget;
    if (await copy(src)) b.replaceChildren(icon('check'));
    setTimeout(() => b.replaceChildren(icon('copy')), 1200);
  });
function chart(pre, src) {
  const see = h('div.see', { title: _`点一下放大` }),
    tip = h('div.tip', { hidden: true }),
    flip = tool('code', _`看源码`, () => {
      const on = box.classList.toggle('src');
      flip.title = on ? _`看图` : _`看源码`;
      flip.setAttribute('aria-label', flip.title);
    }),
    tools = h('div.tools', null, flip, copier(src)),
    box = h('div.chart.src', null, see, tip, tools);
  flip.hidden = true;
  pre.replaceWith(box);
  box.prepend(pre);
  const show = got => {
    if (got.bad) {
      tip.hidden = false;
      tip.textContent = _`这张图画不出来：${got.bad}`;
      return;
    }
    see.replaceChildren(h('img', { src: got.src, width: got.w, height: got.h, alt: _`流程图`, draggable: false }));
    see.onclick = () => zoom(got.src);
    box.classList.remove('src');
    flip.hidden = false;
  };
  const old = drawn(src);
  if (old) show(old);
  else draw(src).then(got => box.isConnected && show(got));
}
const isChart = c => /language-mermaid\b/.test(c.className);

// key 是它在页面上的位置：后台刷新重画时用回同一个元素，点开的折叠不会合上
const kept = new Map();
export function rich(text, key) {
  const old = key && kept.get(key);
  if (old && old.text === text) return old.el;
  const el = h('div.rich'),
    room = el.attachShadow({ mode: 'open' }),
    style = document.createElement('style'),
    box = h('div.in');
  style.textContent = BASE + TOOL + CHART;
  box.innerHTML = toHTML(text);
  for (const c of box.querySelectorAll('pre>code')) if (isChart(c)) chart(c.parentElement, c.textContent);
  room.append(style, box);
  if (key) {
    kept.set(key, { text, el });
    if (kept.size > 300) kept.delete(kept.keys().next().value);
  }
  return el;
}

// 对话里的回复：一边收一边重画，代码上色、能复制，网址和文件名能点
const TALK = `.in{padding:0}pre,.in{scrollbar-width:thin;scrollbar-color:var(--rim) transparent}h1{font-size:16px}h2{font-size:15px}
.a{all:unset;color:var(--blue);cursor:pointer;overflow-wrap:anywhere}.a:hover{text-decoration:underline}.a:focus-visible{outline:2px solid var(--blue);border-radius:3px}
code.a{color:var(--blue)}
.pre{position:relative}.pre .cp{position:absolute;right:6px;top:6px;opacity:0;transition:opacity .13s}.pre:hover .cp,.pre .cp:focus-visible{opacity:1}
.cm{color:var(--c-comment,#008000)}.st{color:var(--c-string,#a31515)}.pp{color:var(--c-macro,#7a7a7a)}.nu{color:var(--c-number,#098658)}.k{color:var(--c-keyword,#0000ff)}.kc{color:var(--c-control,#af00db)}.ty{color:var(--c-type,#267f99)}.fu{color:var(--c-function,#795e26)}.mb{color:var(--c-variable,#001080)}`;
const LANGS = /language-(c|cc|cpp|h|hpp|js|jsx|ts|tsx|javascript|typescript|java|rust|rs|go|cs|csharp|kotlin|swift)\b/;
export function talk({ file, onFile, onUrl }) {
  const el = h('div.rich'),
    room = el.attachShadow({ mode: 'open' }),
    style = document.createElement('style'),
    box = h('div.in');
  style.textContent = BASE + TOOL + CHART + TALK;
  room.append(style, box);
  box.onclick = e => {
    const b = e.target.closest('[data-url],[data-file]');
    if (!b) return;
    const f = file(b.dataset.url || b.dataset.file);
    f ? onFile(f) : b.dataset.url && onUrl(b.dataset.url);
  };
  let now = null;
  return {
    el,
    set(text) {
      if (text === now) return;
      now = text;
      box.innerHTML = toHTML(text, true);
      const all = [...box.querySelectorAll('pre>code')],
        half = (text.match(/^ {0,3}(```|~~~)/gm) || []).length % 2; // 最后一段代码还没说完
      for (const c of all) {
        const src = c.textContent,
          pre = c.parentElement;
        if (isChart(c) && !(half && c === all.at(-1))) {
          chart(pre, src);
          continue;
        }
        if (LANGS.test(c.className) && src.length < 40000) c.innerHTML = paint(src).join('\n');
        const wrap = h('div.pre');
        pre.replaceWith(wrap);
        wrap.append(pre, copier(src));
      }
      for (const c of box.querySelectorAll(':not(pre)>code'))
        if (file(c.textContent)) {
          c.classList.add('a');
          c.dataset.file = c.textContent;
        }
    },
  };
}
