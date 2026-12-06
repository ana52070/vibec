import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import "./flow.css";
import { flowApi, issueProgress, issueStep, unresolvedCommentCount, awaitingUatCount, prHasUnresolved, defaultPromptSelection, canMergeFinal, mergeFinalDisabledReason, type FlowState, type Issue, type SmallPr, type UatStep } from "./flow";
import { layoutGitGraph } from "./GitGraph";

/* 树色板（DESIGN-REFERENCES.md 定版）：0=主干暖墨，1=feat 陶土，其后低饱和宝石色 */
const COLORS = ["#3e3a33", "#c0562f", "#5b7c99", "#6a8e6f", "#8f74b8", "#ae8438", "#a26769", "#4e7fa0"];
const statusChip = (s: string) => s === "closed" || s === "merged" ? "ok" : s === "awaiting_uat" ? "blue" : s === "changes_requested" || s === "cancelled" ? "red" : s === "open" ? "warn" : "";
const textW = (s: string) => [...s].reduce((w, ch) => w + (ch.charCodeAt(0) > 255 ? 11 : 6.7), 0);
const subjW = (s: string) => [...s].reduce((w, ch) => w + (ch.charCodeAt(0) > 255 ? 12.6 : 7.1), 0);
const segPath = (x1: number, y1: number, x2: number, y2: number) => x1 === x2 ? `M ${x1} ${y1} L ${x2} ${y2}` : `M ${x1} ${y1} C ${x1} ${y1 + (y2 - y1) * 0.55}, ${x2} ${y2 - (y2 - y1) * 0.55}, ${x2} ${y2}`;
const gx = (lane: number) => 16 + lane * 22;
type Sel = { kind: "issue" | "pr" | "final"; id: string } | null;
export interface FlowHomeProps { onClose: () => void; initial?: { kind: "pr" | "final"; id: string }; onLocateFunction?: (name: string) => void }

function ago(t: number | string) { const sec = typeof t === "number" ? t : Date.parse(t) / 1000; if (!sec || isNaN(sec)) return ""; const d = Date.now() / 1000 - sec; if (d < 3600) return "刚刚/1小时内"; if (d < 86400) return `${Math.floor(d / 3600)} 小时前`; return `${Math.floor(d / 86400)} 天前`; }

