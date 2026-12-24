// 快捷键：全局的可以改，编辑器里的和 VS Code 一样，固定不变。
import { _ } from './i18n.js';
import { store } from './ui.js';

export const GROUPS = { go: ['aim', _`去哪`], do: ['pen', _`做事`], view: ['aside', _`界面`], plug: ['plug', _`插件`] };
export const COMMANDS = [
  ['palette', _`运行命令`, 'Ctrl+Shift+P', 'go'],
  ['search', _`搜索文件、函数、步骤、需求`, 'Ctrl+P', 'go'],
  ['symbol', _`按名字找函数和类`, 'Ctrl+T', 'go'],
  ['find', _`在所有文件里搜内容`, 'Ctrl+Shift+F', 'go'],
  ['back', _`后退`, 'Alt+←', 'go'],
  ['next', _`前进`, 'Alt+→', 'go'],
  ['git', _`切到 Git`, 'Ctrl+1', 'go'],
  ['canvas', _`切到画布`, 'Ctrl+2', 'go'],
  ['files', _`切到文件`, 'Ctrl+3', 'go'],
  ['ai', _`切到 AI`, 'Ctrl+4', 'go'],
  ['new', _`新需求`, 'Ctrl+N', 'do'],
  ['save', _`保存`, 'Ctrl+S', 'do'],
  ['saveAll', _`全部保存`, 'Ctrl+Alt+S', 'do'],
  ['close', _`关掉标签`, 'Ctrl+W', 'do'],
  ['reopen', _`重新打开刚关的标签`, 'Ctrl+Shift+T', 'do'],
  ['tab', _`下一个标签`, 'Ctrl+Tab', 'do'],
  ['untab', _`上一个标签`, 'Ctrl+Shift+Tab', 'do'],
  ['terminal', _`打开或收起终端`, 'Ctrl+`', 'view'],
  ['newTerminal', _`新建终端`, 'Ctrl+Shift+`', 'view'],
  ['nav', _`收起或展开左栏`, 'Ctrl+B', 'view'],
  ['aside', _`收起或展开右栏`, 'Ctrl+Alt+B', 'view'],
  ['chat', _`打开或收起和 AI 的对话`, 'Ctrl+Alt+I', 'view'],
  ['newChat', _`新开一个对话`, 'Ctrl+Alt+N', 'view'],
  ['zoomIn', _`放大界面`, 'Ctrl+=', 'view'],
  ['zoomOut', _`缩小界面`, 'Ctrl+-', 'view'],
  ['zoom0', _`恢复 100%`, 'Ctrl+0', 'view'],
  ['settings', _`打开设置`, 'Ctrl+,', 'view'],
].map(([id, name, def, group]) => ({ id, name, def, group }));
export const FIXED = [
  [
    'edit',
    _`编辑`,
    [
      ['Ctrl+Space', _`输入提示`],
      ['Ctrl+/', _`切换注释`],
      ['Alt+↑ / ↓', _`整行上移、下移`],
      ['Shift+Alt+↑ / ↓', _`往上、往下复制一行`],
      ['Ctrl+Shift+K', _`删掉整行`],
      ['Ctrl+L', _`选中整行`],
      ['Ctrl+D', _`再选中一个相同的词`],
      [_`Alt+单击`, _`多加一个光标`],
      [_`Shift+Alt+拖动`, _`按列选`],
      ['Tab / Shift+Tab', _`缩进、退缩进`],
    ],
  ],
  [
    'jump',
    _`跳转和查找`,
    [
      [_`F12 / Ctrl+单击`, _`转到定义`],
      ['Shift+F12', _`找所有用到它的地方`],
      ['Ctrl+G', _`跳到某一行`],
      ['Ctrl+Shift+O', _`本文件里的函数`],
      ['Ctrl+F / Ctrl+H', _`在文件里查找、替换`],
      ['Ctrl+Shift+[ / ]', _`折起、展开这一段`],
      ['Alt+Z', _`自动换行`],
    ],
  ],
  [
    'tree',
    _`文件树`,
    [
      ['F2', _`重命名`],
      ['Delete', _`删到回收站`],
      ['Ctrl+C / X / V', _`复制、剪切、粘贴`],
    ],
  ],
  [
    'review',
    _`审查画布`,
    [
      ['Enter', _`看过了，下一处`],
      ['← / →', _`上一处、下一处`],
      ['Esc', _`从画布外的差异回到画布`],
    ],
  ],
];
let own = store.get('keys') || {};
export const combo = id => own[id] ?? COMMANDS.find(c => c.id === id)?.def ?? '';
export const hint = (text, id) => (combo(id) ? `${text}  ${combo(id)}` : text);
export const usedBy = (key, but) => COMMANDS.find(c => c.id !== but && combo(c.id) === key);
export const setKey = (id, key) => {
  const c = COMMANDS.find(c => c.id === id);
  if (key == null || key === c.def) delete own[id];
  else own[id] = key;
  store.set('keys', own);
};
export const isOwn = id => own[id] !== undefined;
export const resetKeys = () => {
  own = {};
  store.set('keys', null);
};
const NAMES = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ' ': 'Space',
  '+': '=',
  _: '-',
  Escape: 'Esc',
};
export function keyOf(e) {
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return '';
  const m = /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code || ''),
    k = m ? m[1] || m[2] : NAMES[e.key] || (e.key.length === 1 ? e.key.toUpperCase() : e.key);
  return [(e.ctrlKey || e.metaKey) && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', k].filter(Boolean).join('+');
}
export const commandOf = e => {
  const k = keyOf(e);
  return k && COMMANDS.find(c => combo(c.id) === k)?.id;
};
