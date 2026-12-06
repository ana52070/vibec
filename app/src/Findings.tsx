import { useState } from "react";
import type { Finding, FindingSeverity } from "./api";
import type { Index } from "./graph";
import { SEVERITY_LABELS, findingCounts, groupFindingsBySeverity, highestSeverity } from "./findingsModel";

/** 画布卡片头部小徽标：仅在存在检查问题时显示，悬浮展示首条信息 */
export function FindingBadge({ findings }: { findings?: Finding[] }) {
  if (!findings?.length) return null;
  const sev = highestSeverity(findings);
  if (!sev) return null;
  const sorted = groupFindingsBySeverity(findings).flatMap((g) => g.items);
  const first = sorted[0];
  const tip = sorted.length > 1 ? `[${SEVERITY_LABELS[first.severity]}] ${first.message}（共 ${sorted.length} 项检查问题）` : `[${SEVERITY_LABELS[first.severity]}] ${first.message}`;
  return (
    <span className={`chk-badge chk-${sev}`} title={tip} aria-label={`代码检查 ${sorted.length} 个问题`}>
      {sev === "error" ? "✕" : sev === "warn" ? "!" : "i"} {sorted.length}
    </span>
  );
}

/** 右侧详情「代码检查」区块（确定性事实级检查结果，支持一键加入变更单让 AI 修复） */
export function FindingsSection({
  findings,
  onFix,
  onOpenFile,
}: {
  findings?: Finding[];
  onFix?: (f: Finding) => void;
  onOpenFile?: (rel: string, line: number) => void;
}) {
  if (!findings?.length) return null;
  const groups = groupFindingsBySeverity(findings).flatMap((g) => g.items);
  return (
    <div className="chk-sec" aria-label="代码检查">
      <div className="chk-sec-h">
        <span className="ins-h">代码检查 · {groups.length}</span>
        <span className="chk-fact">确定性事实</span>
      </div>
      <div className="chk-list">
        {groups.map((f, i) => (
          <div key={`${f.rule}:${f.file}:${f.line}:${i}`} className={`chk-item chk-${f.severity}`}>
            <div className="chk-item-top">
              <span className={`chk-sev chk-${f.severity}`}>{SEVERITY_LABELS[f.severity]}</span>
              <code className="chk-rule">{f.rule}</code>
              {onOpenFile ? (
                <button type="button" className="chk-loc" onClick={() => onOpenFile(f.file, f.line)} title="打开源码定位">
                  {f.file}:{f.line}
                </button>
              ) : (
                <span className="chk-loc">{f.file}:{f.line}</span>
              )}
            </div>
            <div className="chk-msg">{f.message}</div>
            {onFix && (
              <div className="chk-item-act">
                <button type="button" className="chk-fix" onClick={() => onFix(f)}>
                  让 AI 修复
                </button>
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}

/** 右侧「检查」面板：汇总全部检查问题，按严重度分组，支持点击定位到画布卡片 */
export function ChecksPanel({
  findings,
  ix,
  onLocate,
  onLocateVar,
  onOpenFile,
  onFix,
}: {
  findings?: Finding[];
  ix: Index;
  onLocate: (id: string) => void;
  onLocateVar?: (varKey: string) => void;
  onOpenFile: (rel: string, line: number) => void;
  onFix: (f: Finding) => void;
}) {
  const [filter, setFilter] = useState<FindingSeverity | "all">("all");
  const counts = findingCounts(findings);
  const filtered = filter === "all" ? findings : findings?.filter((f) => f.severity === filter);
  const groups = groupFindingsBySeverity(filtered);

  const locateFinding = (f: Finding) => {
    if (f.function && ix.byId.has(f.function)) {
      onLocate(f.function);
      return;
    }
    const relatedVar = f.related?.[0];
    if (relatedVar && onLocateVar && (f.rule === "freertos/missing-volatile" || f.rule === "concurrency/shared-global-race" || f.rule === "concurrency/shared-field-race")) {
      onLocateVar(relatedVar.includes("::") ? `m:${relatedVar}` : `g:${relatedVar}`);
      return;
    }
    const firstFn = f.related?.find((id) => ix.byId.has(id));
    if (firstFn) onLocate(firstFn);
    else onOpenFile(f.file, f.line);
  };

  return (
    <div className="chk-panel">
      <header className="chk-panel-head">
        <div className="chk-panel-title">
          <strong>代码检查</strong>
          <span className="chk-fact">确定性事实</span>
        </div>
        <div className="chk-panel-stats">
          {counts.total === 0 ? "未发现问题" : `共 ${counts.total} 个问题（错误 ${counts.error} / 警告 ${counts.warn} / 提示 ${counts.info}）`}
        </div>
        {counts.total > 0 && (
          <div className="chk-filters" role="group" aria-label="按严重度过滤">
            {(
              [
                ["all", `全部 ${counts.total}`],
                ["error", `错误 ${counts.error}`],
                ["warn", `警告 ${counts.warn}`],
                ["info", `提示 ${counts.info}`],
              ] as const
            ).map(([key, label]) => (
              <button key={key} type="button" aria-pressed={filter === key} onClick={() => setFilter(key)}>
                {label}
              </button>
            ))}
          </div>
        )}
      </header>
      <div className="chk-panel-body">
        {!groups.length ? (
          <div className="gp-empty">{counts.total === 0 ? "确定性检查通过，没有发现风险问题。" : "当前筛选条件下没有检查问题。"}</div>
        ) : (
          groups.map((g) => (
            <section key={g.severity} className="chk-group">
              <div className="chk-group-h">
                <span className={`chk-sev chk-${g.severity}`}>{g.label}</span>
                <span>{g.items.length} 项</span>
              </div>
              {g.items.map((f, i) => {
                const fn = f.function ? ix.byId.get(f.function) : undefined;
                const title = fn ? fn.qual : f.related?.[0] ?? "全局变量";
                return (
                  <article key={`${f.rule}:${f.file}:${f.line}:${i}`} className={`chk-row chk-${f.severity}`} onClick={() => locateFinding(f)}>
                    <div className="chk-row-h">
                      <strong className="mono">{title}</strong>
                      <code className="chk-rule">{f.rule}</code>
                    </div>
                    <div className="chk-row-loc dim small mono">
                      {f.file}:{f.line}
                    </div>
                    <p className="chk-msg">{f.message}</p>
                    <div className="chk-item-act" onClick={(e) => e.stopPropagation()}>
                      <button type="button" onClick={() => onOpenFile(f.file, f.line)}>
                        打开源码
                      </button>
                      <button type="button" className="chk-fix" onClick={() => onFix(f)}>
                        让 AI 修复
                      </button>
                    </div>
                  </article>
                );
              })}
            </section>
          ))
        )}
      </div>
    </div>
  );
}