export default function FlowHome(props: FlowHomeProps) {
  const [state, setState] = useState<FlowState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sel, setSel] = useState<Sel>(props.initial ? { kind: props.initial.kind, id: props.initial.id } : null);
  const [view, setView] = useState<"home" | "review" | "final">(() => props.initial?.kind === "pr" ? "review" : props.initial?.kind === "final" ? "final" : "home");
  const [modal, setModal] = useState<null | "prompt" | "issue" | "simulate">(null);

  const refresh = useCallback(async () => { try { const s = await flowApi.state(); setState(s); } catch (e) { setError(String(e)); } }, []);
  useEffect(() => { void refresh(); const t = window.setInterval(() => void refresh(), 3000); const f = () => void refresh(); window.addEventListener("focus", f); return () => { clearInterval(t); window.removeEventListener("focus", f); }; }, [refresh]);
  const act = async (fn: () => Promise<FlowState>) => { try { setError(null); const s = await fn(); setState(s); } catch (e) { setError(String(e)); } };

  const selectedIssue: Issue | undefined = useMemo(() => {
    if (!state) return undefined;
    if (sel?.kind === "issue" || sel?.kind === "final") return state.issues.find(i => String(i.id) === sel.id);
    if (sel?.kind === "pr") { const pr = state.prs.find(p => p.id === sel.id); return pr ? state.issues.find(i => i.id === pr.issueId) : undefined; }
    return state.issues.find(i => i.status === "open" || i.status === "in_progress") ?? state.issues[0];
  }, [state, sel]);
  const selectedPr: SmallPr | undefined = sel?.kind === "pr" ? state?.prs.find(p => p.id === sel.id) : undefined;

  if (!state) return <div className="flow-root"><div className="flow-top"><h1>vibec 协作</h1></div>{error ? <div className="flow-err">{error}</div> : <div className="flow-empty">加载协作状态…</div>}</div>;

  const openIssues = [...state.issues].sort((a, b) => {
    const rank = (s: string) => s === "closed" || s === "cancelled" ? 2 : s === "awaiting_uat" ? 0 : 1;
    return rank(a.status) - rank(b.status) || a.id - b.id;
  });

  return <div className="flow-root">
    <div className="flow-top">
      <h1><span className="flow-logo">v</span>vibec 协作</h1>
      {state.isRepo ? <span className="flow-branch"><i />{state.currentBranch || "—"}</span> : <span className="flow-branch">非 Git 仓库</span>}
      <span className="sp" />
      <button className="flow-btn" onClick={() => setModal("prompt")}>生成提示词</button>
      <button className="flow-btn" onClick={() => setModal("issue")}>提 issue</button>
      <button className="flow-btn" onClick={() => setModal("simulate")}>模拟 AI 交 PR</button>
      <button className="flow-btn primary" onClick={props.onClose}>返回画布</button>
    </div>
    {error && <div className="flow-err" onClick={() => setError(null)}>{error}（点击关闭）</div>}

    {view === "review" && selectedPr ? <FlowReview pr={selectedPr} state={state} onBack={() => setView("home")} act={act} onLocateFunction={props.onLocateFunction} />
      : view === "final" && selectedIssue ? <FinalView issue={selectedIssue} state={state} onBack={() => setView("home")} act={act} onReview={(pr) => { setSel({ kind: "pr", id: pr.id }); setView("review"); }} />
      : <>
        <div className="flow-body">
          <aside className="flow-left">
            <div className="flow-h">Inbox · 收件箱</div>
            {openIssues.length === 0 && <div className="flow-empty">暂无 issue<br />点上方「提 issue」开始一个功能。</div>}
            {openIssues.map(issue => { const p = issueProgress(issue, state.prs); return <div key={issue.id} className={`flow-issue ${selectedIssue?.id === issue.id ? "on" : ""}`} onClick={() => setSel({ kind: "issue", id: String(issue.id) })}>
              <h4><span className="no">#{issue.id}</span>{issue.title}</h4>
              <div><span className={`flow-chip ${statusChip(issue.status)}`}>{issue.status}</span><span className={`flow-chip ${issueStep(issue, state.prs) === "待审" ? "warn" : issueStep(issue, state.prs) === "待 UAT" ? "blue" : ""}`}>{issueStep(issue, state.prs)}</span>{p.unresolved > 0 && <span className="flow-chip red">{p.unresolved} 未处理评论</span>}</div>
              <div className="flow-meta"><span className="flow-branch-name">{issue.branch}</span><br />待审 {p.open + p.changes} / 已合 {p.merged} / 打回 {p.changes} · {ago(issue.created)}</div>
            </div>; })}
            <div className="flow-summary">
              <div className={`row ${unresolvedCommentCount(state.prs) > 0 ? "hot" : ""}`}><span>未处理评论</span><b>{unresolvedCommentCount(state.prs)}</b></div>
              <div className="row"><span>待 UAT</span><b>{awaitingUatCount(state.issues)}</b></div>
              <div className="row"><span>打开的 PR</span><b>{state.prs.filter(p => p.status !== "merged").length}</b></div>
            </div>
          </aside>

          <main className="flow-center"><GitTree state={state} onSelect={(s) => { setSel(s); if (s?.kind === "final") setView("final"); }} /></main>

          <aside className="flow-right">
            {sel?.kind === "pr" && selectedPr ? <div className="flow-detail">
              <h3>{selectedPr.title}</h3><div className="flow-meta">{selectedPr.branch} · {selectedPr.status}</div>
              <p>{selectedPr.sections.what}</p>
              <button className="flow-btn primary" onClick={() => setView("review")}>去审阅</button>
            </div> : selectedIssue ? <div className="flow-detail">
              <h3>#{selectedIssue.id} {selectedIssue.title}</h3>
              <div><span className={`flow-chip ${statusChip(selectedIssue.status)}`}>{selectedIssue.status}</span><span className="flow-chip blue">{issueStep(selectedIssue, state.prs)}</span></div>
              <p style={{ whiteSpace: "pre-wrap" }}>{selectedIssue.body || "（无描述）"}</p>
              <div className="flow-meta">分支：<span className="flow-branch-name">{selectedIssue.branch}</span><br />基线：{selectedIssue.base || "main"}<br />feat HEAD：{selectedIssue.featHead ? selectedIssue.featHead.slice(0, 7) : "—"}</div>
              <h4>小 PR</h4>
              {state.prs.filter(p => p.issueId === selectedIssue.id).length === 0 && <div className="flow-meta">还没有小 PR。用「生成提示词」让 AI 交活，或点「模拟 AI 交 PR」演示。</div>}
              {state.prs.filter(p => p.issueId === selectedIssue.id).map(pr => <div key={pr.id} className="flow-pr-row" onClick={() => setSel({ kind: "pr", id: pr.id })}><span className="ttl">{pr.title}{prHasUnresolved(pr) && <span className="alarm" />}</span><span className={`flow-chip ${statusChip(pr.status)}`}>{pr.status}</span></div>)}
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 10 }}>
                <button className="flow-btn" onClick={() => { setSel({ kind: "final", id: String(selectedIssue.id) }); setView("final"); }}>最终 PR / UAT</button>
                <CancelIssue issue={selectedIssue} act={act} />
              </div>
            </div> : <div className="flow-empty">在左侧选 issue，或点击中间 Git 树的节点。</div>}
          </aside>
        </div>
      </>}

    {modal === "prompt" && <PromptModal state={state} onClose={() => setModal(null)} />}
    {modal === "issue" && <IssueModal onClose={() => setModal(null)} act={async (a) => { await act(a); setModal(null); }} />}
    {modal === "simulate" && <SimulateModal state={state} onClose={() => setModal(null)} act={async (a) => { await act(a); setModal(null); }} />}
  </div>;
}

