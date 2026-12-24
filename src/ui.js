// 页面上的小零件：建元素、图标、提示、弹窗。
import { _ } from './i18n.js';
// 编辑器最先加载，够不着后面的模块；它要用的几个入口由 main.js 填进来
export const hub = {};
export const $ = (s, r = document) => r.querySelector(s),
  $$ = (s, r = document) => [...r.querySelectorAll(s)];
export const clone = o => JSON.parse(JSON.stringify(o)),
  clamp = (v, a, b) => Math.min(Math.max(v, a), b);
export const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

// h('button.main', {onclick, title}, '文字', 子元素)
export function h(tag, props, ...kids) {
  const [name, ...cls] = tag.split('.'),
    e = el(name, cls.join(' '));
  for (const [k, v] of Object.entries(props || {}))
    if (v != null && v !== false)
      k.startsWith('on') || (k in e && k !== 'list') ? (e[k] = v) : e.setAttribute(k, v === true ? '' : v);
  e.append(...kids.flat(9).filter(k => k != null && k !== false));
  return e;
}

const ICONS = {
  canvas:
    'M3.8 2.5h2.4a1.3 1.3 0 0 1 1.3 1.3v2.4a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V3.8a1.3 1.3 0 0 1 1.3-1.3zM9.8 8.5h2.4a1.3 1.3 0 0 1 1.3 1.3v2.4a1.3 1.3 0 0 1-1.3 1.3H9.8a1.3 1.3 0 0 1-1.3-1.3V9.8a1.3 1.3 0 0 1 1.3-1.3zM5 7.5v2.2A1.3 1.3 0 0 0 6.3 11h2.2',
  git: 'M4.5 2.5v7.4M4.5 9.9a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6zM11.5 2.6a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6zM11.5 6.2c0 3.2-2.4 5-5.2 5.4',
  files: 'M2.5 2.5v9.2a1 1 0 0 0 1 1h3M2.5 5h4M8.5 3h2l.8.9h2.2v3.2h-5zM8.5 9.6h2l.8.9h2.2v3.2h-5zM6.5 5h2',
  sidebar:
    'M3.8 2.5h8.4a1.3 1.3 0 0 1 1.3 1.3v8.4a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V3.8a1.3 1.3 0 0 1 1.3-1.3zM6.2 2.5v11',
  aside:
    'M3.8 2.5h8.4a1.3 1.3 0 0 1 1.3 1.3v8.4a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V3.8a1.3 1.3 0 0 1 1.3-1.3zM9.8 2.5v11',
  back: 'M13 8H3M7 4L3 8l4 4',
  next: 'M3 8h10M9 4l4 4-4 4',
  write:
    'M13.5 8.6v3.6a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V3.8a1.3 1.3 0 0 1 1.3-1.3h3.6M12 2.4l1.6 1.6-5.4 5.4-2.2.6.6-2.2z',
  theme: 'M8 2.2a5.8 5.8 0 1 1 0 11.6A5.8 5.8 0 0 1 8 2.2zM8 2.2v11.6M8 5l2.8-1.8M8 8.2l5.3-3M8 11.4l5.4-3',
  info: 'M3.2 2.2l1.2.9 1.2-.9 1.2.9L8 2.2l1.2.9 1.2-.9 1.2.9 1.2-.9v11.6l-1.2-.9-1.2.9-1.2-.9-1.2.9-1.2-.9-1.2.9-1.2-.9-1.2.9zM5.6 6h4.8M5.6 8.2h4.8M5.6 10.4h2.8',
  code: 'M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5',
  outline: 'M2.6 3h2.2v2.2H2.6zM2.6 10.6h2.2v2.2H2.6zM7.5 4.1h6M7.5 8h6M7.5 11.7h6M3.7 5.2v5.4',
  commit: 'M8 5.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4zM2 8h3.8M10.2 8H14',
  talk: 'M3.8 3h8.4a1.3 1.3 0 0 1 1.3 1.3v5.4a1.3 1.3 0 0 1-1.3 1.3H7.2L4.5 13.4V11h-.7a1.3 1.3 0 0 1-1.3-1.3V4.3A1.3 1.3 0 0 1 3.8 3z',
  issue: 'M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11zM8 7.2a.8.8 0 1 1 0 1.6.8.8 0 0 1 0-1.6z',
  pr: 'M4 2.5a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zM4 10.3a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zM12 10.3a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zM4 5.7v4.6M12 10.3V6a1.8 1.8 0 0 0-1.8-1.8H7.8M9.6 2.4L7.8 4.2 9.6 6',
  merge:
    'M4 2.5a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zM4 10.3a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zM12 7a1.6 1.6 0 1 1 0 3.2A1.6 1.6 0 0 1 12 7zM4 5.7v4.6M4 5.7c.3 1.8 2.6 2.9 6.4 2.9',
  file: 'M4.2 2.2h5l2.8 2.8v7.6a1.2 1.2 0 0 1-1.2 1.2H4.2A1.2 1.2 0 0 1 3 12.6V3.4a1.2 1.2 0 0 1 1.2-1.2zM9 2.4V5.2h2.8',
  fn: 'M3 3h10v10H3zM3 6h10',
  warn: 'M8 2.6l6 10.6H2zM8 6.6v3M8 11.3v.1',
  back2: 'M6 3.5L2.5 7 6 10.5M2.5 7h7a4 4 0 0 1 4 4v1.5',
  thread: 'M3 4.5c3.3 0 3.3 7 6.6 7H13M3 11.5c3.3 0 3.3-7 6.6-7H13',
  share: 'M8 2.5v11M3 5.5L8 8l5-2.5M3 10.5L8 8l5 2.5',
  stack: 'M8 2.5l5.5 2.8L8 8.1 2.5 5.3zM2.5 8L8 10.8 13.5 8M2.5 10.7L8 13.5l5.5-2.8',
  half: 'M2.5 3h11v10h-11zM8 3v10',
  pen: 'M11.2 2.6l2.2 2.2-7.6 7.6-3 .8.8-3z',
  shrink: 'M4 6.5L8 3l4 3.5M4 9.5L8 13l4-3.5',
  aim: 'M8 4.2a3.8 3.8 0 1 1 0 7.6 3.8 3.8 0 0 1 0-7.6zM8 1.8v2.4M8 11.8v2.4M1.8 8h2.4M11.8 8h2.4',
  dot: 'M8 5a3 3 0 1 1 0 6 3 3 0 0 1 0-6z',
  plus: 'M8 3v10M3 8h10',
  close: 'M3.5 3.5l9 9M12.5 3.5l-9 9',
  min: 'M3 8.5h10',
  max: 'M3.5 3.5h9v9h-9z',
  down: 'M4.5 6.5L8 10l3.5-3.5',
  right: 'M6.5 4.5L10 8l-3.5 3.5',
  left: 'M9.5 4.5L6 8l3.5 3.5',
  undo: 'M5.5 3L2.5 6l3 3M2.5 6h6.8a3.7 3.7 0 0 1 0 7.4H6',
  redo: 'M10.5 3l3 3-3 3M13.5 6H6.7a3.7 3.7 0 0 0 0 7.4H10',
  tidy: 'M2.5 3h4v4h-4zM9.5 3h4v2.5h-4zM9.5 8.5h4V13h-4zM2.5 10h4v3h-4z',
  folder:
    'M2.5 4.3a1.2 1.2 0 0 1 1.2-1.2h2.5l1.5 1.6h4.6a1.2 1.2 0 0 1 1.2 1.2v5.8a1.2 1.2 0 0 1-1.2 1.2H3.7a1.2 1.2 0 0 1-1.2-1.2z',
  newdir:
    'M13.5 8V5.9a1.2 1.2 0 0 0-1.2-1.2H7.7L6.2 3.1H3.7a1.2 1.2 0 0 0-1.2 1.2v7.4a1.2 1.2 0 0 0 1.2 1.2H8M12 10v4M10 12h4',
  out: 'M9.2 3H13v3.8M13 3 7.6 8.4M11.6 9.4v2.4a1.2 1.2 0 0 1-1.2 1.2H4.2A1.2 1.2 0 0 1 3 11.8V5.6a1.2 1.2 0 0 1 1.2-1.2h2.4',
  newfile: 'M12 7V5L9.2 2.2h-5A1.2 1.2 0 0 0 3 3.4v9.2a1.2 1.2 0 0 0 1.2 1.2H8M9 2.4v2.8h2.8M12 10v4M10 12h4',
  findall: 'M2.5 3.5h7M2.5 6.7h3.4M2.5 9.9h2.6M9.6 6.6a2.9 2.9 0 1 1 0 5.8 2.9 2.9 0 0 1 0-5.8zM11.7 11.6l2 2',
  filter: 'M2.5 3.5h11L9.3 8.4v3.8l-2.6 1.3V8.4z',
  plug: 'M5.6 2.4v3M10.4 2.4v3M4 5.4h8v2.4a4 4 0 0 1-8 0zM8 11.8v1.9',
  server:
    'M3.6 2.8h8.8a1 1 0 0 1 1 1v2.6a1 1 0 0 1-1 1H3.6a1 1 0 0 1-1-1V3.8a1 1 0 0 1 1-1zM3.6 8.6h8.8a1 1 0 0 1 1 1v2.6a1 1 0 0 1-1 1H3.6a1 1 0 0 1-1-1V9.6a1 1 0 0 1 1-1zM5 5.1h.1M5 10.9h.1M7.4 5.1h3.4M7.4 10.9h3.4',
  up: 'M4.5 9.5L8 6l3.5 3.5',
  bolt: 'M9 1.9L3.6 9h4L7 14.100l5.400-7.100h-4z',
  globe:
    'M8 2.200a5.800 5.800 0 1 1 0 11.600A5.800 5.800 0 0 1 8 2.200zM2.300 8h11.400M8 2.200c2 1.700 2.600 3.700 2.600 5.800S10 12.100 8 13.800C6 12.100 5.400 10.100 5.400 8S6 3.900 8 2.200z',
  shield:
    'M8 1.900l5 1.900v3.900c0 3.200-2.100 5.300-5 6.400-2.900-1.100-5-3.200-5-6.400V3.800zM5.700 7.900l1.700 1.700 3-3.300',
  terminal:
    'M3.7 3h8.6a1.2 1.2 0 0 1 1.2 1.2v7.6a1.2 1.2 0 0 1-1.2 1.2H3.7a1.2 1.2 0 0 1-1.2-1.2V4.2A1.2 1.2 0 0 1 3.7 3zM5 6l2 2-2 2M8.4 10h2.6',
  trash: 'M3 4.5h10M6.2 4.3V3h3.6v1.3M4.3 4.7l.6 8.3h6.2l.6-8.3M6.8 7v3.6M9.2 7v3.6',
  cut: 'M4.6 9.8a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6zM11.4 9.8a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6zM5.6 10.2L11 2.6M10.4 10.2L5 2.6',
  paste:
    'M5.5 3.4H4.2A1.2 1.2 0 0 0 3 4.6v7.7a1.2 1.2 0 0 0 1.2 1.2h7.6a1.2 1.2 0 0 0 1.2-1.2V4.6a1.2 1.2 0 0 0-1.2-1.2h-1.3M6 2.3h4v2.3H6z',
  gear: 'M8 5.9a2.1 2.1 0 1 1 0 4.2 2.1 2.1 0 0 1 0-4.2zM6.9 2.2h2.2l.4 1.7 1.2.7 1.7-.5 1.1 1.9-1.3 1.2v1.6l1.3 1.2-1.1 1.9-1.7-.5-1.2.7-.4 1.7H6.9l-.4-1.7-1.2-.7-1.7.5-1.1-1.9 1.3-1.2V7.2L2.5 6l1.1-1.9 1.7.5 1.2-.7z',
  keys: 'M3 4.2h10a1 1 0 0 1 1 1v5.6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V5.2a1 1 0 0 1 1-1zM4.6 6.8h.1M7 6.8h.1M9.3 6.8h.1M11.5 6.8h.1M5 9.4h6',
  palette:
    'M8 2.4a5.6 5.6 0 1 0 0 11.2c1 0 1.3-.7 1-1.4-.5-1 .1-1.9 1.2-1.9h1.4c1.2 0 2-.9 2-2.2C13.6 4.900 11 2.4 8 2.4zM5.2 8.200h.1M6.400 5.500h.1M9.600 5.500h.1',
  robot:
    'M4 5.500h8a1.200 1.200 0 0 1 1.200 1.200v5a1.200 1.200 0 0 1-1.200 1.200H4a1.200 1.200 0 0 1-1.200-1.200v-5A1.200 1.200 0 0 1 4 5.500zM8 5.500V3M6 8.700v1M10 8.700v1',
  fit: 'M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10',
  check: 'M3 8.5l3.2 3.2L13 4.8',
  chat: 'M8 2.6c3.400 0 6 2.200 6 5s-2.600 5-6 5c-.700 0-1.400-.100-2-.300L3 13.600l.500-2.400C2.500 10.300 2 9 2 7.600c0-2.800 2.600-5 6-5zM5.500 6.700h5M5.500 8.900h3.200',
  send: 'M8 13V3.200M3.800 7.200L8 3l4.200 4.200',
  stop: 'M5.200 4.500h5.600a.700.700 0 0 1 .700.700v5.600a.700.700 0 0 1-.700.700H5.200a.700.700 0 0 1-.700-.700V5.200a.700.700 0 0 1 .700-.700z',
  clock: 'M8 2.400a5.600 5.600 0 1 1 0 11.200A5.600 5.600 0 0 1 8 2.400zM8 5v3.200l2.200 1.300',
  at: 'M10.600 8a2.600 2.600 0 1 1-5.200 0 2.600 2.600 0 0 1 5.200 0zM10.600 5.400v3.400c0 1 .600 1.600 1.500 1.600 1 0 1.600-.900 1.600-2.400a5.700 5.700 0 1 0-2.300 4.600',
  clip: 'M12.800 7.400l-5 5a3 3 0 0 1-4.300-4.300l5.300-5.200a2 2 0 0 1 2.900 2.800l-5.300 5.300a1 1 0 0 1-1.400-1.400l4.700-4.700',
  think:
    'M6 12.200h4M6.600 13.800h2.800M5.900 10.200c-.100-.900-.500-1.300-1-1.900A4 4 0 1 1 11.100 8.300c-.500.600-.900 1-1 1.900z',
  list: 'M6.500 4h7M6.500 8h7M6.500 12h7M2.600 4l.700.700L4.600 3.300M2.600 8l.700.700 1.300-1.400M2.900 12h1.200',
  move: 'M2.500 8h9M8.500 5l3 3-3 3M13.500 3.500v9',
  search: 'M7 2.8a4.2 4.2 0 1 1 0 8.4 4.2 4.2 0 0 1 0-8.4zM10.2 10.2l3.3 3.3',
  copy: 'M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3',
  pin: 'M6 2.500h4l-.600 4 2.100 2.300H4.500L6.600 6.500zM8 8.800v4.700',
  fork: 'M4 2.500a1.600 1.600 0 1 1 0 3.200 1.600 1.600 0 0 1 0-3.200zM12 2.500a1.600 1.600 0 1 1 0 3.200 1.600 1.600 0 0 1 0-3.200zM8 10.300a1.600 1.600 0 1 1 0 3.200 1.600 1.600 0 0 1 0-3.200zM4 5.700v.800A1.500 1.500 0 0 0 5.500 8h5A1.500 1.500 0 0 0 12 6.500v-.800M8 8v2.300',
  quote: 'M3 4.500h10M3 7.500h6M3 10.500h4M12.500 7.500v4.500M10.300 9.800l2.200 2.200 2.200-2.200',
  hand: 'M5.600 8.200V4a1 1 0 0 1 2 0v3.400M7.600 7.200V3a1 1 0 0 1 2 0v4.200M9.600 7.400V4a1 1 0 0 1 2 0v5.600c0 2.400-1.500 3.900-3.700 3.900-1.800 0-2.800-.800-3.700-2.300L2.900 9a1 1 0 0 1 1.700-1l1 1.300',
  ring: 'M8 2.800a5.200 5.200 0 1 1 0 10.400A5.200 5.200 0 0 1 8 2.800z',
  done: 'M8 2.500a5.500 5.500 0 1 1 0 11 5.500 5.500 0 0 1 0-11zM5.500 8.200l1.800 1.800 3.300-3.700',
  cancel: 'M8 2.500a5.500 5.500 0 1 1 0 11 5.500 5.500 0 0 1 0-11zM6 6l4 4M10 6l-4 4',
  bring:
    'M8 2.500v7M5.200 6.800L8 9.600l2.800-2.800M2.800 10v1.900a1.400 1.400 0 0 0 1.400 1.400h7.600a1.400 1.400 0 0 0 1.400-1.400V10',
  retry: 'M13 8a5 5 0 1 1-1.500-3.600M13 2.500v2.700h-2.700',
  squeeze: 'M8 2v3.800M5.800 3.900L8 6l2.200-2.100M8 14v-3.800M5.800 12.100L8 10l2.200 2.100M2.500 8h11',
  zoom: 'M7 2.800a4.200 4.200 0 1 1 0 8.400 4.200 4.200 0 0 1 0-8.400zM10.200 10.200l3.300 3.300M7 5.200v3.600M5.200 7h3.600',
  phrase: 'M4.500 2.500h7a1 1 0 0 1 1 1v10L8 10.600 3.500 13.500v-10a1 1 0 0 1 1-1z',
  wide: 'M9.5 2.5h4v4M13.5 2.5L9 7M6.5 13.5h-4v-4M2.5 13.5L7 9',
};
export function icon(name) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'),
    p = document.createElementNS(s.namespaceURI, 'path');
  s.setAttribute('viewBox', '0 0 16 16');
  s.setAttribute('class', 'icon');
  s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', ICONS[name]);
  s.append(p);
  return s;
}
export const iconButton = (name, title, onclick, extra) =>
  h('button.ib', { title, 'aria-label': title, onclick, ...extra }, icon(name));

