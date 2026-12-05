import { useEffect, useSyncExternalStore } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api, inTauri } from './api';
import { DEFAULTS, mergeSettings, SETTINGS_STORAGE_KEY, type Settings } from './settingsModel';
export { DEFAULTS, type Settings } from './settingsModel';

let current = { ...DEFAULTS };
let loaded: Promise<void> | undefined;
let revision = 0;
let queue = Promise.resolve();
let pending = 0;
const subscribers = new Set<() => void>();
function accept(value: unknown) { current = mergeSettings(value); revision++; subscribers.forEach(fn => fn()); }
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
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.setProperty('--set-ui-font-size', `${settings['appearance.uiFontSize']}px`);
    const root = document.getElementById('root')!;
    root.style.zoom = String(settings['appearance.zoom'] / 100);
    root.style.height = `${10000 / settings['appearance.zoom']}%`;
  }, [settings, theme]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      if (e.key === ',') { e.preventDefault(); void api.openSettings().catch(console.error); }
      if (['=', '+', '-', '0'].includes(e.key)) {
        e.preventDefault();
        const zoom = e.key === '0' ? 100 : Math.max(80, Math.min(150, current['appearance.zoom'] + (e.key === '-' ? -10 : 10)));
        void updateSetting('appearance.zoom', zoom).catch(console.error);
      }
    };
    window.addEventListener('keydown', onKey, true); return () => window.removeEventListener('keydown', onKey, true);
  }, []);
  return null;
}