function CancelIssue({ issue, act }: { issue: Issue; act: (fn: () => Promise<FlowState>) => Promise<void> }) {
  const [del, setDel] = useState(true);
  if (issue.status === "closed" || issue.status === "cancelled") return null;
  return <span style={{ display: "inline-flex", gap: 6, alignItems: "center" }}><label style={{ fontSize: 11 }}><input type="checkbox" checked={del} onChange={e => setDel(e.target.checked)} /> 删分支</label><button className="flow-btn" onClick={() => { if (confirm(`取消 issue #${issue.id}？`)) void act(() => flowApi.act({ type: "cancel_issue", issueId: issue.id, deleteBranch: del })); }}>取消 issue</button></span>;
}

/* ---------- Git Tree ---------- */
function GitTree({ state, onSelect }: { state: FlowState; onSelect: (s: Sel) => void }) {
  const [scale, setScale] = useState(1); const [off, setOff] = useState({ x: 20, y: 58 }); const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  const graph = useMemo(() => layoutGitGraph(state.graph.commits), [state.graph.commits]);
  const ROW = 56;
  const branchByHead = useMemo(() => { const m = new Map<string, typeof state.graph.branches>(); state.graph.branches.forEach(b => { const a = m.get(b.head) ?? []; a.push(b); m.set(b.head, a); }); return m; }, [state]);
  const prByBranch = useMemo(() => new Map(state.prs.map(p => [p.branch, p])), [state.prs]);
  const issueByBranch = useMemo(() => new Map(state.issues.map(i => [i.branch, i])), [state.issues]);

  /* 胶囊只写真实分支名（学 GitHub Label 的短促）；issue 标题在合并提交主题里已有，不在胶囊里重复 */
  const labelOf = useCallback((b: (typeof state.graph.branches)[number]) => b.name, []);
  /* 主题列起点：让出最宽的分支胶囊，保证胶囊永不压住提交主题（学 GitLens 的列对齐） */
  const subjectX = useMemo(() => {
    let x = gx(graph.width - 1) + 44;
    state.graph.commits.forEach((c, i) => {
      const row = graph.rows[i]; if (!row) return;
      (branchByHead.get(c.sha) ?? []).forEach(b => {
        const ri = b.issueId ? state.issues.find(v => v.id === b.issueId) : issueByBranch.get(b.name);
        x = Math.max(x, gx(row.lane) + 14 + textW(labelOf(b)) + 30);
      });
    });
    return x;
  }, [state, graph, branchByHead, issueByBranch, labelOf]);
  const width = subjectX + 620; const height = Math.max(220, state.graph.commits.length * ROW + 48);

  if (!state.isRepo) return <div className="flow-empty"><h3>还不是 Git 仓库</h3>让 harness 执行 <code>git init</code> 并提交一次，Git 树就会在这里生长。<br />issue / PR 流程依赖分支与提交。</div>;
  if (!state.graph.commits.length) return <div className="flow-empty"><h3>尚无提交</h3>完成首次提交后，这里会显示 main 主干、feat 分支与合并环。</div>;

  return <div className="flow-tree-wrap"
    onWheel={e => { e.preventDefault(); setScale(s => Math.min(2.5, Math.max(0.3, s + (e.deltaY < 0 ? 0.1 : -0.1)))); }}
    onMouseDown={e => { drag.current = { x: e.clientX, y: e.clientY, ox: off.x, oy: off.y }; }}
    onMouseMove={e => { if (drag.current) setOff({ x: drag.current.ox + e.clientX - drag.current.x, y: drag.current.oy + e.clientY - drag.current.y }); }}
    onMouseUp={() => drag.current = null} onMouseLeave={() => drag.current = null}>
    <div className="flow-tree-title"><div className="t">Git 树</div><div className="s">墨线是 main 主干 · 陶土是 feat 分支 · 合并点可点</div></div>
    <div className="flow-zoom"><button onClick={() => setScale(s => Math.min(2.5, s + 0.2))}>＋</button><button onClick={() => setScale(s => Math.max(0.3, s - 0.2))}>－</button><button onClick={() => { setScale(1); setOff({ x: 20, y: 58 }); }}>复位</button></div>
    <svg width={width} height={height} style={{ transform: `translate(${off.x}px,${off.y}px) scale(${scale})`, transformOrigin: "0 0" }}>
      {state.graph.commits.map((c, i) => {
        const row = graph.rows[i]; if (!row) return null; const y = 30 + i * ROW;
        const branches = branchByHead.get(c.sha) ?? [];
        const relatedPr = branches.map(b => b.prId ? state.prs.find(p => p.id === b.prId) : prByBranch.get(b.name)).find(Boolean) as SmallPr | undefined;
        const relatedIssue = branches.map(b => b.issueId ? state.issues.find(x => x.id === b.issueId) : issueByBranch.get(b.name)).find(Boolean) as Issue | undefined;
        const hasUnresolved = relatedPr ? prHasUnresolved(relatedPr) : false;
        const isUatPass = relatedIssue?.status === "closed" && branches.some(b => b.name === relatedIssue.branch);
        const isUatPending = relatedIssue?.status === "awaiting_uat" && relatedIssue.featHead === c.sha;
        const isMerge = (c.parents?.length ?? 0) > 1;
        const nodeColor = COLORS[row.color % COLORS.length];
        const pick = () => { if (relatedPr) onSelect({ kind: "pr", id: relatedPr.id }); else if (relatedIssue) onSelect({ kind: "issue", id: String(relatedIssue.id) }); };
        return <g key={c.sha}>
          {row.segments.map((s, si) => <path key={si} className="flow-edge" d={s.half === "top" ? segPath(gx(s.from), y - ROW, gx(s.to), y) : segPath(gx(s.from), y, gx(s.to), y + ROW)} stroke={COLORS[s.color % COLORS.length]} strokeWidth={s.color === 0 ? 2.6 : 2} opacity={0.92} />)}
          <circle className="flow-node" cx={gx(row.lane)} cy={y} r={branches.length || isMerge ? 6 : 4.5} fill={isMerge ? nodeColor : "#fff"} stroke={nodeColor} strokeWidth={2.4} onClick={pick} />
          {hasUnresolved && <circle cx={gx(row.lane) + 8} cy={y - 8} r={4} fill="#cf222e" stroke="#fff" strokeWidth={1.4} />}
          <text x={subjectX} y={y + 1} className="flow-subject" style={{ cursor: "pointer" }} onClick={pick}>{c.subject}</text>
          <text x={subjectX} y={y + 17} className="flow-kbd">{c.short} · {ago(c.time)}</text>
          {isUatPass && <g transform={`translate(${subjectX + subjW(c.subject) + 16},${y - 8})`}><rect width={54} height={18} rx={9} fill="#1a7f37" /><text x={27} y={13} fill="#fff" textAnchor="middle" className="flow-pill">✓ UAT</text></g>}
          {isUatPending && <g transform={`translate(${subjectX + subjW(c.subject) + 16},${y - 8})`}><rect width={60} height={18} rx={9} fill="#9a6700" /><text x={30} y={13} fill="#fff" textAnchor="middle" className="flow-pill">待 UAT</text></g>}
          {branches.map((b, bi) => { const label = labelOf(b); const w = textW(label) + 30; const bc = b.kind === "feat" ? COLORS[1] : b.kind === "pr" ? COLORS[2 + (bi % 5)] : COLORS[0]; return <g key={b.name} transform={`translate(${gx(row.lane) + 13},${y - 10 - bi * 21})`} style={{ cursor: "pointer" }} onClick={() => { if (b.kind === "feat" && relatedIssue) onSelect({ kind: "final", id: String(relatedIssue.id) }); else if (b.prId) onSelect({ kind: "pr", id: b.prId }); else if (relatedIssue) onSelect({ kind: "issue", id: String(relatedIssue.id) }); }}>
            <rect className="flow-label-pill" width={w} height={18} rx={9} stroke={bc} />
            <circle cx={10} cy={9} r={3.2} fill={bc} />
            <text x={18} y={13} className="flow-label">{label}</text></g>; })}
        </g>;
      })}
    </svg>
    <div className="flow-legend"><span><span className="dot" style={{ background: "#3e3a33" }} />提交（可点）</span><span><span className="dot" style={{ background: "#cf222e" }} />未处理评论</span><span>✓ UAT 已验收合并</span><span>拖动平移 · 滚轮缩放</span></div>
  </div>;
}

