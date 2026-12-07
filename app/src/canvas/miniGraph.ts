import type { Fn, GEdge, Global, ProjectView } from '../api';

export interface MiniGraph {
  functions: Fn[];
  lanes: { id: string; title: string; functions: Fn[] }[];
  calls: GEdge[];
  variables: Global[];
  accesses: { fnId: string; variableId: string; mode: 'read' | 'write' }[];
}

/** 焦点的一跳调用子图。线程归属按最近入口计算，与完整画布一致。 */
export function buildMiniGraph(project: ProjectView | null, focusIds: string[]): MiniGraph {
  const empty: MiniGraph = { functions: [], lanes: [], calls: [], variables: [], accesses: [] };
  if (!project || !focusIds.length) return empty;
  const byId = new Map(project.functions.map(f => [f.id, f]));
  const focus = new Set(focusIds.filter(id => byId.has(id)));
  if (!focus.size) return empty;
  const calls = project.edges.filter(e => e.kind === 'call' && byId.has(e.from) && byId.has(e.to));
  const ids = new Set(focus);
  const out = new Map<string, string[]>();
  for (const e of calls) {
    if (focus.has(e.from) || focus.has(e.to)) { ids.add(e.from); ids.add(e.to); }
    const next = out.get(e.from) ?? []; next.push(e.to); out.set(e.from, next);
  }
  const roots = project.threadMap.roots.filter(id => byId.has(id) && !byId.get(id)!.library);
  const rootSet = new Set(roots), owner = new Map<string, { root: string; distance: number }>();
  for (const root of roots) {
    const queue: [string, number][] = [[root, 0]], seen = new Set([root]);
    for (let i = 0; i < queue.length; i++) {
      const [id, distance] = queue[i];
      if (!owner.has(id) || distance < owner.get(id)!.distance) owner.set(id, { root, distance });
      for (const next of out.get(id) ?? []) if (!seen.has(next) && !rootSet.has(next) && !byId.get(next)!.library) {
        seen.add(next); queue.push([next, distance + 1]);
      }
    }
  }
  const functions = project.functions.filter(f => ids.has(f.id));
  const groups = new Map<string, MiniGraph['lanes'][number]>();
  for (const fn of functions) {
    const id = owner.get(fn.id)?.root ?? 'unassigned';
    const lane = groups.get(id) ?? { id, title: byId.get(id)?.name ?? '其他函数', functions: [] };
    lane.functions.push(fn); groups.set(id, lane);
  }
  const variables: Global[] = [], accesses: MiniGraph['accesses'] = [];
  for (const variable of project.globals) {
    const users = project.functions.filter(f => f.globals.includes(variable.name) || f.writes.includes(variable.name));
    const localUsers = users.filter(f => ids.has(f.id));
    if (!localUsers.length || users.length < 2) continue;
    const variableId = `var:${variable.file}:${variable.name}`;
    variables.push(variable);
    for (const fn of localUsers) accesses.push({ fnId: fn.id, variableId, mode: fn.writes.includes(variable.name) ? 'write' : 'read' });
  }
  for (const cls of project.classes ?? []) for (const field of cls.fields) {
    if (!field.sync) continue;
    const users = project.functions.filter(f => f.class === cls.name && f.fields.includes(field.name));
    const localUsers = users.filter(f => ids.has(f.id));
    if (!localUsers.length || users.length < 2) continue;
    const name = `${cls.name}::${field.name}`, variableId = `var:${cls.file}:${name}`;
    variables.push({ name, ty: field.ty, file: cls.file, line: cls.line, isConst: false });
    for (const fn of localUsers) accesses.push({ fnId: fn.id, variableId, mode: fn.writes.includes(field.name) ? 'write' : 'read' });
  }
  return { functions, lanes: [...groups.values()], calls: calls.filter(e => ids.has(e.from) && ids.has(e.to)), variables, accesses };
}
