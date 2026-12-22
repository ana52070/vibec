// 新版本：每天看一次，有了就在右上角提醒，点一下装好并重启。能在设置里关掉。
import { _ } from './i18n.js';
import { Channel } from '@tauri-apps/api/core';
import { api } from './api.js';
import { attempt } from './app.js';
import { editor } from './editor.js';
import { running } from './plugins/builtin.js';
import { pref } from './prefs.js';
import { ask, h, store, toast } from './ui.js';

export let fresh = null; // {version, notes, date}
export async function check() {
  fresh = await api.update_check();
  store.set('update:at', Date.now());
  return fresh;
}
export async function install(show) {
  if (editor.unsaved.length && !(await editor.saveAll())) return;
  const n = (await running()).length;
  if (n && !(await ask(_`更新并重启？`, _`还有 ${n} 个终端开着，里面的程序会被结束。`, _`更新`))) return;
  const p = new Channel();
  p.onmessage = x => show?.(x.total ? Math.round((x.done / x.total) * 100) : 0);
  await attempt(() => api.update_install({ onProgress: p }));
}
const offer = () => {
  const bar = h('i');
  toast(_`Vibec ${fresh.version} 可以更新了`, {
    keep: true,
    bar,
    action: {
      label: _`更新`,
      run: () =>
        install(v => {
          bar.style.width = v + '%';
        }),
    },
  });
};
export function watch() {
  const look = async () => {
    if (!pref('updates') || Date.now() - (store.get('update:at') || 0) < 20 * 3600e3) return;
    try {
      if ((await check()) && store.get('update:skip') !== fresh.version) offer();
    } catch (e) {
      /* 断网时不打扰 */
    }
  };
  setTimeout(look, 6000);
  setInterval(look, 3600e3);
}