/* ---------- Review ---------- */
export function FlowReview({ pr, state, onBack, act, onLocateFunction }: { pr: SmallPr; state: FlowState; onBack: () => void; act: (fn: () => Promise<FlowState>) => Promise<void>; onLocateFunction?: (n: string) => void }) {
  const [comment, setComment] = useState(""); const [fnName, setFnName] = useState(""); const [line, setLine] = useState("");
  const sections: [string, string][] = [["改了什么", pr.sections.what], ["为什么这么改", pr.sections.why], ["用到的原理", pr.sections.principle], ["影响哪儿", pr.sections.impact], ["怎么验证的", pr.sections.verify]];
  const firstFn = pr.comments.find(c => c.fnName)?.fnName || pr.diff[0]?.path || "";
  return <div className="flow-page"><div className="flow-page-in">
    <button className="flow-back" onClick={onBack}>← 返回协作首页</button>
    <h2>{pr.title} <span className={`flow-chip ${statusChip(pr.status)}`}>{pr.status}</span></h2>
    <div className="flow-meta">{pr.branch} → feat（issue #{pr.issueId}）{pr.stackOn ? ` · 叠在 ${pr.stackOn} 上` : ""}</div>
    {pr.checkFindings !== null && <div className="flow-banner-green">✓ 确定性检查（自动证据）：{pr.checkFindings} 个问题</div>}
    {sections.map(([title, text], i) => i === 0
      ? <div key={title} className="flow-sec"><div className="sec-t"><span className="n">{i + 1}</span>{title}</div><div style={{ whiteSpace: "pre-wrap" }}>{text || "—"}</div></div>
      : <details key={title} className="flow-sec"><summary><span className="n">{i + 1}</span>{title}</summary><div style={{ whiteSpace: "pre-wrap", marginTop: 8 }}>{text || "—"}</div></details>)}
    <h3>代码对照</h3>
    {pr.diff.length === 0 && <div className="flow-meta">无 diff 数据。</div>}
    {pr.diff.map(f => <div key={f.path} style={{ marginBottom: 12 }}><div className="flow-diff"><div className="file">{f.path}</div>{f.hunks.map((h, hi) => <div key={hi}><div className="hunk">{h.header}</div>{h.lines.map((l, li) => <div key={li} className={`flow-line ${l.startsWith("+") ? "add" : l.startsWith("-") ? "del" : ""}`}>{l}</div>)}</div>)}</div></div>)}
    <h3>评论</h3>
    {pr.comments.map(c => <div key={c.id} className={`flow-comment ${c.resolved ? "resolved" : ""}`}>
      <div className="who"><b>{c.author}</b> {c.fnName && <span className="flow-kbd">@{c.fnName}{c.line ? `:${c.line}` : ""}</span>} <span className="flow-meta">{ago(c.at as number)}</span></div>
      <div style={{ whiteSpace: "pre-wrap" }}>{c.text}</div>
      {!c.resolved && <button className="flow-btn" onClick={() => void act(() => flowApi.act({ type: "resolve_comment", prId: pr.id, commentId: c.id }))}>标记评论已解决</button>}
    </div>)}
    <div className="flow-form" style={{ maxWidth: 640 }}>
      <input placeholder="函数名（可选，锚点）" value={fnName} onChange={e => setFnName(e.target.value)} />
      <input placeholder="行号（可选）" value={line} onChange={e => setLine(e.target.value)} />
      <textarea placeholder="写评论…" value={comment} onChange={e => setComment(e.target.value)} />
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <button className="flow-btn" disabled={!comment.trim()} onClick={() => void act(() => flowApi.act({ type: "add_comment", prId: pr.id, text: comment, fnName: fnName || undefined, line: line ? Number(line) : undefined }))}>添加评论</button>
        <button className="flow-btn danger" disabled={!comment.trim()} onClick={() => void act(() => flowApi.act({ type: "request_changes", prId: pr.id, text: comment, fnName: fnName || undefined }))}>评论打回</button>
        <button className="flow-btn green" disabled={pr.status === "merged"} onClick={() => void act(() => flowApi.act({ type: "merge_pr", prId: pr.id }))}>合并到 feat</button>
        {onLocateFunction && firstFn && <button className="flow-btn" onClick={() => onLocateFunction(firstFn)}>在画布上看</button>}
      </div>
    </div>
    <div className="flow-meta" style={{ marginTop: 8 }}>所属 issue #{pr.issueId} · 状态 {pr.status} · {state.issues.find(i => i.id === pr.issueId)?.branch ?? ""}</div>
  </div></div>;
}

