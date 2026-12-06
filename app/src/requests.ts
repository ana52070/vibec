import type { ProjectView } from './api';

export interface Specification { summary: string; steps: string[] }
export interface Request {
  id: string;
  kind: 'modify' | 'new_fn' | 'new_thread' | 'link' | 'spec' | 'question';
  target?: string | null;
  quote?: string | null;
  file?: string | null;
  line?: [number, number] | null;
  to?: string | null;
  linkKind?: 'call' | 'notify' | null;
  text: string;
  name?: string | null;
  lane?: string | null;
  parent?: string | null;
  old?: Specification | null;
  new?: Specification | null;
  hash?: string | null;
  status: 'draft' | 'sent' | 'done' | 'dropped';
  created: number;
  sentAt?: number | null;
  doneNote?: string | null;
  x?: number | null;
  y?: number | null;
}
export type RequestPatch = Pick<Request, 'id'> & Partial<Request> & { expected?: Request };
export const requestLabels = { modify: '修改', new_fn: '新增函数', new_thread: '新增线程', link: '新增关系', spec: '改规格', question: '提问' };
export const activeRequest = (r: Request) => r.status === 'draft' || r.status === 'sent';
export type VerifyState = 'verified' | 'mismatch' | 'unknown';
export interface VerifyResult {
  state: VerifyState;
  reason: string;
}
export type VerifyProject = Pick<ProjectView, 'functions' | 'edges'> & Partial<Pick<ProjectView, 'flows'>>;

const normFnName = (s?: string | null) => (s ?? '').trim().replace(/\(\s*\)$/, '');

export function verifyRequest(r: Request, project: VerifyProject, allRequests?: Request[]): VerifyResult | null {
  if (r.status !== 'sent' && r.status !== 'done') return null;

  const findByName = (name: string) => project.functions.filter(f => f.name === name || f.qual === name);
  const resolveEndpoint = (id?: string | null): { ids: string[]; label: string } => {
    if (!id) return { ids: [], label: '未指定' };
    const fn = project.functions.find(f => f.id === id);
    if (fn) return { ids: [fn.id], label: fn.qual || fn.name };
    const draft = allRequests?.find(x => x.id === id);
    const draftName = normFnName(draft?.name);
    if (draftName) return { ids: findByName(draftName).map(m => m.id), label: draftName };
    return { ids: [id], label: id };
  };

  if (r.kind === 'new_fn') {
    const want = normFnName(r.name);
    if (!want) return { state: 'unknown', reason: '未指定函数名，需人工确认' };
    const matches = findByName(want);
    if (!matches.length) return { state: 'mismatch', reason: `未在工程中找到函数 ${want}` };
    const parentFn = r.parent ? project.functions.find(f => f.id === r.parent) : undefined;
    if (parentFn) {
      const parentLabel = parentFn.qual || parentFn.name;
      const hasCall = project.edges.some(e => e.kind === 'call' && e.from === parentFn.id && matches.some(m => m.id === e.to));
      return hasCall
        ? { state: 'verified', reason: `函数 ${want} 已出现，且已被 ${parentLabel} 调用` }
        : { state: 'mismatch', reason: `函数已出现，但没有被 ${parentLabel} 调用` };
    }
    return { state: 'verified', reason: `函数 ${want} 已出现` };
  }

  if (r.kind === 'new_thread') {
    const want = normFnName(r.name);
    if (!want) return { state: 'unknown', reason: '未指定线程名，需人工确认' };
    const matches = findByName(want);
    if (!matches.length) return { state: 'mismatch', reason: `未在工程中找到线程函数 ${want}` };
    const entries = matches.filter(f => f.threadEntry);
    if (!entries.length) return { state: 'mismatch', reason: `函数 ${want} 已出现，但未识别为线程入口` };
    if (r.parent) {
      const starter = resolveEndpoint(r.parent);
      const hasSpawn = project.edges.some(e => e.kind === 'spawn' && starter.ids.includes(e.from) && entries.some(m => m.id === e.to));
      return hasSpawn
        ? { state: 'verified', reason: `线程入口 ${want} 已出现，且由 ${starter.label} 启动` }
        : { state: 'mismatch', reason: `线程入口 ${want} 已出现，但没有被 ${starter.label} 启动` };
    }
    return { state: 'verified', reason: `线程入口 ${want} 已出现` };
  }

  if (r.kind === 'link') {
    const from = resolveEndpoint(r.target);
    const to = resolveEndpoint(r.to);
    if (r.linkKind === 'notify') {
      const hasFlow = (project.flows ?? []).some(e => from.ids.includes(e.from) && to.ids.includes(e.to));
      return {
        state: 'unknown',
        reason: hasFlow ? 'AI 已登记数据流（非解析事实），需人工确认' : '通知/传数据需人工确认',
      };
    }
    const hasCall = project.edges.some(e => e.kind === 'call' && from.ids.includes(e.from) && to.ids.includes(e.to));
    return hasCall
      ? { state: 'verified', reason: `已存在 ${from.label} → ${to.label} 的调用` }
      : { state: 'mismatch', reason: `未找到 ${from.label} → ${to.label} 的调用` };
  }

  if (r.kind === 'modify' || r.kind === 'spec') {
    const fn = r.target ? project.functions.find(f => f.id === r.target) : undefined;
    if (!fn) return { state: 'mismatch', reason: r.target ? `找不到目标函数 ${r.target}` : '缺少目标函数' };
    const wantSummary = r.kind === 'spec' ? (r.new?.summary?.trim() ?? '') : '';
    const curSummary = r.kind === 'spec' ? (fn.annotation?.summary?.trim() ?? '') : '';
    const summaryDiff = r.kind === 'spec' && !!wantSummary && curSummary !== wantSummary;
    if (!r.hash) {
      return {
        state: 'unknown',
        reason: summaryDiff ? '缺少原函数哈希，且说明未更新为新规格，需你审阅确认' : '缺少原函数哈希，需你审阅确认',
      };
    }
    if (fn.hash === r.hash) {
      return {
        state: 'mismatch',
        reason: summaryDiff ? '目标函数代码未变化，且说明未更新为新规格' : '目标函数代码未变化',
      };
    }
    return {
      state: 'unknown',
      reason: summaryDiff ? '代码已改动，但说明未更新为新规格，是否符合要求需你审阅' : '代码已改动，是否符合要求需你审阅',
    };
  }

  // question
  if (r.status === 'done' && r.doneNote?.trim()) return { state: 'verified', reason: '已回答' };
  if (r.status === 'done') return { state: 'mismatch', reason: '已标记完成，但未填写回答' };
  return { state: 'unknown', reason: '等待回答' };
}

