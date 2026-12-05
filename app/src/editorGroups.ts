export type GroupId = 0 | 1;
export interface FileTab { id: string; rel: string; group: GroupId; dirty: boolean; line?: number; jumpKey: number }
export interface GroupsState { tabs: FileTab[]; active: [string, string | null]; current: GroupId }
export type CloseKind = "one" | "others" | "right" | "saved" | "all";
export type GroupsAction =
  | { type: "open"; rel: string; id: string; line?: number; group?: GroupId }
  | { type: "activate"; group: GroupId; id?: string }
  | { type: "dirty"; id: string; dirty: boolean }
  | { type: "close"; ids: string[] }
  | { type: "split"; id: string; newId: string }
  | { type: "move"; id: string; group: GroupId; index: number }
  /** 资源管理器改名：from 是文件或文件夹，前缀匹配的标签都换成新路径 */
  | { type: "rename"; from: string; to: string };
export const initialGroups = (): GroupsState => ({ tabs: [], active: ["canvas", null], current: 0 });

export function closeCandidates(s: GroupsState, group: GroupId, id: string, kind: CloseKind): string[] {
  const tabs = s.tabs.filter(t => t.group === group);
  const index = tabs.findIndex(t => t.id === id);
  return tabs.filter((t, i) => kind === "all" || (kind === "one" && t.id === id) || (kind === "others" && t.id !== id) || (kind === "right" && i > index) || (kind === "saved" && !t.dirty)).map(t => t.id);
}
function reconcile(s: GroupsState): GroupsState {
  const active: GroupsState["active"] = [...s.active];
  for (const g of [0, 1] as const) {
    if (!(g === 0 && active[g] === "canvas") && !s.tabs.some(t => t.group === g && t.id === active[g])) {
      if (g === 0) active[0] = s.tabs.filter(t => t.group === 0).at(-1)?.id ?? "canvas";
      else active[1] = s.tabs.filter(t => t.group === 1).at(-1)?.id ?? null;
    }
  }
  return { ...s, active, current: s.current === 1 && active[1] === null ? 0 : s.current };
}
export function reduceGroups(s: GroupsState, a: GroupsAction): GroupsState {
  switch (a.type) {
    case "open": {
      const group = a.group ?? s.current;
      const old = s.tabs.find(t => t.group === group && t.rel === a.rel);
      const id = old?.id ?? a.id;
      const tabs = old ? s.tabs.map(t => t.id === id ? { ...t, line: a.line, jumpKey: t.jumpKey + 1 } : t) : [...s.tabs, { id, rel: a.rel, group, dirty: false, line: a.line, jumpKey: 0 }];
      const active: GroupsState["active"] = [...s.active]; active[group] = id;
      return { tabs, active, current: group };
    }
    case "activate": {
      const active: GroupsState["active"] = [...s.active];
      if (a.id) active[a.group] = a.id;
      return reconcile({ ...s, active, current: a.group });
    }
    case "dirty": return { ...s, tabs: s.tabs.map(t => t.id === a.id ? { ...t, dirty: a.dirty } : t) };
    case "close": return reconcile({ ...s, tabs: s.tabs.filter(t => !a.ids.includes(t.id)) });
    case "split": {
      const tab = s.tabs.find(t => t.id === a.id);
      return tab ? reduceGroups(s, { type: "open", group: 1, rel: tab.rel, line: tab.line, id: a.newId }) : s;
    }
    case "rename": {
      const hit = (rel: string) => rel === a.from || rel.startsWith(a.from + "/");
      return { ...s, tabs: s.tabs.map(t => hit(t.rel) ? { ...t, rel: a.to + t.rel.slice(a.from.length) } : t) };
    }
    case "move": {
      const tab = s.tabs.find(t => t.id === a.id);
      if (!tab) return s;
      const duplicate = s.tabs.find(t => t.group === a.group && t.rel === tab.rel && t.id !== tab.id);
      if (duplicate) return reduceGroups(s, { type: "activate", group: a.group, id: duplicate.id });
      const target = s.tabs.filter(t => t.group === a.group);
      const before = target.findIndex(t => t.id === tab.id);
      const index = Math.max(0, a.index - (before >= 0 && before < a.index ? 1 : 0));
      const rest = target.filter(t => t.id !== tab.id);
      rest.splice(Math.min(index, rest.length), 0, { ...tab, group: a.group });
      const active: GroupsState["active"] = [...s.active]; active[a.group] = tab.id;
      return reconcile({ tabs: [...s.tabs.filter(t => t.group !== a.group && t.id !== tab.id), ...rest], active, current: a.group });
    }
  }
}
