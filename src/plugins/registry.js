// 插件往界面里加东西都从这里登记：面板、命令。自带的终端和 SSH 走的也是这条路。
// 这个文件不依赖别的模块，谁都能引用，不会绕成一圈。
import { COMMANDS, combo } from '../keys.js';
import { store } from '../ui.js';

const panels = new Map(),
  runs = new Map(),
  heard = [];
export const onRegistry = fn => heard.push(fn);
const tell = () => heard.forEach(fn => fn());

// where: side 右边一栏 | bottom 底部面板。mount(el) 画内容，返回收尾函数
export function addPanel(p) {
  panels.set(p.id, p);
  tell();
  return () => {
    panels.delete(p.id);
    tell();
  };
}
export const panelsAt = where =>
  [...panels.values()].filter(p => p.where === where).sort((a, b) => !!b.first - !!a.first);
export const panelOf = id => panels.get(id);

// key 是默认快捷键；和别人撞了就空着，用户自己去设置里配
export function addCommand({ id, title, key = '', plugin, run }) {
  const taken = key && COMMANDS.some(c => combo(c.id) === key);
  if (!COMMANDS.some(c => c.id === id))
    COMMANDS.push({ id, name: title, def: taken ? '' : key, group: 'plug', plugin });
  runs.set(id, run);
  tell();
  return () => {
    const k = COMMANDS.findIndex(c => c.id === id);
    if (k >= 0) COMMANDS.splice(k, 1);
    runs.delete(id);
    tell();
  };
}
export const commandRun = id => runs.get(id);

// 自带的插件可以关掉
const off = new Set(store.get('plugins:off') || []);
export const isOn = id => !off.has(id);
export function turn(id, on) {
  on ? off.delete(id) : off.add(id);
  store.set('plugins:off', [...off]);
  tell();
}