export function doneMismatchText(r: Request, result: VerifyResult): string {
  if (r.doneNote === '用户标记完成') return `已标记完成，但核对未通过：${result.reason}`;
  const missingCall = (r.kind === 'link' && r.linkKind !== 'notify') || (r.kind === 'new_fn' && result.reason.includes('没有被'));
  if (missingCall) return `AI 标记完成，但没找到对应的调用（${result.reason}）`;
  return `AI 标记完成，但核对未通过：${result.reason}`;
}

export function requestsPrompt(requests: Request[], project: Pick<ProjectView, 'root' | 'functions'>): string {
  const pending = requests.filter(r => r.status === 'draft');
  if (!pending.length) return '';
  const label = (id?: string | null): string => {
    const f = project.functions.find(f => f.id === id);
    if (f) return `${f.id}（${f.file}:${f.line}）`;
    const draft = requests.find(r => r.id === id);
    return draft ? `${draft.name || '未命名草稿'} [${draft.id}]` : id || '由 AI 选择';
  };
  const spec = (s?: Specification | null) => s ? `${s.summary}\n${s.steps.map((v, i) => `   ${i + 1}. ${v}`).join('\n')}` : '';
  const lines = pending.map((r, i) => {
    let detail = label(r.target);
    if (r.kind === 'new_fn') detail = `${r.parent ? `在 ${label(r.parent)} 下新增` : '新增'}：${r.name || '由 AI 命名'}${r.lane ? `；所在线程 ${label(r.lane)}` : ''}`;
    if (r.kind === 'new_thread') detail = `${r.name}；由 ${label(r.parent)} 启动`;
    if (r.kind === 'link') detail += ` ${r.linkKind === 'notify' ? '通知或传数据' : '调用'} ${label(r.to)}`;
    if (r.kind === 'spec') detail += `\n   原说明：${spec(r.old)}\n   新规格：${spec(r.new)}`;
    return `${i + 1}. [${requestLabels[r.kind]}] [id: ${r.id}] ${detail}：${r.text}`;
  });
  return `请按 vibec 变更单修改代码（先读 .vibec/SKILL.md 的“变更单”一节）。工程根目录 ${project.root}。\n\n${lines.join('\n\n')}\n\n先运行 vibec requests 查看条目；modify/spec/link 先用 vibec show <ID> 确认真实函数锚点，草稿 ID 请按对应新增条目解析。每完成一条执行 vibec requests --done <id> --note "做了什么"；完成后更新白话说明与审阅要点。无法实现或需要确认的条目保留待处理并说明原因。`;
}

/** 等待就地编辑提交，再从工程读取即将复制的快照；剪贴板写入成功才标发送。 */
export async function copyRequests(
  pendingSave: Promise<void>, read: () => Promise<Request[]>, project: Pick<ProjectView, 'root' | 'functions'>,
  writeClipboard: (text: string) => Promise<void>, save: (patches: RequestPatch[]) => Promise<void>,
  decorate: (changes: string) => string = text => text,
): Promise<void> {
  await pendingSave;
  const requests = await read();
  const included = requests.filter(r => r.status === 'draft');
  await writeClipboard(decorate(requestsPrompt(requests, project)));
  if (included.length) await save(included.map(r => ({ id: r.id, status: 'sent', sentAt: Math.floor(Date.now() / 1000), expected: r })));
}
