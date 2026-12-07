import type { Fn, LoopState } from './api';
import type { Text } from '@codemirror/state';

export function selectionLineRange(doc: Pick<Text, 'lineAt'>, from: number, to: number): [number, number] {
  return [doc.lineAt(from).number, doc.lineAt(Math.max(from, to - 1)).number];
}

export function functionIssueBody(fn: Pick<Fn, 'name' | 'file' | 'line'>): string {
  return `涉及函数：${fn.name}（${fn.file}:${fn.line}）`;
}

export function selectionIssueBody(file: string, from: number, to: number, code: string): string {
  const fence = '`'.repeat(Math.max(3, ...Array.from(code.matchAll(/`+/g), m => m[0].length + 1)));
  return `${file}:${from}-${to}\n\n${fence}\n${code}\n${fence}`;
}

export function newIssue(body?: string, target: EventTarget = window): void {
  target.dispatchEvent(new CustomEvent('vibec:new-issue', { detail: body === undefined ? {} : { body } }));
}

export function loopCounts(state: Pick<LoopState, 'issues' | 'prs'> | null): { review: number; uat: number } {
  const active = new Set(state?.issues.filter(i => i.status !== 'closed' && i.status !== 'cancelled').map(i => i.id));
  return {
    review: state?.prs.filter(p => active.has(p.issueId) && p.status !== 'merged').length ?? 0,
    uat: state?.issues.filter(i => i.status === 'awaiting_uat').length ?? 0,
  };
}
