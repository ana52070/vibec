// 函数负责清单纯函数：状态判定、加权负责度、入口覆盖统计与高风险排序。
// 通用模型与语言无关；入口分类通过 EntryRule 可插拔扩展。
import type { Fn, OwnershipEntry, OwnershipLevel, ProjectView } from "./api";
import type { Request } from "./requests";

export const OWNERSHIP_LEVELS = [0, 1, 2, 3] as const;

export const OWNERSHIP_LABELS: Record<OwnershipLevel, string> = {
  0: "未确认",
  1: "读懂",
  2: "审过",
  3: "实机验证",
};

export const OWNERSHIP_DESC: Record<OwnershipLevel, string> = {
  0: "尚未确认",
  1: "我看懂了它在做什么",
  2: "我检查过代码逻辑，认为正确",
  3: "我在硬件/运行环境上测试过（必须附验证记录）",
};

export type EntryKind = "interrupt" | "thread" | "normal";

/** 可插拔入口分类规则：返回 null 时继续匹配后续规则。 */
export type EntryRule = (fn: Pick<Fn, "name" | "class" | "threadEntry">) => EntryKind | null;

export const cppIsrRule: EntryRule = (fn) => {
  if (fn.class) return null;
  if (fn.name.endsWith("_IRQHandler") || fn.name.endsWith("IRQHandler") || fn.name === "SysTick_Handler" || fn.name === "HardFault_Handler" || fn.name === "PendSV_Handler") {
    return "interrupt";
  }
  return null;
};

export const genericThreadRule: EntryRule = (fn) => (fn.threadEntry || fn.name === "main" ? "thread" : null);

export const DEFAULT_ENTRY_RULES: EntryRule[] = [cppIsrRule, genericThreadRule];

export function classifyEntry(fn: Pick<Fn, "name" | "class" | "threadEntry">, rules: EntryRule[] = DEFAULT_ENTRY_RULES): EntryKind {
  for (const rule of rules) {
    const hit = rule(fn);
    if (hit) return hit;
  }
  return "normal";
}

export function isEntryStale(entry: OwnershipEntry | undefined, currentHash: string): boolean {
  return !!entry && entry.level > 0 && entry.hash !== currentHash;
}

export function effectiveLevel(entry: OwnershipEntry | undefined, currentHash: string): OwnershipLevel {
  if (!entry || entry.level === 0 || isEntryStale(entry, currentHash)) return 0;
  return entry.level;
}

export function ownershipState(fn: Pick<Fn, "hash">, entry: OwnershipEntry | undefined) {
  const stale = isEntryStale(entry, fn.hash);
  const effective = effectiveLevel(entry, fn.hash);
  const recorded: OwnershipLevel = entry?.level ?? 0;
  return { effective, recorded, stale, at: entry?.at ?? null, entry };
}