export function toast(text, { bad = false, action, keep, bar } = {}) {
  const t = h(
    'div.toast' + (bad ? '.bad' : ''),
    null,
    h('span', null, text),
    action &&
      h(
        'button',
        {
          onclick: e => {
            action.run();
            if (keep) e.currentTarget.disabled = true;
            else leave(t, -8);
          },
        },
        action.label,
      ),
    h('button.x', { 'aria-label': _`关掉`, onclick: () => leave(t, -8) }, icon('close')),
    bar,
  );
  // 普通提示只留最新一条；报错要等人看过才走，最多留两条
  if (keep) t.dataset.keep = '';
  $$('.toast:not(.bad):not([data-keep])').forEach(o => o.remove());
  $('#toasts').append(t);
  while ($$('.toast.bad').length > 2) $('.toast.bad').remove();
  if (!bad && !keep) setTimeout(() => t.isConnected && leave(t, -8), 5200);
}

// 需要用户选时用：yes 返回 true，no 返回 false；给了 third 就多一个按钮，返回它的名字
export function ask(title, text, yes, no = _`取消`, third) {
  return new Promise(done => {
    const end = v => {
        d.close();
        d.remove();
        done(v);
      },
      d = h(
        'dialog',
        {
          oncancel: e => {
            e.preventDefault();
            end(false);
          },
        },
        h('h2', null, title),
        h('p', null, text),
        h(
          'div.row',
          null,
          h('button', { onclick: () => end(false) }, no),
          third && h('button', { onclick: () => end(third) }, third),
          h('button.main', { onclick: () => end(true) }, yes),
        ),
      );
    document.body.append(d);
    d.showModal();
  });
}

