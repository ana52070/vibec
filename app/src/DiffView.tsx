// 单个函数的新旧对比（按行 LCS），只看这个函数，不看整个文件
import { useMemo } from "react";
import type { ChangedFn } from "./api";

type Line = { t: " " | "+" | "-"; text: string; o?: number; n?: number };

function diffLines(a: string[], b: string[]): Line[] {
  const n = a.length, m = b.length;
  if (n * m > 4_000_000) return [...a.map((text) => ({ t: "-" as const, text })), ...b.map((text) => ({ t: "+" as const, text }))];
  // LCS 长度表（从尾部算）
  const dp = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
  const out: Line[] = [];
  let i = 0, j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) (out.push({ t: " ", text: a[i++] }), j++);
    // 同等情况下先出删除行，再出新增行（和 git diff 一致）
    else if (i < n && (j >= m || dp[i + 1][j] >= dp[i][j + 1])) out.push({ t: "-", text: a[i++] });
    else out.push({ t: "+", text: b[j++] });
  }
  return out;
}

export default function DiffView({ c }: { c: ChangedFn }) {
  const lines = useMemo(() => {
    const a = c.old ? c.old.split("\n") : [];
    const b = c.new ? c.new.split("\n") : [];
    const ls = diffLines(a, b);
    // 补行号
    let o = c.oldLine ?? 1, n = c.line ?? 1;
    for (const l of ls) {
      if (l.t !== "+") l.o = o++;
      if (l.t !== "-") l.n = n++;
    }
    return ls;
  }, [c]);
  const add = lines.filter((l) => l.t === "+").length;
  const del = lines.filter((l) => l.t === "-").length;
  return (
    <div className="diff">
      <div className="diff-h">
        <span className={`chg k-${c.kind}`}>{{ added: "新增", modified: "修改", deleted: "删除" }[c.kind]}</span>
        <span className="mono">{c.file}</span>
        <span className="diff-n">
          <b className="add">+{add}</b> <b className="del">−{del}</b>
        </span>
      </div>
      <div className="diff-body">
        {lines.map((l, i) => (
          <div key={i} className={`dl t${l.t === "+" ? "a" : l.t === "-" ? "d" : "c"}`}>
            <span className="ln">{l.o ?? ""}</span>
            <span className="ln">{l.n ?? ""}</span>
            <span className="sg">{l.t}</span>
            <code>{l.text || " "}</code>
          </div>
        ))}
      </div>
    </div>
  );
}
