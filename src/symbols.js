// 项目里的函数、类、常量：后台扫一遍记在这里。输入提示、转到定义、悬停说明都查它。
import { api } from './api.js';
import { app } from './app.js';

let all = [],
  by = new Map(),
  root = '',
  stale = true,
  running = null;
export const symbols = () => (root === app.root ? all : []);
export const named = name => (root === app.root ? by.get(name) || [] : []);
export const foreign = p =>
  /(^|\/)(3rd[-_ ]?part|third[-_ ]?part|vendor|external|extern|deps|submodules)[^/]*\//i.test(p); // 别人写的库，排在自己的代码后面
export const touchSymbols = () => {
  stale = true;
};
export async function loadSymbols() {
  if (root !== app.root) {
    root = app.root;
    all = [];
    by = new Map();
    stale = true;
    running = null;
  }
  if (!stale) return all;
  return (running ||= (async () => {
    const at = root;
    stale = false;
    try {
      const list = await api.symbols({ root: at });
      if (at !== root) return [];
      all = list;
      by = new Map();
      list.forEach(s => (by.has(s.name) ? by.get(s.name).push(s) : by.set(s.name, [s])));
    } catch (e) {
      /* 扫不了就只用文件里的词 */
    } finally {
      if (at === root) running = null;
    }
    return all;
  })());
}
// 几个同名的，先挑归属对得上的，再把写了函数体的排前面
export function targets(name, owner = '', path = '') {
  let list = named(name);
  const own = owner && list.filter(s => s.owner.split('::').pop() === owner);
  if (own?.length) list = own;
  return [...list].sort(
    (a, b) =>
      b.def - a.def ||
      (b.path === path) - (a.path === path) ||
      foreign(a.path) - foreign(b.path) ||
      a.path.localeCompare(b.path) ||
      a.line - b.line,
  );
}
