// 图索引：按 ID / 名字查函数，按出入边查调用关系
import type { Fn, GEdge, ProjectView } from "./api";

export interface Index {
  byId: Map<string, Fn>;
  byName: Map<string, Fn[]>;
  out: Map<string, GEdge[]>;
  inc: Map<string, GEdge[]>;
}

export function buildIndex(p: ProjectView): Index {
  const byId = new Map(p.functions.map((f) => [f.id, f]));
  const byName = new Map<string, Fn[]>();
  for (const f of p.functions) (byName.get(f.name) ?? byName.set(f.name, []).get(f.name)!).push(f);
  const out = new Map<string, GEdge[]>();
  const inc = new Map<string, GEdge[]>();
  for (const e of [...p.edges, ...p.flows]) {
    (out.get(e.from) ?? out.set(e.from, []).get(e.from)!).push(e);
    (inc.get(e.to) ?? inc.set(e.to, []).get(e.to)!).push(e);
  }
  return { byId, byName, out, inc };
}

/** 按名字找项目内函数：同文件优先，其次唯一 */
export function resolveName(ix: Index, name: string, fromFile?: string): Fn | undefined {
  const c = ix.byName.get(name);
  if (!c?.length) return undefined;
  return c.find((f) => f.file === fromFile) ?? (c.length === 1 ? c[0] : undefined);
}
