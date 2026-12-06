import { useRef, useState } from "react";
import { reviewToken, type Annotation, type ChangedFn, type Changes, type ReviewInfo } from "./api";
import type { ReviewProps } from "./GitPanel";

interface Props extends ReviewProps {
  isRepo: boolean;
  changes: Changes | undefined;
  baseline: ReviewInfo | null;
  annotationOf: (id: string) => Annotation | null | undefined;
  onSelect: (id: string) => void;
  onOpenCode: (c: ChangedFn) => void;
  onComplete: () => Promise<void>;
  onPromoteOwnership?: (c: ChangedFn) => void;
}

export default function ReviewPanel(p: Props) {
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const running = useRef(false);
  if (!p.isRepo) return <div className="gp-empty">这个工程还不是 git 仓库。</div>;
  const fs = p.changes?.functions ?? [];
  const done = fs.filter(c => p.reviewed[c.id] === reviewToken(c)).length;
  const remaining = fs.length - done;
  const complete = async () => {
    if (running.current) return;
    running.current = true; setBusy(true); setError(null);
    try { await p.onComplete(); setConfirm(false); }
    catch (e) { setError(String(e)); }
    finally { running.current = false; setBusy(false); }
  };
  const groups = new Map<string, ChangedFn[]>();
  for (const c of fs) { const g = p.groupOf(c); groups.set(g, [...(groups.get(g) ?? []), c]); }
  return <div className="review-panel">
    <header className="review-head"><strong>上次审阅以来的改动</strong><div>共 {fs.length} 个函数，已审 {done}</div>
      <small className="dim">{p.baseline?.time ? `基准：${new Date(p.baseline.time * 1000).toLocaleString()}` : "尚未设置基准，使用 HEAD 或空树"}</small>
      <button disabled={busy || !p.changes} onClick={() => remaining ? setConfirm(true) : void complete()}>{busy ? "保存中…" : "审阅完成"}</button>
      {confirm && <div className="gc-confirm" role="alertdialog" aria-label="确认审阅完成"><p>还有 {remaining} 个未审，仍要设为新基准？</p><button disabled={busy} onClick={() => void complete()}>仍然完成</button><button disabled={busy} onClick={() => setConfirm(false)}>取消</button></div>}
      {error && <div role="alert" className="gc-error">{error}</div>}
    </header>
    {!p.changes ? <div className="gl-note">分析中…</div> : !fs.length ? <div className="gl-note">没有待审阅的函数改动</div> : [...groups].map(([g, cs]) => <section key={g}>
      <div className="gp-g">{g}</div>{cs.map(c => {
        const a = p.annotationOf(c.id);
        const ok = p.reviewed[c.id] === reviewToken(c);
        return <article key={c.id + c.kind} className={`review-item ${ok ? "review-done" : "review-pending"}`} onClick={() => p.onSelect(c.id)}>
          <div className="review-title"><strong>{c.name}</strong><span className={`chg k-${c.kind}`}>{{ added: "新增", modified: "修改", deleted: "删除" }[c.kind]}</span></div>
          <small className="dim">{c.file}</small><p>{a?.summary || "暂无白话说明"}</p>
          {a && a.hash !== c.hash && <small className="review-stale">说明已过期，请核对本轮改动</small>}
          {a?.review?.length ? <ul className="review-points">{a.review.map((point, i) => <li key={i}>{point}</li>)}</ul> : <p className="dim">AI 未写审阅要点</p>}
          {a?.note && <p className="review-note">⚠ {a.note}</p>}
          <div className="review-actions" onClick={e => e.stopPropagation()}><button onClick={() => p.onPick(c)}>看 diff</button><button disabled={c.kind === "deleted"} onClick={() => p.onOpenCode(c)}>打开代码</button><label><input type="checkbox" checked={ok} disabled={busy} onChange={e => { p.onReview(c, e.target.checked); if (e.target.checked && c.kind !== "deleted") p.onPromoteOwnership?.(c); }} />已审</label></div>
        </article>;
      })}
    </section>)}
  </div>;
}
