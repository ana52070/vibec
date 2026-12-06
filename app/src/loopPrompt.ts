import type { ProjectView } from './api';
import type { PendingAnswer } from './answers';
import type { Request, RequestPatch, Specification } from './requests';

export interface LoopInput {
  project: Pick<ProjectView, 'root' | 'functions'>;
  requests: Request[];
  answers: PendingAnswer[];
  notes: string;
  attachNotes: boolean;
  extra: string;
  excluded?: string[];
}
export interface LoopItem { id: string; group: string; summary: string; target?: string; name?: string; text: string }

/** 选择项与预览原文使用同一份模型，默认包含所有待处理项。 */
export function loopItems(input: LoopInput): LoopItem[] {
  const { project, requests } = input;
  const label = (id?: string | null): string => {
    const fn = project.functions.find(f => f.id === id);
    const draft = requests.find(r => r.id === id);
    return fn ? `${fn.qual} [${fn.id}]（${fn.file}:${fn.line}）` : draft ? `${draft.name || '未命名草稿'} [${draft.id}]` : id || '由 AI 选择';
  };
  const spec = (s?: Specification | null) => s ? `${s.summary}\n${s.steps.map((step, i) => `   ${i + 1}. ${step}`).join('\n')}` : '';
  const items: LoopItem[] = input.answers.map(({ fn, answer }) => ({
    id: `answer:${fn.id}`, group: '⚠ 问题回答', target: fn.id, name: fn.qual,
    summary: `${answer.question} → ${answer.choice}`,
    text: `函数 ${fn.qual}（${fn.file}:${fn.line}）\n   问题：${answer.question}\n   用户回答：${answer.choice}\n   按回答处理，更新说明并去掉已解决的 note，运行 vibec answers 确认。`,
  }));
  for (const r of requests.filter(r => r.status === 'draft')) {
    const fn = project.functions.find(f => f.id === r.target);
    const group = r.kind === 'new_fn' || r.kind === 'new_thread' ? '新增' : r.kind === 'link' ? '关系' : r.kind === 'spec' ? '规格' : r.kind === 'question' ? '提问' : '修改';
    let text: string;
    if (r.kind === 'question') {
      const location = r.file ? `${r.file}${r.line ? `:${r.line[0]}-${r.line[1]}` : ''}` : fn ? `${fn.file}:${fn.line}` : '整个工程';
      text = `[id: ${r.id}] ${fn?.qual || r.target || '工程提问'}（${location}）：${r.text}${r.quote ? `\n   选中源码（仅作上下文）：\n${r.quote}` : ''}\n   只回答、不改代码；通过 vibec requests --done ${r.id} --note "<答案>" 写回答案，必要时也更新该函数说明的 note。`;
    } else {
      let detail = label(r.target);
      if (r.kind === 'new_fn') detail = `新增函数 ${r.name || '由 AI 命名'}；上级 ${label(r.parent)}；所在线程 ${label(r.lane)}`;
      if (r.kind === 'new_thread') detail = `新增线程 ${r.name}；启动者 ${label(r.parent)}`;
      if (r.kind === 'link') detail += ` ${r.linkKind === 'notify' ? '通知或传数据' : '调用'} → ${label(r.to)}`;
      if (r.kind === 'spec') detail += `\n   原说明：${spec(r.old)}\n   新规格：${spec(r.new)}`;
      text = `[id: ${r.id}] ${detail}：${r.text}`;
    }
    items.push({ id: `request:${r.id}`, group, target: r.target || undefined, name: fn?.qual || r.name || r.file || undefined, summary: r.text || `${group} ${r.name || ''}`, text });
  }
  const count = project.functions.filter(f => !f.library && (f.status === 'stale' || f.status === 'missing')).length;
  const suspectCount = project.functions.filter(f => !f.library && !!f.suspect?.length).length;
  if (count || suspectCount) {
    const summary = count ? `${count} 个函数需要补写/更新说明${suspectCount ? `（另有 ${suspectCount} 个可能过期）` : ''}` : `${suspectCount} 个函数说明可能过期`;
    const lead = count ? `${count} 个函数需要补写/更新说明${suspectCount ? `（另有 ${suspectCount} 个可能过期）` : ''}。` : `${suspectCount} 个函数说明可能过期。`;
    items.push({ id: 'base', group: '补写白话说明', summary, text: `${lead}先运行 vibec stale -l 30，优先处理线程入口、常驻循环和核心流程，补写 summary / steps / note 和积木块标签，再运行 stale 确认。${input.extra.trim() ? `\n   ${input.extra.trim()}` : ''}` });
  }
  if (input.attachNotes && input.notes.trim()) items.push({ id: 'notes', group: '笔记', summary: input.notes.trim(), text: input.notes.trim() });
  return items;
}

export function buildLoopPrompt(input: LoopInput) {
  const items = loopItems(input).filter(item => !input.excluded?.includes(item.id));
  const groups = [...new Set(items.map(item => item.group))].map(title => ({ title, items: items.filter(item => item.group === title) }));
  const summary = `本轮共 ${items.length} 项：${groups.map(g => `${g.title} ${g.items.length}`).join('、')}。`;
  const text = items.length ? `${summary}\n工程目录：${input.project.root}\n\n${groups.map(g => `## ${g.title}\n\n${g.items.map((item, i) => `${i + 1}. ${item.text}`).join('\n\n')}`).join('\n\n')}\n\n## 统一执行要求\n\n先完整阅读工程根目录的 .vibec/SKILL.md，运行 vibec requests 查看条目。仅处理本提示词列出的条目，其他未勾选项保留待处理。修改、规格、关系先用 vibec show <ID> 确认真实函数锚点，草稿 ID 按对应新增条目解析。每完成一条变更执行 vibec requests --done <id> --note "做了什么"（提问的 note 写答案）；更新白话说明与 review 审阅要点。无法完成的条目保留待处理并说明原因。` : '';
  const requests = input.requests.filter(r => r.status === 'draft' && items.some(item => item.id === `request:${r.id}`));
  return { items, groups, summary, text, requests };
}

export async function copyLoopPrompt(pendingSave: Promise<void>, read: () => Promise<Request[]>, input: LoopInput, write: (text: string) => Promise<void>, save: (patches: RequestPatch[]) => Promise<void>) {
  await pendingSave;
  const requests = await read();
  const result = buildLoopPrompt({ ...input, requests });
  await copyPreparedPrompt(result, write, save);
}

/** 预览复制固定为当前展示快照；expected 防止并发编辑被错误标记。 */
export async function copyPreparedPrompt(result: ReturnType<typeof buildLoopPrompt>, write: (text: string) => Promise<void>, save: (patches: RequestPatch[]) => Promise<void>) {
  if (!result.text) return;
  await write(result.text);
  if (result.requests.length) await save(result.requests.map(r => ({ id: r.id, status: 'sent', sentAt: Math.floor(Date.now() / 1000), expected: r })));
}
