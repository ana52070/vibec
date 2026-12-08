export type Positions = Record<string, [number, number]>;
export interface SnapBox { id: string; x: number; y: number; width: number; height: number }
export interface AlignmentGuide { axis: 'x' | 'y'; value: number; from: number; to: number }
export const RIGHT_PAN_THRESHOLD_PX = 4;

export function shouldOpenContextMenuAfterPan(state: { distancePx: number; comboPanned: boolean }): boolean {
  return !state.comboPanned && state.distancePx <= RIGHT_PAN_THRESHOLD_PX;
}

export function snapAlignment(moving: SnapBox, others: SnapBox[], zoom: number, threshold = 6) {
 const position = { x: moving.x, y: moving.y }, guides: AlignmentGuide[] = [];
 for (const axis of ['x', 'y'] as const) {
  const size = axis === 'x' ? 'width' : 'height', cross = axis === 'x' ? 'y' : 'x', crossSize = axis === 'x' ? 'height' : 'width';
  let distance = threshold / Math.max(.035, zoom), best: {delta: number; value: number; other: SnapBox} | undefined;
  for (const other of others) { if (other.id === moving.id) continue;
   for (const a of [0, .5, 1]) for (const b of [0, .5, 1]) {
    const value = other[axis] + other[size] * b, delta = value - moving[axis] - moving[size] * a;
    if (Math.abs(delta) <= distance) { distance = Math.abs(delta); best = {delta, value, other}; }
   }
  }
  if (best) { position[axis] += best.delta; guides.push({axis, value: best.value, from: Math.min(moving[cross], best.other[cross]) - 12, to: Math.max(moving[cross] + moving[crossSize], best.other[cross] + best.other[crossSize]) + 12}); }
 }
 return {position, guides};
}

/** 已显示的坐标是事实；只有缺少节点或用户清空布局时才补算。 */
export function resolvePositions(current: Positions, ids: string[], frozen: boolean, calculate: () => Positions): Positions {
  if (frozen || ids.every(id => current[id])) return current;
  return { ...calculate(), ...current };
}

/** React Flow 的结束事件包含整组选中节点的最终坐标。 */
export function finishPositions(current: Positions, dragged: {id: string; position: {x: number; y: number}}[]): Positions {
  const next = { ...current };
  for (const node of dragged) next[node.id] = [node.position.x, node.position.y];
  return next;
}
