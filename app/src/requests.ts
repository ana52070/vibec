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
export function possiblyHandled(r: Request, project: Pick<ProjectView, 'functions'>): boolean {
  if (r.status !== 'sent') return false;
  if (r.kind === 'new_fn') return !!r.name && project.functions.some(f => f.name === r.name || f.qual === r.name);
  return ['modify', 'spec', 'link'].includes(r.kind) && !!r.hash && project.functions.some(f => f.id === r.target && f.hash !== r.hash);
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
