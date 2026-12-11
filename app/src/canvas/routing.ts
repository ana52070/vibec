export type Point = { x: number; y: number };
export type RouteBox = Point & { width: number; height: number; id?: string };
export type RouteSide = 'top' | 'right' | 'bottom' | 'left';

const SIDE_VECTORS: Record<RouteSide, Point> = {
  top: { x: 0, y: -1 },
  right: { x: 1, y: 0 },
  bottom: { x: 0, y: 1 },
  left: { x: -1, y: 0 },
};

/** 将正交折线转为带二次曲线圆角的 SVG 路径。 */
export function roundedPath(points: Point[], radius = 10): string {
  if (!points.length) return "";
  let path = `M${points[0].x},${points[0].y}`;
  for (let i = 1; i < points.length - 1; i++) {
    const a = points[i - 1], b = points[i], c = points[i + 1];
    const ab = Math.hypot(b.x - a.x, b.y - a.y), bc = Math.hypot(c.x - b.x, c.y - b.y);
    if (!ab || !bc) continue;
    const r = Math.min(radius, ab / 2, bc / 2);
    path += ` L${b.x + (a.x - b.x) * r / ab},${b.y + (a.y - b.y) * r / ab} Q${b.x},${b.y} ${b.x + (c.x - b.x) * r / bc},${b.y + (c.y - b.y) * r / bc}`;
  }
  const last = points[points.length - 1];
  return `${path} L${last.x},${last.y}`;
}

function clearWith(list: RouteBox[], p: Point, q: Point, ignore?: readonly [string, string]): boolean {
  const vertical = Math.abs(p.x - q.x) <= 1e-6;
  const minX = Math.min(p.x, q.x), maxX = Math.max(p.x, q.x);
  const minY = Math.min(p.y, q.y), maxY = Math.max(p.y, q.y);
  for (let i = 0; i < list.length; i++) {
    const r = list[i];
    if (ignore && (r.id === ignore[0] || r.id === ignore[1])) continue;
    if (vertical) {
      if (p.x > r.x - 8 && p.x < r.x + r.width + 8 && maxY > r.y - 8 && minY < r.y + r.height + 8) return false;
    } else {
      if (p.y > r.y - 8 && p.y < r.y + r.height + 8 && maxX > r.x - 8 && minX < r.x + r.width + 8) return false;
    }
  }
  return true;
}

