import { deriveAccent } from './themeModel';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useSyncExternalStore } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { api, inTauri } from './api';
import { DEFAULTS, mergeSettings, SETTINGS_STORAGE_KEY, type Settings } from './settingsModel';
export { DEFAULTS, type Settings } from './settingsModel';
export const ZOOM_LEVELS = [80, 90, 100, 110, 125, 150] as const;
const normalizeZoom = (value: number) => ZOOM_LEVELS.reduce<number>((best, n) => Math.abs(n - value) < Math.abs(best - value) ? n : best, 100);

let current = { ...DEFAULTS };
let loaded: Promise<void> | undefined;
let revision = 0;
let queue = Promise.resolve();
let pending = 0;
const subscribers = new Set<() => void>();
function accept(value: unknown) { current = mergeSettings(value); current['appearance.zoom'] = normalizeZoom(current['appearance.zoom']); revision++; subscribers.forEach(fn => fn()); }
function receive(value: unknown) { if (!pending) accept(value); }
async function initialize() {
  if (!loaded) loaded = (async () => {
    const initialRevision = revision;
    if (inTauri) await listen('settings-changed', e => receive(e.payload));
    else window.addEventListener('storage', e => {
      if (e.key === SETTINGS_STORAGE_KEY || e.key === null) {
        try { receive(JSON.parse(e.newValue ?? '{}')); } catch { receive(DEFAULTS); }
      }
    });
    const value = await api.getSettings();
    if (revision === initialRevision) accept(value);
  })().catch(e => { loaded = undefined; throw e; });
  return loaded;
}
export function useSettings(): Settings {
  useEffect(() => { void initialize().catch(console.error); }, []);
  return useSyncExternalStore(fn => { subscribers.add(fn); return () => { subscribers.delete(fn); }; }, () => current);
}
function persist(next: Settings): Promise<void> {
  // 输入立即反映到界面；磁盘写入串行执行，避免慢保存使受控输入丢字。
  accept(next); pending++;
  const task = queue.then(() => api.saveSettings(next));
  queue = task.catch(() => {});
  return task.finally(() => {
    pending--;
    if (!pending) {
      const stamp = revision;
      void api.getSettings().then(value => { if (!pending && stamp === revision) accept(value); }).catch(console.error);
    }
  });
}
export async function updateSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<void> {
  await initialize();
  return persist(mergeSettings({ ...current, [key]: value }));
}
export async function resetSettings(): Promise<void> {
  await initialize();
  return persist({ ...DEFAULTS });
}
export function useResolvedTheme() {
  const settings = useSettings();
  const system = useSyncExternalStore(fn => {
    const media = matchMedia('(prefers-color-scheme: dark)'); media.addEventListener('change', fn);
    return () => media.removeEventListener('change', fn);
  }, () => matchMedia('(prefers-color-scheme: dark)').matches);
  return settings['appearance.theme'] === 'system' ? (system ? 'dark' : 'light') : settings['appearance.theme'];
}
export function SettingsEffects() {
  const settings = useSettings(), theme = useResolvedTheme();
  useEffect(()=>{
    if(!inTauri) return;
    let disposed=false;
    // 隐藏的 WebView 会暂停动画帧；用下一个任务等待 React 提交主题，避免等待首帧死锁。
    void initialize().catch(console.error).then(()=>new Promise<void>(resolve=>setTimeout(resolve,0))).then(()=>{
      if(!disposed) return invoke('window_ready');
    }).catch(console.error);
    return ()=>{disposed=true;};
  },[]);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.setProperty('--canvas-bg', settings['canvas.background']);
    const colors = deriveAccent(settings['appearance.accent'], theme);
    for (const [key, value] of Object.entries({'--accent': colors.accent, '--acc-bg': colors.background, '--on-accent': colors.onAccent})) document.documentElement.style.setProperty(key, value);
    document.documentElement.style.setProperty('--set-ui-font-size', `${settings['appearance.uiFontSize']}px`);
  }, [settings, theme]);
  useEffect(() => {
    const root = document.getElementById('root')!;
    const scale = settings['appearance.zoom'] / 100;
    if (inTauri) {
      root.style.removeProperty('zoom');
      root.style.removeProperty('height');
      void getCurrentWebview().setZoom(scale).catch(console.error);
    } else {
      root.style.zoom = String(scale);
      root.style.height = `calc(100dvh / ${scale})`;
    }
  }, [settings['appearance.zoom']]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      if (e.key === ',') { e.preventDefault(); void api.openSettings().catch(console.error); }
      if (['=', '+', '-', '0'].includes(e.key)) {
        e.preventDefault();
        const index = ZOOM_LEVELS.indexOf(current['appearance.zoom'] as typeof ZOOM_LEVELS[number]);
        const zoom = e.key === '0' ? 100 : ZOOM_LEVELS[Math.max(0, Math.min(ZOOM_LEVELS.length - 1, index + (e.key === '-' ? -1 : 1)))];
        void updateSetting('appearance.zoom', zoom).catch(console.error);
      }
    };
    window.addEventListener('keydown', onKey, true); return () => window.removeEventListener('keydown', onKey, true);
  }, []);
  return null;
}
