export function autoSlug(title: string): string {
  return title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 48).replace(/-$/, '');
}

const VALID_SLUG = /^[a-z0-9]+(-[a-z0-9]+)*$/;

export function normalizeBranchSlug(raw: string): string {
  const s = autoSlug(raw);
  return s && VALID_SLUG.test(s) ? s : '';
}

export function localSlugCandidates(title: string, extra = ''): string[] {
  const out: string[] = [];
  const push = (value: string) => {
    const normalized = normalizeBranchSlug(value);
    if (normalized && !out.includes(normalized) && out.length < 3) out.push(normalized);
  };
  push(title);
  const titleSlug = normalizeBranchSlug(title);
  if (titleSlug) {
    const words = titleSlug.split('-');
    if (words.length >= 4) push(words.slice(0, 3).join('-'));
  }
  const extraSlug = normalizeBranchSlug(extra);
  if (extraSlug && extraSlug.includes('-')) push(extraSlug);
  if (!out.length) out.push('feature');
  return out;
}

export interface SuggestSlugsResult {
  candidates: string[];
  source: 'ai' | 'local';
  notice: string;
}

export async function suggestBranchSlugs({
  title,
  body,
  configured = true,
  requestSlugs,
  timeoutMs = 6500,
}: {
  title: string;
  body: string;
  configured?: boolean;
  requestSlugs: (title: string, body: string) => Promise<string[]>;
  timeoutMs?: number;
}): Promise<SuggestSlugsResult> {
  if (!title.trim()) return { candidates: [], source: 'local', notice: '' };
  const fallback = localSlugCandidates(title, body);
  if (!configured) {
    return {
      candidates: fallback,
      source: 'local',
      notice: '本地建议（未配置 AI 模型，可直接提交或手动修改）',
    };
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  let timedOut = false;
  try {
    const raw = await Promise.race<string[]>([
      requestSlugs(title.trim(), body.trim()),
      new Promise<string[]>((_, reject) => {
        timer = setTimeout(() => {
          timedOut = true;
          reject(new Error('timeout'));
        }, timeoutMs);
      }),
    ]);
    const valid = [...new Set(raw.map(normalizeBranchSlug).filter(Boolean))].slice(0, 3);
    if (valid.length) {
      return { candidates: valid, source: 'ai', notice: 'AI 建议（点击切换或手动修改）' };
    }
    return {
      candidates: fallback,
      source: 'local',
      notice: '本地建议（AI 返回无效短述，可直接提交或手动修改）',
    };
  } catch {
    return {
      candidates: fallback,
      source: 'local',
      notice: timedOut
        ? '本地建议（AI 起名超时，可直接提交或手动修改）'
        : '本地建议（AI 不可用，可直接提交或手动修改）',
    };
  } finally {
    if (timer !== undefined) clearTimeout(timer);
  }
}
