import type { Finding, FindingSeverity } from "./api";

const ORDER: Record<FindingSeverity, number> = { error: 0, warn: 1, info: 2 };

export const SEVERITY_LABELS: Record<FindingSeverity, string> = {
  error: "错误",
  warn: "警告",
  info: "提示",
};

export function compareFindings(a: Finding, b: Finding): number {
  return ORDER[a.severity] - ORDER[b.severity] || a.file.localeCompare(b.file) || a.line - b.line || a.rule.localeCompare(b.rule);
}

export function findingsForFunction(findings: Finding[] | undefined, fnId: string): Finding[] {
  if (!findings?.length) return [];
  return findings.filter((f) => f.function === fnId).sort(compareFindings);
}

export function findingsForVar(findings: Finding[] | undefined, varKey: string): Finding[] {
  if (!findings?.length) return [];
  const name = varKey.startsWith("g:") || varKey.startsWith("m:") ? varKey.slice(2) : varKey;
  return findings.filter((f) => f.related?.[0] === name).sort(compareFindings);
}

export function findingCounts(findings: Finding[] | undefined): { total: number; error: number; warn: number; info: number } {
  let error = 0;
  let warn = 0;
  let info = 0;
  for (const f of findings ?? []) {
    if (f.severity === "error") error++;
    else if (f.severity === "warn") warn++;
    else info++;
  }
  return { total: error + warn + info, error, warn, info };
}

export function highestSeverity(findings: Finding[] | undefined): FindingSeverity | null {
  if (!findings?.length) return null;
  if (findings.some((f) => f.severity === "error")) return "error";
  if (findings.some((f) => f.severity === "warn")) return "warn";
  return "info";
}

export function groupFindingsBySeverity(findings: Finding[] | undefined): { severity: FindingSeverity; label: string; items: Finding[] }[] {
  const list = [...(findings ?? [])].sort(compareFindings);
  const groups: { severity: FindingSeverity; label: string; items: Finding[] }[] = [];
  for (const severity of ["error", "warn", "info"] as const) {
    const items = list.filter((f) => f.severity === severity);
    if (items.length) groups.push({ severity, label: SEVERITY_LABELS[severity], items });
  }
  return groups;
}

export function buildFixRequestText(f: Finding): string {
  return `请修复代码检查问题 [${f.rule}]（${f.file}:${f.line}）：\n${f.message}`;
}

export interface VarConflictInfo {
  conflict: boolean;
  findings: Finding[];
  rowTitle: string;
  cellTitles: (string | undefined)[];
}

export function varConflictInfo(
  row: { key: string; name: string; ty: string; cells: ("w" | "r" | "")[] },
  findings: Finding[] | undefined,
  lanes?: { members: string[] }[],
): VarConflictInfo {
  const matched = findingsForVar(findings, row.key);
  if (!matched.length) {
    return {
      conflict: false,
      findings: [],
      rowTitle: `${row.ty} ${row.name}`.trim(),
      cellTitles: row.cells.map(() => undefined),
    };
  }
  const rowTitle = `${row.ty} ${row.name}\n` + matched.map((f) => `[${SEVERITY_LABELS[f.severity]}] ${f.message}`).join("\n");
  const cellTitles = row.cells.map((cell, idx) => {
    if (!cell) return undefined;
    const members = new Set(lanes?.[idx]?.members ?? []);
    const relevant = matched.filter((f) => {
      if (f.rule === "freertos/missing-volatile") return true;
      if (f.function && members.has(f.function)) return true;
      if (f.related?.some((id) => members.has(id))) return true;
      return cell === "w";
    });
    if (!relevant.length) return undefined;
    return relevant.map((f) => `[${SEVERITY_LABELS[f.severity]}] ${f.message}`).join("\n");
  });
  return { conflict: true, findings: matched, rowTitle, cellTitles };
}
