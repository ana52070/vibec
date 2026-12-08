export interface ContextItem {
  kind: 'issue' | 'comment' | 'function' | 'snippet' | 'annot';
  id: string | number;
  label: string;
  payload: { fnIds?: string[]; allMissing?: boolean; stale?: boolean; prId?: string; file?: string; line?: number; endLine?: number; name?: string; code?: string; text?: string };
}

export const HISTORY_STORAGE_KEY = 'vibec.composer.history';
export const MAX_HISTORY = 40;

export interface ComposerHistoryEntry {
  id: string;
  root: string;
  at: number;
  text: string;
  count: number;
}

export function parseHistory(raw: string | null): ComposerHistoryEntry[] {
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is ComposerHistoryEntry =>
          !!item &&
          typeof item === 'object' &&
          typeof (item as ComposerHistoryEntry).id === 'string' &&
          typeof (item as ComposerHistoryEntry).root === 'string' &&
          typeof (item as ComposerHistoryEntry).at === 'number' &&
          Number.isFinite((item as ComposerHistoryEntry).at) &&
          typeof (item as ComposerHistoryEntry).text === 'string' &&
          typeof (item as ComposerHistoryEntry).count === 'number',
      )
      .slice(0, MAX_HISTORY);
  } catch {
    return [];
  }
}

export function addContextItem(items: ContextItem[], item: ContextItem): ContextItem[] {
  const index = items.findIndex(i => i.kind === item.kind && i.id === item.id);
  return index < 0 ? [...items, item] : items.map((i, n) => n === index ? item : i);
}

export function promptOptions(items: ContextItem[], extra: string, globalExtra: string, includeDrafts = false) {
  const contexts = items.filter(i => i.kind === 'function' || i.kind === 'snippet').map(i => {
    const p = i.payload, code = p.code ?? '';
    const fence = '`'.repeat(Math.max(3, ...[...code.matchAll(/`+/g)].map(m => m[0].length + 1)));
    return `### ${i.label}\n${p.file ?? ''}:${p.line ?? 1}${p.endLine ? `-${p.endLine}` : ''}${p.name ? ` · ${p.name}` : ''}\n${p.text ?? ''}${code ? `\n${fence}\n${code}\n${fence}` : ''}`;
  });
  const tasks = items.filter(i => i.kind === 'annot');
  return {
    ...(tasks.length ? { annotate: { fnIds: [...new Set(tasks.flatMap(i => i.payload.fnIds ?? []))], allMissing: tasks.some(i => i.payload.allMissing), stale: tasks.some(i => i.payload.stale) } } : {}),
    issues: [...new Set(items.filter(i => i.kind === 'issue').map(i => Number(i.id)))],
    // loopPrompt 的 comments 参数是 PR ID 列表，服务端会带入其中未解决的评论。
    comments: [...new Set(items.filter(i => i.kind === 'comment').map(i => i.payload.prId ?? String(i.id)))],
    extra: [globalExtra.trim(), extra.trim(), ...contexts].filter(Boolean).join('\n\n'),
    includeDrafts: Boolean(includeDrafts),
  };
}

/** 加入上下文后两秒内忽略外部点击；Esc 始终可收起。 */
export function canCollapseComposer(now: number, lastAddedAt: number | null): boolean {
  return lastAddedAt === null || now - lastAddedAt >= 2000;
}
