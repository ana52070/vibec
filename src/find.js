// 在所有文件里搜内容：放在“文件”视角的左栏，和文件树换着看。
import { _ } from './i18n.js';
import { api } from './api.js';
import { app, go, goView, viewOf } from './app.js';
import { fileIcon } from './icons.js';
import { combo } from './keys.js';
import { drawNav, toggleNav } from './nav.js';
import { baseName, dirName, h, icon, iconButton } from './ui.js';

let node = null,
  root = '',
  on = '',
  ticket = 0,
  timer = 0,
  shut = new Set();
const ask = { text: '', case: false, word: false, regex: false, include: '', exclude: '' };
export const finding = () => !!on && on === app.root;
export const closeFind = () => {
  on = '';
  drawNav();
};
const input = (label, key, more) =>
  h('input', {
    type: 'text',
    spellcheck: false,
    'aria-label': label,
    placeholder: label,
    value: ask[key],
    oninput: e => {
      ask[key] = e.target.value;
      later();
    },
    onkeydown: e => {
      if (e.key === 'Enter' && !e.isComposing) {
        clearTimeout(timer);
        run();
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        closeFind();
      }
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        node.querySelector('.fhit')?.focus();
      }
    },
    ...more,
  });
const later = () => {
  clearTimeout(timer);
  timer = setTimeout(run, 260);
};
const flag = (key, text, title) =>
  h(
    'button.fopt',
    {
      title,
      'aria-label': title,
      'aria-pressed': String(ask[key]),
      onclick: e => {
        ask[key] = !ask[key];
        e.currentTarget.setAttribute('aria-pressed', String(ask[key]));
        run();
      },
    },
    text,
  );
export function findPanel() {
  if (node && root === app.root) return node;
  root = app.root;
  shut = new Set();
  const more = h(
    'div.fmore',
    { hidden: !(ask.include || ask.exclude) },
    input(_`只搜这些，比如 src/ 或 *.cpp`, 'include'),
    input(_`不搜这些，比如 3rdparty/`, 'exclude'),
  );
  node = h(
    'div.finder',
    null,
    h(
      'header',
      null,
      iconButton('back', _`回到文件树  Esc`, closeFind),
      h('span', null, _`在所有文件里搜`),
      iconButton(
        'filter',
        _`限定范围`,
        e => {
          more.hidden = !more.hidden;
          e.currentTarget.setAttribute('aria-pressed', String(!more.hidden));
        },
        { 'aria-pressed': String(!more.hidden) },
      ),
    ),
    h(
      'div.fbox',
      null,
      input(_`搜什么`, 'text', { id: 'findtext' }),
      flag('case', 'Aa', _`区分大小写`),
      flag('word', _`词`, _`整个词才算`),
      flag('regex', '.*', _`正则表达式`),
    ),
    more,
    h('div.fout'),
  );
  if (ask.text) run();
  return node;
}
export function openFind(set = {}) {
  Object.assign(ask, set);
  on = app.root;
  if (Object.keys(set).length || root !== app.root) node = null;
  if (document.body.classList.contains('nonav')) toggleNav();
  if (viewOf() !== 'files') goView('files');
  else drawNav();
  requestAnimationFrame(() => {
    const i = node?.querySelector('#findtext');
    i?.focus();
    i?.select();
  });
}
export const findUses = name =>
  openFind({ text: name, case: true, word: true, regex: false, include: '', exclude: '' });

const cutLine = (t, [a]) => {
  const lead = t.match(/^\s*/)[0].length,
    from = a - lead > 42 ? a - 26 : lead;
  return from;
};
async function run() {
  const mine = ++ticket,
    out = node?.querySelector('.fout'),
    at = root;
  if (!out) return;
  if (!ask.text)
    return out.replaceChildren(
      h('p', null, _`输入两三个字就开始搜。选中代码按 ${combo('find') || _`搜索键`} 会直接搜它。`),
    );
  let r;
  try {
    r = await api.find({ root: at, q: { ...ask } });
  } catch (e) {
    if (mine === ticket) out.replaceChildren(h('p.bad', null, e.message));
    return;
  }
  if (mine !== ticket || at !== app.root) return;
  if (!r.files.length) return out.replaceChildren(h('p', null, _`没有找到`));
  const file = f => {
    const open = !shut.has(f.path),
      hits = h(
        'div.wrap' + (open ? '' : '.shut'),
        { inert: !open },
        h(
          'div',
          null,
          f.hits.map(x => {
            const [a, b] = x.at[0] || [0, 0],
              from = cutLine(x.text, [a]);
            let at = from;
            const parts = [];
            for (const [s, e] of x.at) {
              if (s < at) continue;
              parts.push(x.text.slice(at, s), h('mark', null, x.text.slice(s, e)));
              at = e;
            }
            parts.push(x.text.slice(at, at + 160));
            return h(
              'button.fhit',
              {
                title: `${f.path}:${x.line}`,
                onclick: () => go({ type: 'file', path: f.path, line: x.line, at: [a, b] }),
              },
              h('i', null, String(x.line)),
              h('span', null, from > x.text.match(/^\s*/)[0].length && '…', parts),
            );
          }),
        ),
      );
    const head = h(
      'button.ffile',
      {
        title: f.path,
        'aria-expanded': String(open),
        onclick: () => {
          const s = !hits.classList.contains('shut');
          hits.classList.toggle('shut', s);
          hits.inert = s;
          head.setAttribute('aria-expanded', String(!s));
          s ? shut.add(f.path) : shut.delete(f.path);
        },
      },
      icon('right'),
      fileIcon(f.path),
      h('b', null, baseName(f.path)),
      h('small', null, dirName(f.path)),
      h('em', null, String(f.hits.length)),
    );
    return [head, hits];
  };
  out.replaceChildren(
    h('p', null, _`${r.files.length} 个文件，${r.total} 处${r.cut ? _`。太多了，只列出前面这些` : ''}`),
    ...r.files.flatMap(file),
  );
}
addEventListener('keydown', e => {
  // 结果里上下键走
  const at = document.activeElement;
  if (!at?.matches?.('.fhit,.ffile') || !['ArrowDown', 'ArrowUp'].includes(e.key)) return;
  e.preventDefault();
  const all = [...node.querySelectorAll('.fhit,.ffile')].filter(b => !b.closest('.shut')),
    k = all.indexOf(at) + (e.key === 'ArrowDown' ? 1 : -1);
  k < 0 ? node.querySelector('#findtext').focus() : all[k]?.focus();
});
