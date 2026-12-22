// 没有界面的后台页，插件开着就一直在。命令写在这里，面板没打开也能用。
// A page with no interface that runs while the plugin is on. Commands live here so they work with the panel closed.
import { scan } from './scan.js';

const { lang } = await vibec.ready;

vibec.commands.on('count', async () => {
  const n = (await scan()).length;
  vibec.ui.toast(lang === 'en' ? `${n} left` : `还有 ${n} 处`);
});