/* ---------- Final / UAT ---------- */
export function FinalView({ issue, state, onBack, act, onReview }: { issue: Issue; state: FlowState; onBack: () => void; act: (fn: () => Promise<FlowState>) => Promise<void>; onReview: (pr: SmallPr) => void }) {
  const [summary, setSummary] = useState(issue.finalSummary || ""); useEffect(() => setSummary(issue.finalSummary || ""), [issue.finalSummary, issue.id]);
  const [step, setStep] = useState({ do: "", expect: "", fail: "" });
  const [bulk, setBulk] = useState("");
  const tutorial = issue.uat?.tutorial ?? [];
  const [results, setResults] = useState<{ ok: boolean; note: string; images: { name: string; dataBase64: string }[] }[]>([]);
  useEffect(() => { setResults(tutorial.map((_, i) => issue.uat?.report?.steps[i] ? { ok: issue.uat.report.steps[i].ok, note: issue.uat.report.steps[i].note, images: [] } : { ok: true, note: "", images: [] })); }, [issue.id, tutorial.length]);
  const [verdict, setVerdict] = useState<"pass" | "fail">("pass");
  const onFiles = async (idx: number, files: FileList | null) => {
    if (!files) return; const imgs: { name: string; dataBase64: string }[] = [];
    for (const f of Array.from(files)) { const url: string = await new Promise(res => { const r = new FileReader(); r.onload = () => res(String(r.result)); r.readAsDataURL(f); }); imgs.push({ name: f.name, dataBase64: url.split(",")[1] ?? "" }); }
    setResults(rs => rs.map((r, i) => i === idx ? { ...r, images: [...r.images, ...imgs] } : r));
  };
  const report = issue.uat?.report;
  return <div className="flow-page"><div className="flow-page-in">
    <button className="flow-back" onClick={onBack}>← 返回协作首页</button>
    <h2>最终 PR · #{issue.id} {issue.title}</h2>
    <div className="flow-meta">{issue.branch} → main · feat HEAD {issue.featHead ? issue.featHead.slice(0, 7) : "—"} · main HEAD {state.mainHead ? state.mainHead.slice(0, 7) : "—"}</div>
    <h4>功能汇总</h4>
    <div className="flow-form"><textarea value={summary} onChange={e => setSummary(e.target.value)} placeholder="这个功能总共改了什么…" /><button className="flow-btn" onClick={() => void act(() => flowApi.act({ type: "set_final_summary", issueId: issue.id, summary }))}>保存汇总</button></div>
    <h4>小 PR 清单</h4>
    {state.prs.filter(p => p.issueId === issue.id).map(pr => <div key={pr.id} className="flow-pr-row" onClick={() => onReview(pr)}><span className="ttl">{pr.title}</span><span className={`flow-chip ${statusChip(pr.status)}`}>{pr.status}</span></div>)}
    <div style={{ margin: "10px 0" }}><button className="flow-btn" onClick={() => void act(() => flowApi.act({ type: "sync_main", issueId: issue.id }))}>同步 main</button> <span className="flow-meta">把 main 最新变化合进 feat 并解冲突后再合并。</span></div>

    <h3>UAT 人工验收</h3>
    {report && !issue.uat?.valid && <div className="flow-banner-red">代码已更新，本报告已失效，需复测</div>}
    {report && <div className="flow-sec"><b>已有报告</b> · 版本 {report.commit.slice(0, 7)} · 结论 {report.verdict === "pass" ? "通过" : "不过"} · {ago(report.submittedAt as unknown as number)}<ul>{report.steps.map((s, i) => <li key={i}>第{i + 1}步：{s.ok ? "对" : "不对"} — {s.note} {s.images.length ? `（图：${s.images.join(", ")}）` : ""}</li>)}</ul></div>}
    <h4>教程步骤</h4>
    {tutorial.map((s, i) => <div key={i} className="flow-uat-step"><div className="step-t"><span className="n">{i + 1}</span>{s.do}</div><div className="kv"><b>应看到</b>：{s.expect}</div><div className="kv"><b>算失败</b>：{s.fail}</div>{s.source && <div className="flow-meta">来源：{s.source}</div>}</div>)}
    {tutorial.length === 0 && <div className="flow-meta">暂无教程，可逐条添加，或批量粘贴 JSON。</div>}
    <div className="flow-form" style={{ maxWidth: 640 }}>
      <input placeholder="做什么" value={step.do} onChange={e => setStep({ ...step, do: e.target.value })} />
      <input placeholder="应该看到什么" value={step.expect} onChange={e => setStep({ ...step, expect: e.target.value })} />
      <input placeholder="什么样算失败" value={step.fail} onChange={e => setStep({ ...step, fail: e.target.value })} />
      <button className="flow-btn" disabled={!step.do} onClick={() => void act(() => flowApi.act({ type: "add_tutorial_step", issueId: issue.id, step }))}>添加一步教程</button>
      <textarea placeholder='批量粘贴教程 JSON：[{"do":"...","expect":"...","fail":"..."}]' value={bulk} onChange={e => setBulk(e.target.value)} />
      <button className="flow-btn" disabled={!bulk.trim()} onClick={() => { try { const steps = JSON.parse(bulk) as UatStep[]; void act(() => flowApi.act({ type: "set_tutorial", issueId: issue.id, steps })); } catch { alert("JSON 解析失败"); } }}>用 JSON 设置教程</button>
    </div>

    <h4>填写报告</h4>
    {tutorial.map((s, i) => <div key={i} className="flow-uat-step"><div className="step-t"><span className="n">{i + 1}</span>{s.do}</div>
      <div style={{ margin: "8px 0" }}><span className="flow-seg"><label className={(results[i]?.ok ?? true) ? "on-ok" : ""}><input type="radio" checked={results[i]?.ok ?? true} onChange={() => setResults(rs => rs.map((r, j) => j === i ? { ...r, ok: true } : r))} />✓ 对</label><label className={!(results[i]?.ok ?? true) ? "on-bad" : ""}><input type="radio" checked={!(results[i]?.ok ?? true)} onChange={() => setResults(rs => rs.map((r, j) => j === i ? { ...r, ok: false } : r))} />✗ 不对</label></span></div>
      <input className="flow-textin" placeholder="实际看到的现象" value={results[i]?.note ?? ""} onChange={e => setResults(rs => rs.map((r, j) => j === i ? { ...r, note: e.target.value } : r))} />
      <div style={{ marginTop: 6 }}><input type="file" multiple accept="image/*" onChange={e => void onFiles(i, e.target.files)} /> <span className="flow-meta">{(results[i]?.images ?? []).map(x => x.name).join(", ")}</span></div>
    </div>)}
    <div style={{ display: "flex", gap: 14, alignItems: "center" }}><span className="flow-seg"><label className={verdict === "pass" ? "on-ok" : ""}><input type="radio" checked={verdict === "pass"} onChange={() => setVerdict("pass")} />验收通过</label><label className={verdict === "fail" ? "on-bad" : ""}><input type="radio" checked={verdict === "fail"} onChange={() => setVerdict("fail")} />不过</label></span>
      <button className="flow-btn" disabled={!tutorial.length} onClick={() => void act(() => flowApi.act({ type: "submit_uat", issueId: issue.id, verdict, steps: results }))}>提交报告</button></div>
    <div style={{ marginTop: 18 }}><button className="flow-btn green big" disabled={!canMergeFinal(issue)} onClick={() => void act(() => flowApi.act({ type: "merge_final", issueId: issue.id }))}>合并到 main</button>
      {!canMergeFinal(issue) && <span className="flow-meta" style={{ marginLeft: 10 }}>{mergeFinalDisabledReason(issue)}</span>}</div>
    <div style={{ marginTop: 14 }}><CancelIssue issue={issue} act={act} /></div>
  </div></div>;
}

