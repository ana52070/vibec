import type { ProjectView } from '../api';
import { readHiddenIds } from '../canvas/hiddenCards';
import { FRAMEWORK_VIEW } from '../canvas/frameworkModel';
import { readPageState, type PageState } from '../canvas/programPages';

type Flags = Record<string, boolean>;
export interface PageLayoutPatch {
  positions?: Record<string, [number, number] | null>;
  expanded?: Flags;
  expandedTools?: Flags;
}
export interface ReviewLayoutPatch {
  pages?: Record<string, PageLayoutPatch>;
  hidden?: Flags;
}

const storageKey = (root: string, prId: string, head: string) =>
  `vibec.pr-layout:${JSON.stringify([root, prId, head])}`;

export function readReviewLayout(root: string, prId: string, head: string): ReviewLayoutPatch {
  try {
    return JSON.parse(localStorage.getItem(storageKey(root, prId, head)) ?? '{}') ?? {};
  } catch {
    return {};
  }
}

export function writeReviewLayout(root: string, prId: string, head: string, patch: ReviewLayoutPatch) {
  localStorage.setItem(storageKey(root, prId, head), JSON.stringify(patch));
}

export function clearReviewLayout(root: string, prId: string, head: string) {
  try { localStorage.removeItem(storageKey(root, prId, head)); } catch { /* 已保存到工程 */ }
}

function diffFlags(before: string[], after: string[]): Flags {
  const old = new Set(before), next = new Set(after);
  return Object.fromEntries([...new Set([...old, ...next])]
    .filter(id => old.has(id) !== next.has(id)).map(id => [id, next.has(id)]));
}

export function updateReviewPage(patch: ReviewLayoutPatch, key: string, before: PageState, next: PageState): ReviewLayoutPatch {
  const positions: PageLayoutPatch['positions'] = {};
  for (const id of new Set([...Object.keys(before.positions), ...Object.keys(next.positions)])) {
    const a = before.positions[id], b = next.positions[id];
    if (a?.[0] !== b?.[0] || a?.[1] !== b?.[1]) positions[id] = b ?? null;
  }
  const expanded = diffFlags(before.expanded, next.expanded);
  const expandedTools = diffFlags(before.expandedTools, next.expandedTools);
  if (!Object.keys(positions).length && !Object.keys(expanded).length && !Object.keys(expandedTools).length) return patch;
  const previous = patch.pages?.[key];
  return { ...patch, pages: { ...patch.pages, [key]: {
    positions: { ...previous?.positions, ...positions },
    expanded: { ...previous?.expanded, ...expanded },
    expandedTools: { ...previous?.expandedTools, ...expandedTools },
  } } };
}

function applyFlags(base: Iterable<string>, changes: Flags = {}) {
  const ids = new Set(base);
  for (const [id, active] of Object.entries(changes)) {
    if (active) ids.add(id);
    else ids.delete(id);
  }
  return ids;
}

export function reviewHidden(project: ProjectView, patch: ReviewLayoutPatch) {
  return applyFlags(readHiddenIds(project.layout), patch.hidden);
}

export function projectWithReviewLayout(snapshot: ProjectView, baseline: ProjectView, patch: ReviewLayoutPatch): ProjectView {
  const views = { ...snapshot.layout.views, ...baseline.layout.views };
  const pages = { ...views[FRAMEWORK_VIEW] } as Record<string, PageState>;
  for (const [key, edits] of Object.entries(patch.pages ?? {})) {
    const state = readPageState({ ...snapshot, layout: { ...snapshot.layout, views } }, key);
    const positions = { ...state.positions };
    for (const [id, value] of Object.entries(edits.positions ?? {})) {
      if (value) positions[id] = value;
      else delete positions[id];
    }
    pages[key] = { ...state, positions, expanded: [...applyFlags(state.expanded, edits.expanded)],
      expandedTools: [...applyFlags(state.expandedTools, edits.expandedTools)] };
  }
  views[FRAMEWORK_VIEW] = pages;
  return { ...snapshot, layout: { ...snapshot.layout, views } };
}