/** 优先使用列间通道；被卡片阻挡时在卡片外沿的可见网格上寻找最短正交路径。 */
export function routeFlow(
  start: Point,
  end: Point,
  boxes: RouteBox[],
  channel: number,
  sourceSide: number | Point,
  targetSide: number | Point,
  offset = 0,
  dragPreview = false,
  ignore?: readonly [string, string],
): Point[] {
  const gap = 18 + offset;
  const sv = typeof sourceSide === 'number' ? { x: sourceSide, y: 0 } : sourceSide;
  const tv = typeof targetSide === 'number' ? { x: targetSide, y: 0 } : targetSide;
  const a = { x: start.x + sv.x * gap, y: start.y + sv.y * gap };
  const b = { x: end.x + tv.x * gap, y: end.y + tv.y * gap };
  const compact = (ps: Point[]) => ps.filter((p, i) => !i || p.x !== ps[i - 1].x || p.y !== ps[i - 1].y)
    .filter((p, i, all) => !i || i === all.length - 1 || !(all[i - 1].x === p.x && p.x === all[i + 1].x || all[i - 1].y === p.y && p.y === all[i + 1].y));
  const clearPath = (list: RouteBox[], ps: Point[], skipIgnore = false) => {
    const ig = skipIgnore ? undefined : ignore;
    for (let i = 1; i < ps.length; i++) if (!clearWith(list, ps[i - 1], ps[i], ig)) return false;
    return true;
  };
  const direct = [a, { x: channel, y: a.y }, { x: channel, y: b.y }, b];
  // 对向水平端口按中线直接连接，短间距也不反向绕弯。
  const midX = (start.x + end.x) / 2;
  const horizontal = [{ x: midX, y: start.y }, { x: midX, y: end.y }];
  if (sv.y === 0 && tv.y === 0 && Math.sign(end.x - start.x) === sv.x && sv.x === -tv.x && clearPath(boxes, [start, ...horizontal, end])) return compact([start, ...horizontal, end]);
  // 对向竖直端口（顺序线等）按垂直中线折弯，避免短行距产生 S 形倒勾。
  const midY = (start.y + end.y) / 2;
  const vertical = [{ x: start.x, y: midY }, { x: end.x, y: midY }];
  if (sv.x === 0 && tv.x === 0 && Math.sign(end.y - start.y) === sv.y && sv.y === -tv.y && clearPath(boxes, [start, ...vertical, end])) return compact([start, ...vertical, end]);
  if (clearPath(boxes, [start, ...direct, end])) return compact([start, ...direct, end]);
  if (dragPreview) {
    // 拖动只尝试少量正交通道，松手后再运行完整避障。
    const xs = [a.x, b.x, Math.min(a.x, b.x) - gap, Math.max(a.x, b.x) + gap];
    const ys = [a.y, b.y, Math.min(a.y, b.y) - gap, Math.max(a.y, b.y) + gap];
    for (const x of xs) {
      const points = [start, a, { x, y: a.y }, { x, y: b.y }, b, end];
      if (clearPath(boxes, points)) return compact(points);
    }
    for (const y of ys) {
      const points = [start, a, { x: a.x, y }, { x: b.x, y }, b, end];
      if (clearPath(boxes, points)) return compact(points);
    }
    return compact([start, ...direct, end]);
  }
  // 仅保留端点包络范围内的障碍物，避免远端无关卡片膨胀直角网格。
  const pad = 280;
  const minX = Math.min(start.x, end.x, a.x, b.x, channel) - pad;
  const maxX = Math.max(start.x, end.x, a.x, b.x, channel) + pad;
  const minY = Math.min(start.y, end.y, a.y, b.y) - pad;
  const maxY = Math.max(start.y, end.y, a.y, b.y) + pad;
  const localBoxes: RouteBox[] = [];
  for (let i = 0; i < boxes.length; i++) {
    const r = boxes[i];
    if (ignore && (r.id === ignore[0] || r.id === ignore[1])) continue;
    if (r.x + r.width >= minX && r.x <= maxX && r.y + r.height >= minY && r.y <= maxY) localBoxes.push(r);
  }
  // 大图只检查有限条邻近通道，避免笛卡尔网格搜索阻塞主线程。
  if (localBoxes.length > 80) {
    const candidates = [...new Set(localBoxes.flatMap(r => [r.y - gap, r.y + r.height + gap]))]
      .sort((x, y) => Math.abs(x - a.y) + Math.abs(x - b.y) - Math.abs(y - a.y) - Math.abs(y - b.y));
    const lanes = [...candidates.slice(0, 16), Math.min(...candidates), Math.max(...candidates)];
    for (const y of lanes) {
      const ps = [a, { x: a.x, y }, { x: b.x, y }, b];
      if (clearPath(localBoxes, ps, true)) return compact([start, ...ps, end]);
    }
    return compact([start, ...direct, end]);
  }
  const xs = [...new Set([a.x, b.x, channel, ...localBoxes.flatMap(r => [r.x - gap, r.x + r.width + gap])])].sort((x, y) => x - y);
  const ys = [...new Set([a.y, b.y, ...localBoxes.flatMap(r => [r.y - gap, r.y + r.height + gap])])].sort((x, y) => x - y);
  const width = xs.length;
  const source = ys.indexOf(a.y) * width + xs.indexOf(a.x), target = ys.indexOf(b.y) * width + xs.indexOf(b.x);
  const point = (id: number): Point => ({ x: xs[id % width], y: ys[Math.floor(id / width)] });
  // 状态含进入方向，转弯增加成本，避免锯齿；使用二叉最小堆加速多卡拖动重算。
  const costs = new Map<number, number>([[source * 3, 0]]), previous = new Map<number, number>();
  const visited = new Set<number>();
  const heap: { key: number; f: number }[] = [{ key: source * 3, f: Math.abs(a.x - b.x) + Math.abs(a.y - b.y) }];
  const pushHeap = (key: number, f: number) => {
    let idx = heap.length;
    heap.push({ key, f });
    while (idx > 0) {
      const parent = (idx - 1) >> 1;
      if (heap[parent].f <= heap[idx].f) break;
      const tmp = heap[parent]; heap[parent] = heap[idx]; heap[idx] = tmp;
      idx = parent;
    }
  };
  const popHeap = (): number => {
    const top = heap[0].key;
    const tail = heap.pop()!;
    if (heap.length) {
      heap[0] = tail;
      let idx = 0;
      const len = heap.length;
      while (true) {
        const left = idx * 2 + 1, right = left + 1;
        let smallest = idx;
        if (left < len && heap[left].f < heap[smallest].f) smallest = left;
        if (right < len && heap[right].f < heap[smallest].f) smallest = right;
        if (smallest === idx) break;
        const tmp = heap[idx]; heap[idx] = heap[smallest]; heap[smallest] = tmp;
        idx = smallest;
      }
    }
    return top;
  };
  let finish: number | undefined;
  while (heap.length) {
    const state = popHeap();
    if (visited.has(state)) continue;
    visited.add(state);
    const id = Math.floor(state / 3), direction = state % 3, p = point(id);
    if (id === target) { finish = state; break; }
    const col = id % width, row = Math.floor(id / width);
    const next = [col > 0 ? id - 1 : -1, col < width - 1 ? id + 1 : -1, row > 0 ? id - width : -1, row < ys.length - 1 ? id + width : -1];
    const baseCost = costs.get(state)!;
    for (let i = 0; i < 4; i++) {
      const n = next[i];
      if (n < 0) continue;
      const q = point(n);
      if (!clearWith(localBoxes, p, q)) continue;
      const axis = p.y === q.y ? 1 : 2, key = n * 3 + axis;
      const cost = baseCost + Math.abs(q.x - p.x) + Math.abs(q.y - p.y) + (direction && direction !== axis ? 28 : 0);
      if (cost >= (costs.get(key) ?? Infinity)) continue;
      costs.set(key, cost); previous.set(key, state);
      pushHeap(key, cost + Math.abs(q.x - b.x) + Math.abs(q.y - b.y));
    }
  }
  // 卡片相互覆盖、端口被遮挡时，仍保留贴边的出口。
  if (finish === undefined) return compact([start, ...direct, end]);
  const middle: Point[] = [];
  for (let state: number | undefined = finish; state !== undefined; state = previous.get(state)) middle.push(point(Math.floor(state / 3)));
  return compact([start, ...middle.reverse(), end]);
}

