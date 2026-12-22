// 设置：存在本机，改了立刻生效。每个项目自己的审查尺度在后台，不在这里。
import { _ } from './i18n.js';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { store } from './ui.js';

export const DEFAULTS = {
  theme: 'light',
  accent: '',
  zoom: 100,
  uiFont: '',
  codeFont: '',
  calm: false,
  size: 13,
  tab: 4,
  wrap: false,
  numbers: true,
  folds: true,
  pairs: true,
  suggest: true,
  hover: true,
  gutter: true,
  blanks: false,
  autosave: 'off',
  trim: false,
  eof: false,
  lang: '',
  shell: '',
  tool: '',
  termTheme: 'auto',
  termSize: 13,
  termLines: 5000,
  updates: true,
  popup: true,
  bySegment: true,
  skim: true,
  flash: true,
  extra: '',
};
const own = { theme: store.get('theme') || 'light', ...store.get('prefs') },
  heard = [];
export const pref = k => own[k] ?? DEFAULTS[k];
export const changed = k => own[k] !== undefined && own[k] !== DEFAULTS[k];
export const onPref = fn => heard.push(fn);
export function setPref(k, v) {
  if (pref(k) === v) return;
  if (v === DEFAULTS[k]) delete own[k];
  else own[k] = v;
  store.set('prefs', own);
  if (k === 'theme') store.set('theme', v);
  apply(k);
  heard.forEach(f => f(k, v));
}

// 红色留给“等你处理”，所以强调色里没有红
export const ACCENTS = [
  ['', _`跟随配色`],
  ['#c9532d', _`陶土`],
  ['#b7791f', _`琥珀`],
  ['#1a7f56', _`松绿`],
  ['#0f7f8c', _`青`],
  ['#2563c9', _`蓝`],
  ['#5b55c8', _`靛`],
  ['#8250df', _`紫`],
  ['#b8437f', _`梅`],
  ['#5d6672', _`石墨`],
];
export const ZOOMS = [80, 90, 100, 110, 125, 150, 175];
export const zoomBy = d => {
  const k = ZOOMS.indexOf(pref('zoom'));
  setPref('zoom', d ? ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, k + d))] : 100);
};

const night = matchMedia('(prefers-color-scheme: dark)');
// 插件带来的配色：{name, from, base: light|dark, vars, code}。插件没装好或关掉时，先用浅色顶着
const extra = new Map();
export const themes = () => [...extra].map(([id, t]) => ({ ...t, id }));
export function addTheme(id, t) {
  const again = () => {
    if (pref('theme') === id) {
      apply('theme');
      heard.forEach(f => f('theme'));
    }
  };
  extra.set(id, t);
  again();
  return () => {
    extra.delete(id);
    again();
  };
}
export const themeNow = () => {
  const t = pref('theme');
  return t === 'system' ? (night.matches ? 'dark' : 'light') : extra.get(t)?.base || (t === 'dark' ? 'dark' : 'light');
};
let painted = [];
function paintTheme(st) {
  painted.forEach(k => st.removeProperty(k));
  const t = extra.get(pref('theme'));
  painted = [];
  if (!t) return;
  for (const [pre, set] of [
    ['--', t.vars],
    ['--c-', t.code],
  ])
    for (const [k, v] of Object.entries(set || {}))
      if (/^[a-z][a-z0-9-]*$/.test(k)) {
        st.setProperty(pre + k, v);
        painted.push(pre + k);
      }
}
night.addEventListener('change', () => {
  if (pref('theme') === 'system') {
    apply('theme');
    heard.forEach(f => f('theme'));
  }
});
const font = f => (f ? `"${f.replace(/["\\;{}]/g, '')}",` : '');
export function apply(k) {
  const b = document.body,
    st = b.style,
    is = (...l) => !k || l.includes(k);
  if (is('theme')) {
    b.dataset.theme = themeNow();
    paintTheme(st);
  }
  if (is('accent', 'theme')) {
    const c = pref('accent');
    if (c) {
      st.setProperty('--accent', c);
      st.setProperty('--accent-bg', `color-mix(in srgb,${c} 11%,#fff)`);
    } else if (!extra.get(pref('theme'))?.vars?.accent) {
      st.removeProperty('--accent');
      st.removeProperty('--accent-bg');
    }
  }
  if (is('uiFont'))
    pref('uiFont')
      ? st.setProperty('--ui', font(pref('uiFont')) + '"Segoe UI Variable Text","Microsoft YaHei UI",sans-serif')
      : st.removeProperty('--ui');
  if (is('codeFont'))
    pref('codeFont')
      ? st.setProperty('--code', font(pref('codeFont')) + '"Cascadia Mono",Consolas,"Microsoft YaHei",monospace')
      : st.removeProperty('--code');
  if (is('calm')) b.classList.toggle('calm', pref('calm'));
  if (is('size')) st.setProperty('--code-size', pref('size') + 'px');
  if (k === 'zoom' || (!k && pref('zoom') !== 100))
    getCurrentWebview()
      .setZoom(pref('zoom') / 100)
      .catch(() => {});
}
