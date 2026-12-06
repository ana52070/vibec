import { useMemo, useState } from "react";
import { shortName, type Fn, type OwnershipStore, type ProjectView } from "./api";
import { OwnershipBadge } from "./Ownership";
import { OWNERSHIP_LABELS, formatOwnershipTime, summarizeOwnership } from "./ownershipModel";

interface Props {
  project: ProjectView;
  ownership: OwnershipStore;
  onLocate: (id: string) => void;
  onInspect: (id: string) => void;
  onRequestVerify: (fns: Fn[]) => void;
}

export default function OwnershipPanel({ project, ownership, onLocate, onInspect, onRequestVerify }: Props) {
  const [showAllRisk, setShowAllRisk] = useState(false);
  const summary = useMemo(() => summarizeOwnership(project, ownership.entries), [project, ownership]);
  const { total, score, counts, threadEntries, interruptEntries, staleItems, highRiskUnconfirmed, confirmedItems } = summary;
  const pct = (n: number, denom = total) => (denom > 0 ? (100 * n) / denom : 0);
  const riskList = showAllRisk ? highRiskUnconfirmed : highRiskUnconfirmed.slice(0, 20);

  return (
    <div className="own-panel">
      <header className="own-head">
        <div className="own-head-top">
          <div>
            <strong>工程可负责度</strong>
            <div className="dim small">共 {total} 个工程函数（不含库代码）</div>
          </div>
          <div className="own-score" aria-label={`负责度 ${score}%`}>
            {score}%
          </div>
        </div>

        <div className="own-bar" role="img" aria-label={`实机验证 ${counts.verified}，审过 ${counts.reviewed}，读懂 ${counts.understood}，已失效 ${counts.stale}，未确认 ${counts.unconfirmed}`}>
          <i className="seg-3" style={{ width: `${pct(counts.verified)}%` }} title={`实机验证 ${counts.verified}`} />
          <i className="seg-2" style={{ width: `${pct(counts.reviewed)}%` }} title={`审过 ${counts.reviewed}`} />
          <i className="seg-1" style={{ width: `${pct(counts.understood)}%` }} title={`读懂 ${counts.understood}`} />
          <i className="seg-stale" style={{ width: `${pct(counts.stale)}%` }} title={`已失效 ${counts.stale}`} />
        </div>

        <div className="own-legend">
          <span className="own-leg"><i className="dot seg-3" />实机验证 {counts.verified}</span>
          <span className="own-leg"><i className="dot seg-2" />审过 {counts.reviewed}</span>
          <span className="own-leg"><i className="dot seg-1" />读懂 {counts.understood}</span>
          {counts.stale > 0 && <span className="own-leg stale"><i className="dot seg-stale" />已失效 {counts.stale}</span>}
          <span className="own-leg"><i className="dot seg-0" />未确认 {counts.unconfirmed}</span>
        </div>
      </header>

      <section className="own-group">
        <div className="own-group-h">入口实机验证覆盖</div>
        <div className="own-cov-row">
          <div className="own-cov-label">
            <span>线程入口</span>
            <strong>{threadEntries.verified}/{threadEntries.total} 已实机验证</strong>
          </div>
          <div className="own-mini-bar">
            <i style={{ width: `${pct(threadEntries.verified, threadEntries.total)}%` }} />
          </div>
        </div>
        <div className="own-cov-row">
          <div className="own-cov-label">
            <span>中断入口</span>
            <strong>
              {interruptEntries.total > 0 ? `${interruptEntries.verified}/${interruptEntries.total} 已实机验证` : "无中断入口"}
            </strong>
          </div>
          {interruptEntries.total > 0 && (
            <div className="own-mini-bar">
              <i style={{ width: `${pct(interruptEntries.verified, interruptEntries.total)}%` }} />
            </div>
          )}
        </div>
        {(threadEntries.total > 0 || interruptEntries.total > 0) && (
          <details className="own-entries-details">
            <summary>查看全部入口（{threadEntries.total + interruptEntries.total}）</summary>
            <div className="own-list">
              {[...interruptEntries.items, ...threadEntries.items].map((item) => (
                <div key={item.fn.id} className="own-row" onClick={() => onLocate(item.fn.id)}>
                  <OwnershipBadge fn={item.fn} entry={item.entry} />
                  <div className="own-row-main">
                    <div className="own-row-title">
                      <span className="mono">{item.fn.class ? `${item.fn.class}::` : ""}{shortName(item.fn)}</span>
                      <span className="own-tag">{interruptEntries.items.includes(item) ? "中断入口" : "线程入口"}</span>
                    </div>
                    <div className="dim small">{item.fn.file}:{item.fn.line}</div>
                  </div>
                  <button type="button" className="own-row-btn" onClick={(e) => { e.stopPropagation(); onInspect(item.fn.id); }}>
                    确认
                  </button>
                </div>
              ))}
            </div>
          </details>
        )}
      </section>

      {staleItems.length > 0 && (
        <section className="own-group own-group-stale">
          <div className="own-group-h">已失效 · 代码已改，需重新确认（{staleItems.length}）</div>
          <div className="own-list">
            {staleItems.map(({ fn, entry }) => (
              <div key={fn.id} className="own-row" onClick={() => onLocate(fn.id)}>
                <OwnershipBadge fn={fn} entry={entry} />
                <div className="own-row-main">
                  <div className="own-row-title">
                    <span className="mono">{fn.class ? `${fn.class}::` : ""}{shortName(fn)}</span>
                    <span className="own-tag red">原：{OWNERSHIP_LABELS[entry.level]}</span>
                  </div>
                  <div className="dim small">
                    代码在 {formatOwnershipTime(entry.at)} 之后改过 · {fn.file}:{fn.line}
                  </div>
                </div>
                <button type="button" className="own-row-btn" onClick={(e) => { e.stopPropagation(); onInspect(fn.id); }}>
                  重确认
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      <section className="own-group">
        <div className="own-group-h own-group-flex">
          <span>未确认的高风险函数（{highRiskUnconfirmed.length}）</span>
          {highRiskUnconfirmed.length > 0 && (
            <button
              type="button"
              className="own-ai-btn"
              title="生成一条提问变更单，让 AI 为前列高风险函数写验证/测试步骤"
              onClick={() => onRequestVerify(highRiskUnconfirmed.slice(0, 6).map((x) => x.fn))}
            >
              让 AI 写验证步骤
            </button>
          )}
        </div>
        {highRiskUnconfirmed.length === 0 ? (
          <div className="dim small own-empty">全部工程函数均已确认或待重确认 ✓</div>
        ) : (
          <>
            <div className="own-list">
              {riskList.map(({ fn, reasons }) => (
                <div key={fn.id} className="own-row" onClick={() => onLocate(fn.id)}>
                  <OwnershipBadge fn={fn} entry={ownership.entries[fn.id]} />
                  <div className="own-row-main">
                    <div className="own-row-title">
                      <span className="mono">{fn.class ? `${fn.class}::` : ""}{shortName(fn)}</span>
                      {reasons.map((r) => (
                        <span key={r} className={`own-tag ${r.includes("中断") ? "red" : r.includes("共享") ? "warn" : ""}`}>
                          {r}
                        </span>
                      ))}
                    </div>
                    <div className="dim small">
                      {fn.file}:{fn.line}
                      {fn.annotation?.summary ? ` · ${fn.annotation.summary}` : ""}
                    </div>
                  </div>
                  <button type="button" className="own-row-btn" onClick={(e) => { e.stopPropagation(); onInspect(fn.id); }}>
                    确认
                  </button>
                </div>
              ))}
            </div>
            {highRiskUnconfirmed.length > 20 && (
              <button type="button" className="own-more-btn" onClick={() => setShowAllRisk((v) => !v)}>
                {showAllRisk ? "收起" : `显示全部 ${highRiskUnconfirmed.length} 个`}
              </button>
            )}
          </>
        )}
      </section>

      {confirmedItems.length > 0 && (
        <section className="own-group">
          <details>
            <summary className="own-group-h own-summary-toggle">已确认台账（{confirmedItems.length}）</summary>
            <div className="own-list">
              {confirmedItems.map(({ fn, entry, effective }) => (
                <div key={fn.id} className="own-row" onClick={() => onLocate(fn.id)}>
                  <OwnershipBadge fn={fn} entry={entry} />
                  <div className="own-row-main">
                    <div className="own-row-title">
                      <span className="mono">{fn.class ? `${fn.class}::` : ""}{shortName(fn)}</span>
                      <span className="own-tag">{OWNERSHIP_LABELS[effective]}</span>
                    </div>
                    <div className="dim small">
                      {formatOwnershipTime(entry.at)} · {entry.note || `${fn.file}:${fn.line}`}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </details>
        </section>
      )}
    </div>
  );
}