/** 根据实际起终点与端口方向计算连线折点：共线对向且无遮挡时保持直线，否则按正交规则重算。 */
export function computeCallEdgePoints(
  start: Point,
  end: Point,
  boxes: RouteBox[],
  sourcePosition: RouteSide,
  targetPosition: RouteSide,
  offset = 0,
  tolerance = 1,
  dragPreview = false,
  ignore?: readonly [string, string],
): Point[] {
  const sv = SIDE_VECTORS[sourcePosition];
  const tv = SIDE_VECTORS[targetPosition];
  if (
    sv.x === 0 && tv.x === 0 && sv.y === -tv.y &&
    Math.sign(end.y - start.y) === sv.y &&
    Math.abs(start.x - end.x) <= tolerance
  ) {
    const midX = (start.x + end.x) / 2;
    if (clearWith(boxes, { x: midX, y: start.y }, { x: midX, y: end.y }, ignore)) {
      return [start, end];
    }
  }
  if (
    sv.y === 0 && tv.y === 0 && sv.x === -tv.x &&
    Math.sign(end.x - start.x) === sv.x &&
    Math.abs(start.y - end.y) <= tolerance
  ) {
    const midY = (start.y + end.y) / 2;
    if (clearWith(boxes, { x: start.x, y: midY }, { x: end.x, y: midY }, ignore)) {
      return [start, end];
    }
  }
  return routeFlow(start, end, boxes, (start.x + end.x) / 2, sv, tv, offset, dragPreview, ignore);
}