/* ---------- Modals ---------- */
function IssueModal({ onClose, act }: { onClose: () => void; act: (fn: () => Promise<FlowState>) => Promise<void> }) {
  const [title, setTitle] = useState(""); const [body, setBody] = useState("");
  return <div className="flow-modal"><div className="flow-modal-card"><h3>提 issue</h3><div className="flow-form"><input placeholder="标题：一句话意图" value={title} onChange={e => setTitle(e.target.value)} /><textarea placeholder="背景 / 做到什么算完" value={body} onChange={e => setBody(e.target.value)} /><div style={{ display: "flex", gap: 8 }}><button className="flow-btn primary" disabled={!title.trim()} onClick={() => void act(() => flowApi.act({ type: "create_issue", title, body }))}>创建（自动开 feat 分支）</button><button className="flow-btn" onClick={onClose}>取消</button></div></div></div></div>;
}
function PromptModal({ state, onClose }: { state: FlowState; onClose: () => void }) {
  const def = useMemo(() => defaultPromptSelection(state), [state]);
  const [issueIds, setIssueIds] = useState<number[]>(def.issueIds); const [prIds, setPrIds] = useState<string[]>(def.commentPrIds); const [extra, setExtra] = useState(""); const [prompt, setPrompt] = useState(""); const [copied, setCopied] = useState(false);
  const load = useCallback(async (i: number[], p: string[], ex: string) => { try { const r = await flowApi.prompt({ issueIds: i, commentPrIds: p, extra: ex }); setPrompt(r.prompt); } catch (e) { setPrompt(`（预览生成失败：${String(e)}）`); } }, []);
  useEffect(() => { void load(issueIds, prIds, extra); }, [issueIds, prIds, extra, load]);
  const toggle = <T,>(arr: T[], v: T, set: (a: T[]) => void) => set(arr.includes(v) ? arr.filter(x => x !== v) : [...arr, v]);
  const copy = async () => { try { await navigator.clipboard.writeText(prompt); } catch { const ta = document.createElement("textarea"); ta.value = prompt; document.body.appendChild(ta); ta.select(); document.execCommand("copy"); ta.remove(); } setCopied(true); setTimeout(() => setCopied(false), 2000); };
  const prsWith = state.prs.filter(p => prHasUnresolved(p));
  return <div className="flow-modal"><div className="flow-modal-card"><h3>生成提示词</h3><div className="flow-grid2"><div>
    <h4>未解决 issue</h4>{state.issues.filter(i => i.status !== "closed" && i.status !== "cancelled").map(i => <label key={i.id} className="flow-check"><input type="checkbox" checked={issueIds.includes(i.id)} onChange={() => toggle(issueIds, i.id, setIssueIds)} /> #{i.id} {i.title}</label>)}
    <h4>未处理 PR 评论</h4>{prsWith.length === 0 && <div className="flow-meta">无</div>}{prsWith.map(p => <label key={p.id} className="flow-check"><input type="checkbox" checked={prIds.includes(p.id)} onChange={() => toggle(prIds, p.id, setPrIds)} /> {p.title}（{p.comments.filter(c => !c.resolved).length} 条）</label>)}
    <h4>附加话</h4><textarea style={{ width: "100%", minHeight: 60 }} value={extra} onChange={e => setExtra(e.target.value)} />
  </div><div><h4>预览</h4><pre className="flow-prompt">{prompt || "生成中…"}</pre><button className="flow-btn primary" onClick={() => void copy()}>{copied ? "已复制" : "复制提示词"}</button> <button className="flow-btn" onClick={onClose}>关闭</button></div></div></div></div>;
}
function SimulateModal({ state, onClose, act }: { state: FlowState; onClose: () => void; act: (fn: () => Promise<FlowState>) => Promise<void> }) {
  const open = state.issues.filter(i => i.status !== "closed" && i.status !== "cancelled");
  const [issueId, setIssueId] = useState(open[0]?.id ?? 0); const [slug, setSlug] = useState(""); const [title, setTitle] = useState("");
  const [sections, setSections] = useState({ what: "", why: "", principle: "", impact: "", verify: "" });
  const [files, setFiles] = useState([{ path: "", content: "" }]); const [stackOn, setStackOn] = useState("");
  const stackOpts = state.prs.filter(p => p.issueId === issueId && p.status !== "merged");
  return <div className="flow-modal"><div className="flow-modal-card"><h3>模拟 AI 交 PR</h3><div className="flow-form">
    <select value={issueId} onChange={e => setIssueId(Number(e.target.value))}>{open.map(i => <option key={i.id} value={i.id}>#{i.id} {i.title}</option>)}</select>
    <input placeholder="slug，如 hysteresis-value" value={slug} onChange={e => setSlug(e.target.value)} />
    <input placeholder="PR 标题：一句话说清意图" value={title} onChange={e => setTitle(e.target.value)} />
    {(Object.keys(sections) as (keyof typeof sections)[]).map(k => <textarea key={k} placeholder={{ what: "① 改了什么", why: "② 为什么这么改", principle: "③ 用到的原理（锚代码行+数值例子）", impact: "④ 影响哪儿", verify: "⑤ 怎么验证的" }[k]} value={sections[k]} onChange={e => setSections({ ...sections, [k]: e.target.value })} />)}
    <select value={stackOn} onChange={e => setStackOn(e.target.value)}><option value="">不叠栈（基于 feat）</option>{stackOpts.map(p => <option key={p.id} value={p.id}>叠在 {p.title}</option>)}</select>
    <h4>文件改动</h4>
    {files.map((f, i) => <div key={i} style={{ border: "1px solid var(--rule)", padding: 8, borderRadius: 8 }}><input placeholder="路径，如 src/sensor.c" value={f.path} onChange={e => setFiles(files.map((x, j) => j === i ? { ...x, path: e.target.value } : x))} /><textarea placeholder="文件完整内容" value={f.content} onChange={e => setFiles(files.map((x, j) => j === i ? { ...x, content: e.target.value } : x))} />{files.length > 1 && <button className="flow-btn" onClick={() => setFiles(files.filter((_, j) => j !== i))}>删除此文件</button>}</div>)}
    <button className="flow-btn" onClick={() => setFiles([...files, { path: "", content: "" }])}>＋ 添加文件</button>
    <div style={{ display: "flex", gap: 8 }}><button className="flow-btn primary" disabled={!issueId || !title.trim()} onClick={() => void act(() => flowApi.act({ type: "create_pr", issueId, slug, title, sections, files: files.filter(f => f.path), stackOn: stackOn || null }))}>提交 PR</button><button className="flow-btn" onClick={onClose}>取消</button></div>
  </div></div></div>;
}
