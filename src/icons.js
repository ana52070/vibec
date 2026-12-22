// 文件和文件夹的彩色图标。一眼认出是什么文件。
import { baseName } from './ui.js';

const text = (t, c, size = 8.6) =>
  `<text x="8" y="${8 + size * 0.36}" text-anchor="middle" font-size="${size}" font-weight="800" font-family="Segoe UI,sans-serif" letter-spacing="-.4" fill="${c}">${t}</text>`;
const line = (d, c) =>
    `<path d="${d}" fill="none" stroke="${c}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>`,
  fill = (d, c) => `<path d="${d}" fill="${c}"/>`;
const SNAKE =
  'M7.9 1.4C5.4 1.4 5 2.5 5 3.4v1.4h3.1v.6H3.7C2.4 5.4 1.4 6.3 1.4 8.1s.9 2.7 2 2.7h1.2V9.3c0-1.2 1-2 2.1-2h3c1 0 1.7-.8 1.7-1.8V3.4c0-1.2-1.1-2-3.5-2zM6.4 2.6a.6.6 0 1 1 0 1.2.6.6 0 0 1 0-1.2z';
const A = {
  c: text('C', '#3f7fd1', 11),
  cpp: text('C++', '#3f7fd1', 8.2),
  h: text('H', '#a05cc8', 11),
  hpp: text('H++', '#a05cc8', 8),
  cs: text('C#', '#3d8b52', 9),
  py: fill(SNAKE, '#3b78a8') + `<g transform="rotate(180 8 8)">${fill(SNAKE, '#e0ab24')}</g>`,
  js: text('JS', '#c39a10', 9.4),
  ts: text('TS', '#2f74c0', 9.4),
  rs: text('RS', '#b7592f', 9),
  go: text('GO', '#1a9bb8', 8.6),
  java: text('J', '#c4532f', 11),
  json: line(
    'M6 2.8c-2 0-1.6 1.6-1.6 3 0 1.3-.6 2.2-1.7 2.2 1.1 0 1.7.9 1.7 2.2 0 1.4-.4 3 1.6 3M10 2.8c2 0 1.6 1.6 1.6 3 0 1.3.6 2.2 1.7 2.2-1.1 0-1.7.9-1.7 2.2 0 1.4.4 3-1.6 3',
    '#c08a12',
  ),
  yaml: line('M3 3.5h4M3 8h2.5M8 8h5M3 12.5h2.5M8 12.5h5M8 3.5v0', '#8a63d2'),
  xml: line('M5.5 4L2 8l3.5 4M10.5 4L14 8l-3.5 4', '#cf6a34'),
  cmake:
    fill('M8 1.6L1.8 13.6 7 9.2z', '#3f7fd1') +
    fill('M8 1.6l6.2 12L8.6 8z', '#d0453b') +
    fill('M1.8 13.6h12.4L7.4 9.7z', '#3d9a55'),
  sh: line('M3 4.5L6.5 8 3 11.5M8 12h5', '#3d9a55'),
  md: line('M2 11.5v-7l3 3.5 3-3.5v7M12 4.5v7M10 9.5l2 2 2-2', '#3f7fd1'),
  conf: line('M2.5 4.5h5M11 4.5h2.5M2.5 11.5h2.5M8.5 11.5h5M9.2 2.8v3.4M6.8 9.8v3.4', '#75818e'),
  txt: line('M3 3.5h10M3 6.5h7M3 9.5h10M3 12.5h5', '#8b95a1'),
  log: line('M3 3.5h10M3 6.5h7M3 9.5h10M3 12.5h5', '#b08a5a'),
  csv: line('M2.5 3h11v10h-11zM2.5 6.4h11M2.5 9.7h11M6.4 3v10', '#3d9a55'),
  img:
    line('M2.5 3h11v10h-11zM3 11.5l3.2-3.4 2.3 2.3 1.8-1.6 2.9 2.7', '#3d9a55') +
    '<circle cx="10.6" cy="5.8" r="1.1" fill="#d99a1c"/>',
  pdf: text('PDF', '#d0453b', 7),
  git: line('M4.5 2.8v10.4M4.5 9.5c4 0 6.5-1 6.5-4.2', '#d2593a') + '<circle cx="11" cy="4.2" r="1.7" fill="#d2593a"/>',
  bin: text('01', '#8b95a1', 9),
  zip: line('M3 2.5h10v11H3zM8 2.5v1.6M8 6v1.4M8 9.2v1.5', '#a8803c'),
  web: text('&lt;&gt;', '#cf6a34', 10),
  css: text('#', '#3f7fd1', 12),
  sql: text('SQL', '#c4578e', 7),
  proto: text('PB', '#17929e', 9),
  cloud: `<g fill="#17929e"><circle cx="4" cy="5" r="1.2"/><circle cx="8" cy="3.4" r="1.2"/><circle cx="12" cy="5.4" r="1.2"/><circle cx="5.6" cy="8.6" r="1.2"/><circle cx="10" cy="8.8" r="1.2"/><circle cx="3.6" cy="12" r="1.2"/><circle cx="8" cy="12.6" r="1.2"/><circle cx="12.4" cy="11.8" r="1.2"/></g>`,
  key: line('M10.2 3a2.8 2.8 0 1 1 0 5.6A2.8 2.8 0 0 1 10.2 3zM8.2 7.8L3 13M4.6 11.4l1.6 1.6', '#c08a12'),
  any: line('M4.2 2.2h5l2.8 2.8v8.8H4.2zM9 2.4v2.8h2.8', '#8b95a1'),
};
const EXT = {
  c: 'c',
  cc: 'cpp',
  cpp: 'cpp',
  cxx: 'cpp',
  ino: 'cpp',
  cu: 'cpp',
  h: 'h',
  hh: 'hpp',
  hpp: 'hpp',
  hxx: 'hpp',
  cs: 'cs',
  py: 'py',
  pyi: 'py',
  ipynb: 'py',
  js: 'js',
  mjs: 'js',
  cjs: 'js',
  jsx: 'js',
  ts: 'ts',
  tsx: 'ts',
  rs: 'rs',
  go: 'go',
  java: 'java',
  json: 'json',
  jsonc: 'json',
  yaml: 'yaml',
  yml: 'yaml',
  xml: 'xml',
  ui: 'xml',
  qrc: 'xml',
  launch: 'xml',
  urdf: 'xml',
  cmake: 'cmake',
  sh: 'sh',
  bash: 'sh',
  bat: 'sh',
  cmd: 'sh',
  ps1: 'sh',
  md: 'md',
  markdown: 'md',
  ini: 'conf',
  cfg: 'conf',
  conf: 'conf',
  toml: 'conf',
  env: 'conf',
  properties: 'conf',
  service: 'conf',
  txt: 'txt',
  rst: 'txt',
  log: 'log',
  csv: 'csv',
  tsv: 'csv',
  xls: 'csv',
  xlsx: 'csv',
  png: 'img',
  jpg: 'img',
  jpeg: 'img',
  gif: 'img',
  webp: 'img',
  bmp: 'img',
  ico: 'img',
  svg: 'img',
  pdf: 'pdf',
  so: 'bin',
  dll: 'bin',
  a: 'bin',
  lib: 'bin',
  o: 'bin',
  exe: 'bin',
  bin: 'bin',
  dat: 'bin',
  db: 'bin',
  onnx: 'bin',
  pt: 'bin',
  zip: 'zip',
  gz: 'zip',
  tar: 'zip',
  '7z': 'zip',
  rar: 'zip',
  html: 'web',
  htm: 'web',
  vue: 'web',
  css: 'css',
  scss: 'css',
  sql: 'sql',
  proto: 'proto',
  pcd: 'cloud',
  ply: 'cloud',
  pcap: 'cloud',
  las: 'cloud',
  pem: 'key',
  key: 'key',
  crt: 'key',
};
const WHOLE = {
  'cmakelists.txt': 'cmake',
  makefile: 'sh',
  dockerfile: 'conf',
  '.gitignore': 'git',
  '.gitattributes': 'git',
  '.gitmodules': 'git',
  '.clang-format': 'conf',
  '.clang-tidy': 'conf',
  license: 'txt',
};
const wrap = (inner, cls) => {
  const t = document.createElement('template');
  t.innerHTML = `<svg class="ficon ${cls || ''}" viewBox="0 0 16 16" aria-hidden="true">${inner}</svg>`;
  return t.content.firstChild;
};
const kindOf = path => {
  const n = baseName(path).toLowerCase();
  return WHOLE[n] || EXT[n.slice(n.lastIndexOf('.') + 1)] || 'any';
};
export const fileIcon = path => wrap(A[kindOf(path)]);
export const isImage = path => kindOf(path) === 'img';