export async function copy(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch (e) {
    const a = h('textarea', { value: text });
    document.body.append(a);
    a.select();
    const ok = document.execCommand('copy');
    a.remove();
    return ok;
  }
}
// 右侧面板的两个标准件：三格数据、能折叠的分组
export const cards = list =>
  h(
    'div.cards',
    null,
    list
      .filter(Boolean)
      .map(([value, label, tone]) =>
        h('div' + (tone ? '.' + tone : ''), { title: String(value) }, h('b', null, value), h('span', null, label)),
      ),
  );
const folded = new Set(store0('folded') || []);
// 能折叠的一段：头是按钮，身子平滑收起。左栏和右侧面板都用它
export function fold(key, head, ...kids) {
  const shut = folded.has(key),
    wrap = h('div.wrap' + (shut ? '.shut' : ''), { inert: shut }, h('div', null, ...kids)),
    b = h(
      'button.ghead',
      {
        'aria-expanded': String(!shut),
        onclick: () => {
          const s = !wrap.classList.contains('shut');
          wrap.classList.toggle('shut', s);
          wrap.inert = s;
          b.setAttribute('aria-expanded', String(!s));
          s ? folded.add(key) : folded.delete(key);
          store.set('folded', [...folded]);
        },
      },
      ...head,
      icon('down'),
    );
  return [b, wrap];
}
// 点一下展开的身子：和 fold 用同一套收放动画，只是头由用的人自己画
export function drawer(...kids) {
  const inner = h('div', null, ...kids),
    el = h('div.wrap.shut', { inert: true }, inner);
  return {
    el,
    inner,
    set(on) {
      el.classList.toggle('shut', !on);
      el.inert = !on;
    },
  };
}
export const group = (ic, title, count, ...kids) =>
  h(
    'section.group',
    null,
    fold(
      title,
      [icon(ic), h('b', null, title), count != null && h('span', null, count)],
      h('div.gbody', null, ...kids),
    ),
  );

