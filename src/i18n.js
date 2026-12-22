// 界面语言。源码里直接写中文：_`第 ${n} 行`；英文放在 en.js，键就是去掉变量后的中文。
// 这个文件最先加载，不依赖别的模块，所以写在模块顶层的文字也能翻译。换语言要重新加载页面。
import en from './en.js';

const picked = (() => {
  try {
    return JSON.parse(localStorage.getItem('vibec:prefs'))?.lang;
  } catch (e) {
    return '';
  }
})();
export const lang = picked || (navigator.language.toLowerCase().startsWith('zh') ? 'zh' : 'en');
export const missing = new Set(); // 漏翻的，自动检查会看

// 英文分单复数：'{0|step|steps}' 遇到 1 用前一个
const fill = (text, args) =>
  text.replace(/\{(\d)(?:\|([^|}]*)\|([^}]*))?\}/g, (all, k, one, many) =>
    one === undefined ? args[k] : `${args[k]} ${Number(args[k]) === 1 ? one : many}`,
  );
export function _(parts, ...args) {
  if (typeof parts === 'string') parts = [parts];
  if (lang !== 'en') return parts.reduce((s, p, k) => s + args[k - 1] + p);
  const key = parts.reduce((s, p, k) => s + `{${k - 1}}` + p),
    hit = en[key];
  if (hit === undefined) {
    missing.add(key);
    return fill(key, args);
  }
  return fill(hit, args);
}
document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