// 常见的文件夹换个颜色，其余统一用浅木色
const DIRS = [
  [/^(src|source|lib|core|app)$/i, '#5c9e74'],
  [/^(include|inc|headers?)$/i, '#a47fc9'],
  [/^(config|configs|cfg|conf|settings?)$/i, '#5a9fb0'],
  [/^(tests?|spec|unittest)$/i, '#c97fa3'],
  [/^(docs?|documents?)$/i, '#6d9bd4'],
  [/^(build|out|dist|bin|output|third_?party|3rdparty|vendor|external)$/i, '#a3a09b'],
  [/^(scripts?|tools?)$/i, '#c7955a'],
];
export const folderIcon = (name, open) => {
  const c = DIRS.find(([r]) => r.test(name.split('/').at(-1)))?.[1] || '#d4ab68';
  return wrap(
    open
      ? `<path d="M1.8 12.8V3.9c0-.6.4-1 1-1h3.3l1.4 1.5h5c.6 0 1 .4 1 1v1" fill="none" stroke="${c}" stroke-width="1.2"/><path d="M1.9 13.1l1.7-5.6c.1-.4.5-.7.9-.7h9.6c.5 0 .8.5.7.9l-1.5 4.7c-.1.4-.5.7-.9.7z" fill="${c}"/>`
      : `<path d="M1.7 4c0-.6.5-1.1 1.1-1.1h3.3l1.5 1.6h5.6c.6 0 1.1.5 1.1 1.1v6.3c0 .6-.5 1.1-1.1 1.1H2.8c-.6 0-1.1-.5-1.1-1.1z" fill="${c}"/>`,
  );
};