// 看大图：点一下或按 Esc 关掉
export function zoom(src) {
  const d = h('dialog.zoom', { onclick: () => d.close(), onclose: () => d.remove() }, h('img', { src, alt: '' }));
  document.body.append(d);
  d.showModal();
}

// ---------- 动画：都在 0.2 秒左右；系统关了动画效果就不播 ----------
const still = matchMedia('(prefers-reduced-motion:reduce)'),
  EASE = 'cubic-bezier(.2,.8,.2,1)';
export const play = (e, from, to = {}, ms = 200) => {
  if (e && !still.matches && !document.body.classList.contains('calm'))
    return e.animate([from, to], { duration: ms, easing: EASE });
};
export const enter = (e, x = 0, y = 0, ms = 200) =>
  play(e, { opacity: 0, transform: `translate(${x}px,${y}px)` }, { opacity: 1, transform: 'none' }, ms);
export const leave = (e, y = 0) => {
  const a = play(e, { opacity: 1 }, { opacity: 0, transform: `translateY(${y}px)` }, 130);
  if (a) a.onfinish = () => e.remove();
  else e.remove();
};
// 冒出来、收回去：高度跟着走，旁边的东西不会突然跳一下。end 是收完以后做什么
export function reveal(e, on = true, end = () => (e.hidden = true)) {
  if (on === (e.up ?? !e.hidden)) return;
  e.up = on;
  e.moving?.cancel();
  if (on) e.hidden = false;
  const flat = { height: 0, opacity: 0, marginBlock: 0, paddingBlock: 0, overflow: 'hidden' },
    full = { height: e.offsetHeight + 'px', opacity: 1, overflow: 'hidden' },
    a = e.offsetHeight > 0 && play(e, on ? flat : full, on ? full : flat, 200);
  e.moving = a || null;
  if (on) return;
  if (a) a.onfinish = end;
  else end();
}
// 列表换位：重画前记下每一行在哪，画完让它们从原来的位置滑过去，新来的淡入
export function glide(box, sel, key, change) {
  const old = $$(sel, box),
    rects = new Map(old.map(e => [e, e.getBoundingClientRect()])),
    was = new Map(old.map(e => [e.dataset[key], rects.get(e).top]));
  change();
  if (!was.size || still.matches || document.body.classList.contains('calm')) return;
  // 没了的那几行留个影子淡出去
  const now = new Set($$(sel, box).map(e => e.dataset[key])),
    gone = old.filter(e => !now.has(e.dataset[key]) && rects.get(e).height);
  if (gone.length < 6)
    for (const e of gone) {
      const r = rects.get(e);
      delete e.dataset[key];
      e.inert = true;
      e.style.cssText = `position:fixed;margin:0;pointer-events:none;left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`;
      box.append(e);
      leave(e);
    }
  for (const e of $$(sel, box)) {
    const from = was.get(e.dataset[key]);
    if (e.dataset[key] == null) continue;
    if (from == null) enter(e, 0, -6);
    else {
      const d = from - e.getBoundingClientRect().top;
      if (Math.abs(d) > 1 && Math.abs(d) < innerHeight)
        play(e, { transform: `translateY(${d}px)` }, { transform: 'none' }, 240);
    }
  }
}
// 选中的底色从上一个滑到这一个。页面会整块重画，所以记住它上次在哪、滑到了第几毫秒
const seats = new Map();
export function slide(box, key) {
  box.querySelector(':scope>.thumb')?.remove();
  const on = box.querySelector(':scope>.on');
  if (!on || !on.offsetWidth) {
    seats.delete(key);
    return;
  }
  const now = { x: on.offsetLeft, y: on.offsetTop, w: on.offsetWidth, h: on.offsetHeight },
    was = seats.get(key),
    t = h('i.thumb'),
    css = r => ({ transform: `translate(${r.x}px,${r.y}px)`, width: r.w + 'px', height: r.h + 'px' }),
    same = was && ['x', 'y', 'w', 'h'].every(k => was.to[k] === now[k]);
  Object.assign(t.style, css(now));
  box.prepend(t);
  const seat = same ? was : { to: now, from: was?.to, t: performance.now() },
    gone = performance.now() - seat.t;
  seats.set(key, seat);
  if (seat.from && gone < 240) {
    const a = play(t, css(seat.from), css(now), 240);
    if (a) a.currentTime = gone;
  }
}
// 改左右栏的宽窄：只在这一下开过渡，拖窗口时不拖泥带水
let sliding = 0;
export function reshape(change) {
  const c = document.body.classList;
  if (c.contains('ready') && !still.matches && !c.contains('calm')) {
    c.add('sliding');
    void document.body.offsetWidth;
    clearTimeout(sliding);
    sliding = setTimeout(() => c.remove('sliding'), 280);
  }
  change();
}
export const baseName = p => p.slice(p.lastIndexOf('/') + 1),
  dirName = p => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '');
export const signed = (add, cut) => h('span.pm', null, h('i.add', null, '+' + add), h('i.cut', null, '−' + cut));
function store0(k) {
  try {
    return JSON.parse(localStorage.getItem('vibec:' + k));
  } catch (e) {
    return null;
  }
}
export const ago = ms => {
  const m = Math.round((Date.now() - ms) / 60000);
  return m < 1
    ? _`刚刚`
    : m < 60
      ? _`${m} 分钟前`
      : m < 1440
        ? _`${Math.round(m / 60)} 小时前`
        : _`${Math.round(m / 1440)} 天前`;
};
export const store = {
  get: store0,
  set(k, v) {
    try {
      v == null ? localStorage.removeItem('vibec:' + k) : localStorage.setItem('vibec:' + k, JSON.stringify(v));
    } catch (e) {
      /* 存不下只影响下次恢复现场 */
    }
  },
};
