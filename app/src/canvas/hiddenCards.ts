import type { Fn, ProjectView } from '../api';

export const HIDDEN_FUNCTIONS_VIEW = 'framework.v4.hidden';

export interface HiddenFunctionItem {
  fn: Fn;
  inCurrentPage: boolean;
}

export function readHiddenIds(layout?: Pick<ProjectView['layout'], 'views'> | { views?: Record<string, unknown> } | null): Set<string> {
  const raw = (layout?.views as Record<string, unknown> | undefined)?.[HIDDEN_FUNCTIONS_VIEW];
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return new Set();
  const ids = new Set<string>();
  for (const [id, flag] of Object.entries(raw)) {
    if (flag === true) ids.add(id);
  }
  return ids;
}

export function writeHiddenIds(ids: ReadonlySet<string>): Record<string, true> {
  const sorted = [...ids].sort();
  const out: Record<string, true> = {};
  for (const id of sorted) out[id] = true;
  return out;
}

export function hideFunctionId(ids: ReadonlySet<string>, fnId: string): Set<string> {
  if (ids.has(fnId)) return new Set(ids);
  const next = new Set(ids);
  next.add(fnId);
  return next;
}

export function restoreFunctionId(ids: ReadonlySet<string>, fnId: string): Set<string> {
  if (!ids.has(fnId)) return new Set(ids);
  const next = new Set(ids);
  next.delete(fnId);
  return next;
}

export function filterCanvasElements<
  TNode extends { id: string; type?: string; data?: unknown },
  TEdge extends { id: string; source: string; target: string },
>(nodes: readonly TNode[], edges: readonly TEdge[], hiddenIds: ReadonlySet<string>): { nodes: TNode[]; edges: TEdge[] } {
  if (!hiddenIds.size) return { nodes: [...nodes], edges: [...edges] };
  const hiddenNodeIds = new Set<string>();
  const visibleNodes = nodes.filter(node => {
    const fnId = node.type === 'function' ? (node.data as { fn?: { id?: string } } | undefined)?.fn?.id : undefined;
    if (fnId && hiddenIds.has(fnId)) {
      hiddenNodeIds.add(node.id);
      return false;
    }
    return true;
  });
  const visibleEdges = edges.filter(edge => !hiddenNodeIds.has(edge.source) && !hiddenNodeIds.has(edge.target));
  return { nodes: visibleNodes, edges: visibleEdges };
}

export function listHiddenFunctions(
  functions: readonly Fn[],
  hiddenIds: ReadonlySet<string>,
  currentPageIds?: ReadonlySet<string> | null,
): HiddenFunctionItem[] {
  if (!hiddenIds.size) return [];
  return functions
    .filter(fn => !fn.library && hiddenIds.has(fn.id))
    .map(fn => ({
      fn,
      inCurrentPage: currentPageIds ? currentPageIds.has(fn.id) : true,
    }));
}
