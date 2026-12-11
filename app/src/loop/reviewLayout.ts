import type { ProjectView } from '../api';
import { readHiddenIds } from '../canvas/hiddenCards.ts';
import { EDGE_SIDES_VIEW } from '../canvas/edgeSides.ts';
import { FRAMEWORK_VIEW } from '../canvas/frameworkModel.ts';
import { readPageState, type PageState } from '../canvas/programPages.ts';

type Flags = Record<string, boolean>;
type EdgeSidePairs = Record<string, [number, number] | null>;
export interface PageLayoutPatch {
  positions?: Record<string, [number, number] | null>;
  expanded?: Flags;
  expandedTools?: Flags;
}
export interface ReviewLayoutPatch {
  pages?: Record<string, PageLayoutPatch>;
  hidden?: Flags;
  edgeSides?: EdgeSidePairs;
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

export function hasReviewLayoutPatch(patch: ReviewLayoutPatch | null | undefined): boolean {
  if (!patch) return false;
  if (patch.hidden && Object.keys(patch.hidden).length > 0) return true;
  if (patch.edgeSides && Object.keys(patch.edgeSides).length > 0) return true;
  if (patch.pages) {
    for (const page of Object.values(patch.pages)) {
      if (
        (page.positions && Object.keys(page.positions).length > 0) ||
        (page.expanded && Object.keys(page.expanded).length > 0) ||
        (page.expandedTools && Object.keys(page.expandedTools).length > 0)
      ) {
        return true;
      }
    }
  }
  return false;
}

export function countReviewLayoutEdits(patch: ReviewLayoutPatch | null | undefined): number {
  if (!patch) return 0;
  let count = 0;
  count += Object.keys(patch.hidden ?? {}).length;
  count += Object.keys(patch.edgeSides ?? {}).length;
  for (const page of Object.values(patch.pages ?? {})) {
    count += Object.keys(page.positions ?? {}).length;
    count += Object.keys(page.expanded ?? {}).length;
    count += Object.keys(page.expandedTools ?? {}).length;
  }
  return count;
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

export function updateReviewEdgeSides(
  patch: ReviewLayoutPatch,
  before: Record<string, [number, number]>,
  next: Record<string, [number, number]>,
): ReviewLayoutPatch {
  const edgeSides: EdgeSidePairs = {};
  for (const id of new Set([...Object.keys(before), ...Object.keys(next)])) {
    const a = before[id], b = next[id];
    if (a?.[0] !== b?.[0] || a?.[1] !== b?.[1]) edgeSides[id] = b ?? null;
  }
  if (!Object.keys(edgeSides).length) return patch;
  return { ...patch, edgeSides: { ...patch.edgeSides, ...edgeSides } };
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
  const rawPages = (views[FRAMEWORK_VIEW] ?? {}) as Record<string, PageState>;
  const pages: Record<string, PageState> = Object.fromEntries(
    Object.entries(rawPages).map(([k, v]) => [
      k,
      v && typeof v === 'object' && !Array.isArray(v)
        ? { ...v, positions: { ...(v.positions ?? {}) }, expanded: [...(v.expanded ?? [])], expandedTools: [...(v.expandedTools ?? [])] }
        : v,
    ]),
  );
  views[FRAMEWORK_VIEW] = pages as unknown as typeof views[typeof FRAMEWORK_VIEW];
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
  if (patch.edgeSides && Object.keys(patch.edgeSides).length) {
    const edgeSides = { ...(views[EDGE_SIDES_VIEW] ?? {}) };
    for (const [id, value] of Object.entries(patch.edgeSides)) {
      if (value) edgeSides[id] = value;
      else delete edgeSides[id];
    }
    views[EDGE_SIDES_VIEW] = edgeSides;
  }
  return { ...snapshot, layout: { ...snapshot.layout, views } };
}