export function formatOwnershipTime(sec: number): string {
  if (!sec) return "";
  const d = new Date(sec * 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

export interface SharedWriteContext {
  mutableGlobals: Set<string>;
  syncFields: Set<string>;
}

export function createSharedWriteContext(project: Pick<ProjectView, "globals" | "classes">): SharedWriteContext {
  const mutableGlobals = new Set((project.globals ?? []).filter((g) => !g.isConst).map((g) => g.name));
  const syncFields = new Set((project.classes ?? []).flatMap((c) => c.fields.filter((fd) => fd.sync).map((fd) => `${c.name}::${fd.name}`)));
  return { mutableGlobals, syncFields };
}

export function sharedWritesOf(fn: Pick<Fn, "class" | "globals" | "fields" | "writes">, ctx?: SharedWriteContext): string[] {
  if (!fn.writes?.length) return [];
  if (!ctx) return fn.writes;
  return fn.writes.filter(
    (w) =>
      (fn.globals.includes(w) && ctx.mutableGlobals.has(w)) ||
      (!!fn.class && fn.fields.includes(w) && ctx.syncFields.has(`${fn.class}::${w}`)),
  );
}

export interface OwnershipCounts {
  unconfirmed: number;
  understood: number;
  reviewed: number;
  verified: number;
  stale: number;
}

export interface EntryCoverageItem {
  fn: Fn;
  effective: OwnershipLevel;
  recorded: OwnershipLevel;
  stale: boolean;
  entry?: OwnershipEntry;
}

export interface EntryCoverage {
  total: number;
  verified: number;
  reviewed: number;
  understood: number;
  stale: number;
  unconfirmed: number;
  items: EntryCoverageItem[];
}

export interface StaleOwnershipItem {
  fn: Fn;
  entry: OwnershipEntry;
}

export interface HighRiskItem {
  fn: Fn;
  reasons: string[];
  priority: number;
}

export interface ConfirmedItem {
  fn: Fn;
  entry: OwnershipEntry;
  effective: OwnershipLevel;
}

export interface OwnershipSummary {
  total: number;
  score: number;
  counts: OwnershipCounts;
  threadEntries: EntryCoverage;
  interruptEntries: EntryCoverage;
  staleItems: StaleOwnershipItem[];
  highRiskUnconfirmed: HighRiskItem[];
  confirmedItems: ConfirmedItem[];
}

function emptyCoverage(): EntryCoverage {
  return { total: 0, verified: 0, reviewed: 0, understood: 0, stale: 0, unconfirmed: 0, items: [] };
}

function pushCoverage(cov: EntryCoverage, fn: Fn, entry: OwnershipEntry | undefined) {
  const state = ownershipState(fn, entry);
  cov.total += 1;
  if (state.stale) cov.stale += 1;
  else if (state.effective === 3) cov.verified += 1;
  else if (state.effective === 2) cov.reviewed += 1;
  else if (state.effective === 1) cov.understood += 1;
  else cov.unconfirmed += 1;
  cov.items.push({ fn, effective: state.effective, recorded: state.recorded, stale: state.stale, entry });
}

export function summarizeOwnership(
  project: Pick<ProjectView, "functions" | "globals" | "classes">,
  entries: Record<string, OwnershipEntry> = {},
  rules: EntryRule[] = DEFAULT_ENTRY_RULES,
): OwnershipSummary {
  const ctx = createSharedWriteContext(project);
  const counts: OwnershipCounts = { unconfirmed: 0, understood: 0, reviewed: 0, verified: 0, stale: 0 };
  const threadEntries = emptyCoverage();
  const interruptEntries = emptyCoverage();
  const staleItems: StaleOwnershipItem[] = [];
  const highRiskUnconfirmed: HighRiskItem[] = [];
  const confirmedItems: ConfirmedItem[] = [];

  const nonLibrary = project.functions.filter((f) => !f.library);
  for (const fn of nonLibrary) {
    const entry = entries[fn.id];
    const state = ownershipState(fn, entry);

    if (state.stale && entry) {
      counts.stale += 1;
      staleItems.push({ fn, entry });
    } else if (state.effective === 3) {
      counts.verified += 1;
      if (entry) confirmedItems.push({ fn, entry, effective: 3 });
    } else if (state.effective === 2) {
      counts.reviewed += 1;
      if (entry) confirmedItems.push({ fn, entry, effective: 2 });
    } else if (state.effective === 1) {
      counts.understood += 1;
      if (entry) confirmedItems.push({ fn, entry, effective: 1 });
    } else {
      counts.unconfirmed += 1;
    }

    const kind = classifyEntry(fn, rules);
    if (kind === "interrupt") pushCoverage(interruptEntries, fn, entry);
    else if (kind === "thread") pushCoverage(threadEntries, fn, entry);

    if (!state.stale && state.effective === 0) {
      const shared = sharedWritesOf(fn, ctx);
      const reasons: string[] = [];
      let priority = Math.min(100, Math.max(1, fn.endLine - fn.line + 1));
      if (kind === "interrupt") {
        reasons.push("中断入口");
        priority += 400;
      } else if (kind === "thread") {
        reasons.push("线程入口");
        priority += 300;
      }
      if (shared.length) {
        reasons.push(`写共享变量（${shared.join(", ")}）`);
        priority += 200 + 20 * Math.min(5, shared.length);
      }
      if (fn.isLoop) {
        reasons.push("常驻循环");
        priority += 50;
      }
      highRiskUnconfirmed.push({ fn, reasons, priority });
    }
  }

  highRiskUnconfirmed.sort((a, b) => b.priority - a.priority || a.fn.id.localeCompare(b.fn.id));
  staleItems.sort((a, b) => b.entry.at - a.entry.at || a.fn.id.localeCompare(b.fn.id));
  confirmedItems.sort((a, b) => b.effective - a.effective || b.entry.at - a.entry.at || a.fn.id.localeCompare(b.fn.id));

  const total = nonLibrary.length;
  const weighted = counts.understood / 3 + (counts.reviewed * 2) / 3 + counts.verified;
  const score = total === 0 ? 0 : Math.round((weighted / total) * 100);

  return { total, score, counts, threadEntries, interruptEntries, staleItems, highRiskUnconfirmed, confirmedItems };
}

export function buildVerifyRequestSeed(fns: Pick<Fn, "id" | "qual" | "file" | "line">[]): Partial<Request> & Pick<Request, "kind"> {
  const list = fns.slice(0, 6);
  const names = list.map((f) => `- ${f.id}（${f.file}:${f.line}）`).join("\n");
  const extra = fns.length > 6 ? `\n等共 ${fns.length} 个函数` : "";
  return {
    kind: "question",
    ...(list.length === 1 ? { target: list[0].id, file: list[0].file, line: [list[0].line, list[0].line] as [number, number] } : {}),
    text: `请为以下待确认/高风险函数编写可执行的验证测试或实机验证步骤（列出前置条件、测试操作/命令与预期现象，不要直接修改负责等级）：\n${names}${extra}`,
  };
}
