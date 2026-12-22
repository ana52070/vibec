// PR 是哪个工具写的：名字和图标。AI 交 PR 时自己报，后台统一过写法；以前没记的就叫 AI。
import { _ } from './i18n.js';
import { app } from './app.js';
import { h } from './ui.js';

const PICS = Object.fromEntries(
  Object.entries(import.meta.glob('./agents/*.svg', { eager: true, query: '?url', import: 'default' })).map(
    ([p, url]) => [p.slice(9, -4), url],
  ),
);
const pic = name => PICS[name.toLowerCase().replace(/\s+/g, '-')];
export const mark = name =>
  pic(name)
    ? h('img', { src: pic(name), alt: '', draggable: false })
    : h('b', null, name === 'AI' ? 'AI' : [...name][0].toUpperCase());

const submits = p => p.events.filter(e => e.kind === 'submit');
export const writer = p => submits(p).at(-1)?.by || 'AI'; // 现在这一版
export const starter = p => submits(p)[0]?.by || 'AI'; // 开工的
export const replier = (p, round) => submits(p).find(e => e.round === round + 1)?.by || writer(p); // 回应第几轮意见的
export const who = name =>
  h(
    'span.who',
    { title: name === 'AI' ? _`这个 PR 没有记下是哪个工具写的` : name },
    name !== 'AI' && h('i', null, mark(name)),
    name,
  );
export const face = name => h('i.face.' + (pic(name) ? 'bot' : 'ai'), { title: name }, mark(name));

// 提交 → 工具。从每个 PR 的最新提交往回走到起点；中途经过上一次交的版本，就换成那一次的工具
let made = {};
export function writers() {
  if (made.nodes === app.nodes && made.issues === app.issues) return made.map;
  const at = new Map(app.nodes.map(n => [n.hash, n])),
    map = new Map();
  for (const p of app.issues.flatMap(i => i.prs)) {
    const old = new Map(submits(p).map(e => [e.head, e.by || 'AI'])),
      mine = [];
    let by = writer(p),
      n = at.get(p.head);
    while (n && n.hash !== p.base) {
      by = old.get(n.hash) || by;
      mine.push([n.hash, by]);
      n = at.get(n.parents[0]);
    }
    if (!n) mine.length = Math.min(mine.length, 1); // 没走到起点，只认最新那一个，免得把别人的提交也算进来
    mine.forEach(([hash, by]) => by !== 'AI' && map.set(hash, by));
  }
  made = { nodes: app.nodes, issues: app.issues, map };
  return map;
}
