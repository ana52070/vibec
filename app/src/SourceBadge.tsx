import { useEffect, useRef, useState } from "react";
import { shortName, type Fn } from "./api";
import { sharedVarsOfFn, threadsOfFn } from "./factsModel";
import type { Index } from "./graph";
import { doneMismatchText, type Request, type VerifyResult } from "./requests";

export const AI_FLOW_TOOLTIP = "这条线是 AI 根据代码推断登记的，不是解析出来的";
export const AI_DISCLAIMER = "由 AI 生成，仅供参考；以代码事实和你的验证为准";

export function AiBadge({ label = "AI", title = "由 AI 生成，仅供参考" }: { label?: string; title?: string }) {
  return (
    <span className="src-ai-badge" title={title}>
      {label}
    </span>
  );
}

/** 画布左上工具条中的“?”图例开关与浮层，说明解析事实与 AI 说法的视觉语言 */
export function SourceLegend() {
  const [open, setOpen] = useState(false);
  const hostRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (hostRef.current && !hostRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  return (
    <div className="src-legend-wrap" ref={hostRef}>
      <button
        type="button"
        className="src-legend-btn"
        aria-label="图例：解析事实与 AI 说法"
        aria-expanded={open}
        aria-pressed={open}
        title="查看图例：如何区分解析事实与 AI 说法"
        onClick={() => setOpen((v) => !v)}
      >
        ?
      </button>
      {open && (
        <div className="src-legend-pop" role="dialog" aria-label="画布与面板图例">
          <div className="src-legend-title">信息来源图例</div>
          <div className="src-legend-sec">
            <div className="src-legend-h">解析事实（确定性）</div>
            <div className="src-legend-row">
              <svg width="28" height="10" aria-hidden="true">
                <line x1="0" y1="5" x2="28" y2="5" stroke="#3f3b35" strokeWidth="1.6" />
              </svg>
              <span>实线：调用树（tree-sitter 解析）</span>
            </div>
            <div className="src-legend-row">
              <svg width="28" height="10" aria-hidden="true">
                <line x1="0" y1="5" x2="28" y2="5" stroke="#047857" strokeWidth="2" />
              </svg>
              <span>绿实线：开线程关系</span>
            </div>
            <div className="src-legend-row">
              <span className="src-legend-chip">fn()</span>
              <span>函数名、签名、行号与共享变量读写矩阵</span>
            </div>
          </div>
          <div className="src-legend-sec">
            <div className="src-legend-h">AI 说法（仅供参考）</div>
            <div className="src-legend-row">
              <svg width="28" height="10" aria-hidden="true">
                <line x1="0" y1="5" x2="28" y2="5" stroke="#7a6d8a" strokeWidth="1.8" strokeDasharray="2 4" strokeLinecap="round" />
              </svg>
              <span>紫灰点线 +「AI：」：AI 登记的数据流/叫醒</span>
            </div>
            <div className="src-legend-row">
              <AiBadge />
              <span>AI 角标 / 紫灰细竖条：白话说明、步骤、提醒、审阅要点、逻辑块标签</span>
            </div>
          </div>
          <div className="src-legend-foot">
            <svg width="24" height="10" aria-hidden="true">
              <line x1="0" y1="5" x2="24" y2="5" stroke="#7c3aed" strokeWidth="1.8" strokeDasharray="5 3" />
            </svg>
            <span>紫虚线：变更单计划（待 AI 执行）</span>
          </div>
        </div>
      )}
    </div>
  );
}

/** 详情面板「代码事实」元信息：签名、位置、所在线程、读写的共享变量 */
export function InspectorFactMeta({ fn, ix, onSelect }: { fn: Fn; ix: Index; onSelect: (id: string) => void }) {
  const threads = threadsOfFn(fn, ix);
  const { globals, fields } = sharedVarsOfFn(fn);
  return (
    <div className="ins-fact-meta">
      {fn.signature && (
        <div className="ins-fact-row">
          <span className="ins-fact-k">签名</span>
          <code className="ins-fact-sig">{fn.signature}</code>
        </div>
      )}
      <div className="ins-fact-row">
        <span className="ins-fact-k">位置</span>
        <span className="mono small">{fn.file}:{fn.line}-{fn.endLine}</span>
      </div>
      <div className="ins-fact-row">
        <span className="ins-fact-k">线程</span>
        <span className="ins-fact-vals">
          {threads.length ? (
            threads.map((t) =>
              t.id === fn.id ? (
                <span key={t.id} className="ins-fact-chip static">
                  {shortName(t)} · 入口
                </span>
              ) : (
                <button key={t.id} type="button" className="ins-fact-chip" onClick={() => onSelect(t.id)} title="跳转到该线程入口">
                  {shortName(t)}
                </button>
              ),
            )
          ) : (
            <span className="dim small">未归属线程（独立/中断或库调用）</span>
          )}
        </span>
      </div>
      {(globals.length > 0 || fields.length > 0) && (
        <div className="ins-fact-row">
          <span className="ins-fact-k">共享变量</span>
          <span className="ins-fact-vals">
            {globals.map((v) => (
              <button
                key={`g:${v.name}`}
                type="button"
                className={`ins-fact-chip ${v.write ? "ins-fact-w" : "ins-fact-r"}`}
                onClick={() => onSelect(`g:${v.name}`)}
                title={`全局变量 ${v.name}（${v.write ? "写" : "只读"}）`}
              >
                <em>{v.write ? "写" : "读"}</em>
                {v.name}
              </button>
            ))}
            {fields.map((v) =>
              fn.class ? (
                <button
                  key={`f:${v.name}`}
                  type="button"
                  className={`ins-fact-chip ${v.write ? "ins-fact-w" : "ins-fact-r"}`}
                  onClick={() => onSelect(`m:${fn.class}::${v.name}`)}
                  title={`${fn.class}::${v.name}（${v.write ? "写" : "只读"}）`}
                >
                  <em>{v.write ? "写" : "读"}</em>
                  {fn.class}::{v.name}
                </button>
              ) : (
                <span key={`f:${v.name}`} className={`ins-fact-chip static ${v.write ? "ins-fact-w" : "ins-fact-r"}`}>
                  <em>{v.write ? "写" : "读"}</em>
                  {v.name}
                </span>
              ),
            )}
          </span>
        </div>
      )}
    </div>
  );
}

/** 详情面板「AI 的解读」中的审阅要点列表 */
export function AiReviewList({ review }: { review?: string[] }) {
  if (!review?.length) return null;
  return (
    <div className="src-ai-review">
      <div className="ins-h">审阅要点</div>
      <ul>
        {review.map((item, i) => (
          <li key={i}>{item}</li>
        ))}
      </ul>
    </div>
  );
}

const VERIFY_LABEL: Record<VerifyResult["state"], string> = {
  verified: "✓ 已核实",
  mismatch: "✗ 未核实",
  unknown: "? 需人工确认",
};

/** 变更单确定性核对徽标与“AI 标 done 但未核实”醒目提示 */
export function RequestVerifyBadge({ request, result }: { request: Request; result: VerifyResult | null }) {
  if (!result) return null;
  return (
    <div className="rv-wrap">
      <div className="rv-row">
        <span className={`rv-badge rv-${result.state}`}>{VERIFY_LABEL[result.state]}</span>
        <span className="rv-reason">{result.reason}</span>
      </div>
      {request.status === "done" && result.state === "mismatch" && (
        <div className="rv-done-mismatch" role="alert">
          {doneMismatchText(request, result)}
        </div>
      )}
    </div>
  );
}
