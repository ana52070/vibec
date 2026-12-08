import { ACCENT_DEFAULT, normalizeAccent } from './themeModel.ts';
import { validAvatar } from './ui/avatarModel.ts';
export const DEFAULTS = {
  'appearance.theme': 'light' as 'light' | 'dark' | 'warm' | 'contrast' | 'system',
  'appearance.accent': ACCENT_DEFAULT,
  'appearance.avatar': '',
  'appearance.zoom': 100, 'appearance.uiFontSize': 13,
  'editor.fontFamily': '"JetBrains Mono", "Cascadia Mono", Consolas, "Microsoft YaHei UI", monospace',
  'editor.fontSize': 13, 'editor.tabSize': 4,
  'editor.wordWrap': false, 'editor.showAnnotations': true, 'editor.showGitGutter': true,
  'editor.highlightActiveLine': true,
  'editor.autoSave': 'off' as 'off' | 'blur' | 'afterDelay',
  'files.encoding': 'auto' as 'auto' | 'utf8' | 'gbk', 'files.exclude': '',
  'canvas.background': '#FFFFFF',
  'canvas.cardsPerLane': 4, 'canvas.lanesPerRow': 5, 'canvas.detail': false,
  'terminal.shell': '',
  'prompt.extra': '', 'prompt.includeSkillPath': true,
  'general.showLauncherOnClose': true, 'general.restoreTabs': true,
};
export type Settings = typeof DEFAULTS;
export const SETTINGS_STORAGE_KEY = 'vibec.settings';
const ranges: Partial<Record<keyof Settings, [number, number]>> = {
  'appearance.zoom': [80, 150], 'appearance.uiFontSize': [12, 16],
  'editor.fontSize': [8, 40], 'canvas.cardsPerLane': [3, 8], 'canvas.lanesPerRow': [3, 8],
};
const choices: Partial<Record<keyof Settings, readonly unknown[]>> = {
  'appearance.theme': ['light', 'dark', 'warm', 'contrast', 'system'], 'editor.tabSize': [2, 4, 8],
  'editor.autoSave': ['off', 'blur', 'afterDelay'], 'files.encoding': ['auto', 'utf8', 'gbk'],
};
export function mergeSettings(value: unknown): Settings {
  const result = { ...DEFAULTS };
  if (!value || typeof value !== 'object' || Array.isArray(value)) return result;
  for (const key of Object.keys(DEFAULTS) as (keyof Settings)[]) {
    const v = (value as Record<string, unknown>)[key], range = ranges[key];
    if (typeof v !== typeof DEFAULTS[key] || (choices[key] && !choices[key]!.includes(v))) continue;
    if (typeof v === 'number' && (!Number.isInteger(v) || (range && (v < range[0] || v > range[1])))) continue;
    Object.assign(result, { [key]: v });
  }
  result['appearance.accent'] = normalizeAccent(result['appearance.accent']) ?? ACCENT_DEFAULT;
  result['canvas.background'] = normalizeAccent(result['canvas.background']) ?? '#FFFFFF';
  if (!validAvatar(result['appearance.avatar'])) result['appearance.avatar'] = '';
  return result;
}
export function isExcluded(path: string, exclude: string): boolean {
  const normalize = (s: string) => s.trim().replace(/\\/g, '/').replace(/^\.\//, '').replace(/^\/+|\/+$/g, '').toLowerCase();
  const file = normalize(path);
  return exclude.split(/\r?\n/).map(normalize).filter(Boolean).some(dir => file === dir || file.startsWith(dir + '/'));
}
