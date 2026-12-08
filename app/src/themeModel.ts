export const ACCENT_DEFAULT = '#4F46E5';
export const ACCENT_SWATCHES = ['#4F46E5', '#27272A', '#2563EB', '#047857', '#9333EA', '#C15F3C'];
export function normalizeAccent(value: string): string | null {
  const v = value.trim();
  if (/^#[\da-f]{6}$/i.test(v)) return v.toUpperCase();
  if (/^#[\da-f]{3}$/i.test(v)) return '#' + [...v.slice(1)].map(c => c + c).join('').toUpperCase();
  return null;
}
export function deriveAccent(value: string, theme: string) {
  const accent = normalizeAccent(value) ?? ACCENT_DEFAULT;
  const rgb = [1, 3, 5].map(i => parseInt(accent.slice(i, i + 2), 16));
  const linear = rgb.map(n => n / 255).map(n => n <= .04045 ? n / 12.92 : ((n + .055) / 1.055) ** 2.4);
  const luminance = linear[0] * .2126 + linear[1] * .7152 + linear[2] * .0722;
  const base = theme === 'dark' ? 24 : 255;
  const weight = theme === 'dark' ? .24 : .11;
  const background = '#' + rgb.map(n => Math.round(n * weight + base * (1 - weight)).toString(16).padStart(2, '0')).join('').toUpperCase();
  return { accent, background, onAccent: luminance > .179 ? '#18181B' : '#FFFFFF' };
}
