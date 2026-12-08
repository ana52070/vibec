export type ExpandSize = { width: number; height: number };

/**
 * 展开卡片是锚点；只移动普通卡片，并始终从稳定的基准坐标重新计算。
 * 最多进行 12 轮，让被推动的邻居继续把碰撞传递给下一张卡片。
 */
export function resolveExpandCollisions(
  basePositions: Record<string, [number, number]>,
  sizes: Record<string, ExpandSize>,
  expandedIds: Set<string>,
  gap = 28,
): Record<string, [number, number]> {
  const positions = Object.fromEntries(Object.entries(basePositions).map(([id, p]) => [id, [...p] as [number, number]]));
  if (!expandedIds.size) return positions;
  const ids = Object.keys(positions).filter(id => sizes[id] && positions[id]);
  const movable = (id: string) => !expandedIds.has(id);

  for (let round = 0; round < 12; round++) {
    let changed = false;
    for (let i = 0; i < ids.length; i++) {
      for (let j = i + 1; j < ids.length; j++) {
        const a = ids[i], b = ids[j];
        if (!movable(a) && !movable(b)) continue;
        // 普通卡片之间保持输入顺序，避免两张卡互相反向推挤而振荡。
        const moving = movable(a) && (!movable(b) || j < i) ? a : b;
        const anchor = moving === a ? b : a;
        const p = positions[moving], q = positions[anchor];
        const size = sizes[moving], other = sizes[anchor];
        if (p[0] >= q[0] + other.width + gap || p[0] + size.width + gap <= q[0] ||
            p[1] >= q[1] + other.height + gap || p[1] + size.height + gap <= q[1]) continue;

        const dx = p[0] + size.width / 2 - q[0] - other.width / 2;
        const dy = p[1] + size.height / 2 - q[1] - other.height / 2;
        const overlapX = Math.min(p[0] + size.width + gap, q[0] + other.width + gap) - Math.max(p[0], q[0]);
        const overlapY = Math.min(p[1] + size.height + gap, q[1] + other.height + gap) - Math.max(p[1], q[1]);
        if (dy === 0 || overlapX <= overlapY) {
          p[0] = dx < 0 ? q[0] - size.width - gap : q[0] + other.width + gap;
        } else {
          p[1] = dy < 0 ? q[1] - size.height - gap : q[1] + other.height + gap;
        }
        changed = true;
      }
    }
    if (!changed) break;
  }
  return positions;
}
