export type Point = { x: number; y: number };
export type RouteBox = Point & { width: number; height: number };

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

/** 优先使用列间通道；被卡片阻挡时在卡片外沿的可见网格上寻找最短正交路径。 */
export function routeFlow(start: Point, end: Point, boxes: RouteBox[], channel: number, sourceSide: number|Point, targetSide: number|Point, offset = 0): Point[] {
  const gap = 18 + offset;
  const sv=typeof sourceSide==='number'?{x:sourceSide,y:0}:sourceSide,tv=typeof targetSide==='number'?{x:targetSide,y:0}:targetSide;
  const a = { x: start.x + sv.x * gap, y: start.y + sv.y * gap };
  const b = { x: end.x + tv.x * gap, y: end.y + tv.y * gap };
  const clear = (p: Point, q: Point) => !boxes.some(r => p.x === q.x
    ? p.x > r.x - 8 && p.x < r.x + r.width + 8 && Math.max(p.y, q.y) > r.y - 8 && Math.min(p.y, q.y) < r.y + r.height + 8
    : p.y > r.y - 8 && p.y < r.y + r.height + 8 && Math.max(p.x, q.x) > r.x - 8 && Math.min(p.x, q.x) < r.x + r.width + 8);
  const compact = (ps: Point[]) => ps.filter((p, i) => !i || p.x !== ps[i - 1].x || p.y !== ps[i - 1].y)
    .filter((p, i, all) => !i || i === all.length - 1 || !(all[i - 1].x === p.x && p.x === all[i + 1].x || all[i - 1].y === p.y && p.y === all[i + 1].y));
  const clearPath = (ps: Point[]) => ps.slice(1).every((p, i) => clear(ps[i], p));
  const direct = [a, { x: channel, y: a.y }, { x: channel, y: b.y }, b];
  // 步骤到卡片的对向水平端口不需要经过任意中间通道。
  const horizontal = [a, { x: (a.x + b.x) / 2, y: a.y }, { x: (a.x + b.x) / 2, y: b.y }, b];
  if (sv.y === 0 && tv.y === 0 && Math.sign(b.x - a.x) === sv.x && sv.x === -tv.x && clearPath([start, ...horizontal, end])) return compact([start, ...horizontal, end]);
  if (direct.slice(1).every((p, i) => clear(direct[i], p))) return compact([start, ...direct, end]);
  // 大图只检查有限条邻近通道，避免笛卡尔网格搜索阻塞主线程。
  if(boxes.length>80){
    const candidates=[...new Set(boxes.flatMap(r=>[r.y-gap,r.y+r.height+gap]))]
      .sort((x,y)=>Math.abs(x-a.y)+Math.abs(x-b.y)-Math.abs(y-a.y)-Math.abs(y-b.y));
    const lanes=[...candidates.slice(0,16),Math.min(...candidates),Math.max(...candidates)];
    for(const y of lanes){const ps=[a,{x:a.x,y},{x:b.x,y},b];if(ps.slice(1).every((p,i)=>clear(ps[i],p)))return compact([start,...ps,end]);}
    return compact([start,...direct,end]);
  }
  const xs = [...new Set([a.x, b.x, channel, ...boxes.flatMap(r => [r.x - gap, r.x + r.width + gap])])].sort((x, y) => x - y);
  const ys = [...new Set([a.y, b.y, ...boxes.flatMap(r => [r.y - gap, r.y + r.height + gap])])].sort((x, y) => x - y);
  const width = xs.length;
  const source = ys.indexOf(a.y) * width + xs.indexOf(a.x), target = ys.indexOf(b.y) * width + xs.indexOf(b.x);
  const point = (id: number): Point => ({ x: xs[id % width], y: ys[Math.floor(id / width)] });
  // 状态含进入方向，转弯增加成本，避免锯齿。
  const costs = new Map<number, number>([[source * 3, 0]]), previous = new Map<number, number>();
  const open = new Set([source * 3]);
  let finish: number | undefined;
  while (open.size) {
    let state = -1, score = Infinity;
    for (const key of open) {
      const p = point(Math.floor(key / 3));
      const f = costs.get(key)! + Math.abs(p.x - b.x) + Math.abs(p.y - b.y);
      if (f < score) { score = f; state = key; }
    }
    open.delete(state);
    const id = Math.floor(state / 3), direction = state % 3, p = point(id);
    if (id === target) { finish = state; break; }
    const col = id % width, row = Math.floor(id / width);
    const next = [col > 0 ? id - 1 : -1, col < width - 1 ? id + 1 : -1, row > 0 ? id - width : -1, row < ys.length - 1 ? id + width : -1];
    for (const n of next) {
      if (n < 0) continue;
      const q = point(n);
      if (!clear(p, q)) continue;
      const axis = p.y === q.y ? 1 : 2, key = n * 3 + axis;
      const cost = costs.get(state)! + Math.abs(q.x - p.x) + Math.abs(q.y - p.y) + (direction && direction !== axis ? 28 : 0);
      if (cost >= (costs.get(key) ?? Infinity)) continue;
      costs.set(key, cost); previous.set(key, state); open.add(key);
    }
  }
  // 卡片相互覆盖、端口被遮挡时，仍保留贴边的出口。
  if (finish === undefined) return compact([start, ...direct, end]);
  const middle: Point[] = [];
  for (let state: number | undefined = finish; state !== undefined; state = previous.get(state)) middle.push(point(Math.floor(state / 3)));
  return compact([start, ...middle.reverse(), end]);
}

