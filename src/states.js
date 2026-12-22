// 状态小图标：需求和 PR 现在怎么样，一眼认形状和颜色。悬停出文字。
import { STATE } from './app.js';

const soft = d => `<path d="${d}" fill="currentColor" opacity=".16" stroke="none"/>`,
  solid = d => `<path d="${d}" fill="currentColor" stroke="none"/>`,
  line = d => `<path d="${d}"/>`;
const ring = '<circle cx="8" cy="8" r="5.9" stroke-dasharray="2.35 2.28"/>',
  disc = '<circle cx="8" cy="8" r="6.6" fill="currentColor" stroke="none"/>';
const EYE = 'M1.5 8C3 5.2 5.2 3.8 8 3.8S13 5.2 14.5 8C13 10.8 10.8 12.2 8 12.2S3 10.8 1.5 8z',
  PEN = 'M10.8 2.7l2.5 2.5-7.1 7.1-3.1.6.6-3.1z',
  SPANNER =
    'M13.3 4.8a3.5 3.5 0 0 1-4.6 4.3l-3.9 3.9a1.35 1.35 0 0 1-1.9-1.9L6.8 7.2a3.5 3.5 0 0 1 4.3-4.6L9.2 4.5l.4 1.8 1.8.4z';
const ART = {
  review: ['me', soft(EYE) + line(EYE) + '<circle cx="8" cy="8" r="2.1" fill="currentColor" stroke="none"/>'],
  uat: [
    'me',
    '<rect x="3" y="2.9" width="10" height="11.2" rx="2" fill="currentColor" fill-opacity=".16"/>' +
      solid('M5.8 2.5c0-.6.5-1.1 1.1-1.1h2.2c.6 0 1.1.5 1.1 1.1v1.6H5.8z') +
      line('M5.6 9.2l1.7 1.7 3.2-3.6'),
  ],
  retest: [
    'me',
    '<circle cx="8" cy="8.3" r="1.5" fill="currentColor" stroke="none"/>' +
      line('M13.2 8.3A5.2 5.2 0 1 1 11.4 4.4M11.8 1.9v2.8H9'),
  ],
  ready: [
    'good',
    soft('M8 1.4a6.6 6.6 0 1 1 0 13.2A6.6 6.6 0 0 1 8 1.4z') + line('M8 10.6V4.4M5.4 6.9L8 4.3l2.6 2.6M5 12.3h6'),
  ],
  doing: [
    'ai',
    ring +
      solid(
        'M8 4.5c.45 2.1 1.4 3.05 3.5 3.5-2.1.45-3.05 1.4-3.5 3.5-.45-2.1-1.4-3.05-3.5-3.5 2.1-.45 3.05-1.4 3.5-3.5z',
      ),
  ],
  changes: ['warm', soft(PEN) + line(PEN) + line('M9.4 13.2h4')],
  conflict: [
    'warm',
    line(
      'M6.6 9.4l-1.7 1.7a2.2 2.2 0 0 1-3.1-3.1l2-2a2.2 2.2 0 0 1 3.1 0M9.4 6.6l1.7-1.7a2.2 2.2 0 0 1 3.1 3.1l-2 2a2.2 2.2 0 0 1-3.1 0M5.6 2.2l.6 1.7M10.4 13.8l-.6-1.7',
    ),
  ],
  fix: ['warm', soft(SPANNER) + line(SPANNER)],
  idle: ['ai', ring + solid('M6.6 5.6c0-.4.4-.6.7-.4l3.2 2.4c.3.2.3.6 0 .8l-3.2 2.4c-.3.2-.7 0-.7-.4z')],
  merged: [
    'done',
    '<rect x="1.4" y="1.4" width="13.2" height="13.2" rx="4.2" fill="currentColor" stroke="none"/><g stroke="var(--hole)"><circle cx="5.4" cy="4.8" r="1.15"/><circle cx="5.4" cy="11.2" r="1.15"/><circle cx="10.9" cy="8.7" r="1.15"/><path d="M5.4 6v4M5.4 6c.2 1.7 1.7 2.6 4.3 2.7"/></g>',
  ],
  done: ['done', disc + '<path d="M5 8.3l2.1 2.1 4-4.6" stroke="var(--hole)" stroke-width="1.7"/>'],
  closed: ['ai', '<circle cx="8" cy="8" r="5.9"/>' + line('M5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4')],
};
export const prIcon = p => stateIcon(p.status, STATE[p.status]),
  dutyIcon = d => stateIcon(d.st, d.text);
export function stateIcon(key, text) {
  const [tone, art] = ART[key],
    t = document.createElement('template');
  t.innerHTML = `<span class="sti sti-${tone}" role="img"><svg viewBox="0 0 16 16" aria-hidden="true">${art}</svg></span>`;
  const s = t.content.firstChild;
  s.dataset.st = key;
  s.title = text;
  s.setAttribute('aria-label', text);
  return s;
}
