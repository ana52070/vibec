// 与语言无关的静态代码事实提取：线程归属与共享变量读写（仅依赖解析图谱，不包含 AI 语义）
import type { Fn } from "./api";
import type { Index } from "./graph";

const MAX_THREAD_DEPTH = 8;

export interface VarAccess {
  name: string;
  write: boolean;
}

const isThreadRoot = (f: Fn) => f.threadEntry || f.name === "main";

/**
 * 按静态解析的 call 边反向追溯函数所属线程根（与 vibec-core threads.rs 的 MAX_DEPTH = 8 对齐）。
 * 忽略 library 函数、非 call 边（如 flow/spawn），且不穿过其他线程根继续上溯。
 */
export function threadsOfFn(fn: Fn, ix: Index): Fn[] {
  if (fn.library) return [];
  if (isThreadRoot(fn)) return [fn];
  const roots = new Map<string, Fn>();
  const seen = new Set<string>([fn.id]);
  const queue: [string, number][] = [[fn.id, 0]];
  for (let head = 0; head < queue.length; head++) {
    const [cur, depth] = queue[head];
    if (depth >= MAX_THREAD_DEPTH) continue;
    for (const e of ix.inc.get(cur) ?? []) {
      if (e.kind !== "call") continue;
      const caller = ix.byId.get(e.from);
      if (!caller || caller.library) continue;
      if (isThreadRoot(caller)) {
        roots.set(caller.id, caller);
        continue;
      }
      if (!seen.has(caller.id)) {
        seen.add(caller.id);
        queue.push([caller.id, depth + 1]);
      }
    }
  }
  return [...roots.values()].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

/** 提取函数实际读写的全局变量与类成员（纯静态解析事实）。 */
export function sharedVarsOfFn(fn: Fn): { globals: VarAccess[]; fields: VarAccess[] } {
  const writes = new Set(fn.writes);
  return {
    globals: fn.globals.map((name) => ({ name, write: writes.has(name) })),
    fields: fn.fields.map((name) => ({ name, write: writes.has(name) })),
  };
}
