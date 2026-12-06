// 右栏 Git：提交列表（像 codeg：分支 / 作者筛选，悬停预览、单击锁定、› 展开改动的函数）和未提交改动
import { useMemo, useRef, useState } from "react";
import { api, reviewToken, type ChangedFn, type Changes, type FileStatus, type GitInfo, type GitStatus } from "./api";
import { Icon } from "./TitleBar";
import { layoutGitGraph, type GraphRow } from "./GitGraph";

const GRAPH_COLORS = ["#b85b45", "#517fa8", "#588c72", "#9270a3", "#b28b45", "#4c9299", "#a76c86"];
const graphX = (lane: number) => 12 + lane * 14;
const graphColor = (color: number) => GRAPH_COLORS[color % GRAPH_COLORS.length];

function CommitGraph({ row, width, head }: { row: GraphRow; width: number; head: boolean }) {
  return <svg className="cm-graph" width={width} height={52} aria-hidden="true">
    {row.segments.map((s, i) => <path key={i} d={s.half === "top"
      ? `M ${graphX(s.from)} 0 L ${graphX(s.to)} 26`
      : `M ${graphX(s.from)} 26 L ${graphX(s.to)} 52`}
      fill="none" stroke={graphColor(s.color)} strokeWidth={1.6} />)}
    <circle cx={graphX(row.lane)} cy={26} r={head ? 4.6 : 3.5} fill={head ? "var(--paper)" : graphColor(row.color)} stroke={graphColor(row.color)} strokeWidth={head ? 2.5 : 1.5} />
  </svg>;
}

function ago(sec: number) {
  const d = Date.now() / 1000 - sec;
  if (d < 60) return "刚刚";
  if (d < 3600) return `${Math.floor(d / 60)} 分钟前`;
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  if (d < 86400 * 30) return `${Math.floor(d / 86400)} 天前`;
  return new Date(sec * 1000).toLocaleDateString();
}

const KIND = { added: "新", modified: "改", deleted: "删" };

export interface ReviewProps {
  reviewed: Record<string, string>;
  picked: string | null;
  groupOf: (c: ChangedFn) => string;
  onPick: (c: ChangedFn) => void;
  onReview: (c: ChangedFn, ok: boolean) => void;
}

/** 一次改动涉及的函数，按线程分组，可逐个打勾 */
export function FnList({ changes, reviewed, picked, groupOf, onPick, onReview }: { changes: Changes | undefined } & ReviewProps) {
  if (!changes) return <div className="gl-note">分析中…</div>;
  const fs = changes.functions;
  if (!fs.length) return <div className="gl-note">没有函数级的改动（只改了注释、空白或非 C/C++ 文件）</div>;
  const done = fs.filter((c) => reviewed[c.id] === reviewToken(c)).length;
  const groups = new Map<string, ChangedFn[]>();
  for (const c of fs) (groups.get(groupOf(c)) ?? groups.set(groupOf(c), []).get(groupOf(c))!).push(c);
  return (
    <div className="gl">
      <div className="gl-prog">
        <span className="gp-prog">
          <i style={{ width: `${(100 * done) / fs.length}%` }} />
        </span>
        已审 {done}/{fs.length}
      </div>
      {[...groups].map(([g, cs]) => (
        <div key={g}>
          <div className="gp-g">{g}</div>
          {cs.map((c) => {
            const ok = reviewed[c.id] === reviewToken(c);
            return (
              <div key={c.id + c.kind} className={`gp-f ${picked === c.id ? "on" : ""} ${ok ? "ok" : ""}`} onClick={(e) => (e.stopPropagation(), onPick(c))} title={c.id}>
                <span className={`chg k-${c.kind}`}>{KIND[c.kind]}</span>
                <span className="gp-fn">{c.name}</span>
                <input type="checkbox" checked={ok} title="标记为已审" onClick={(e) => e.stopPropagation()} onChange={(e) => onReview(c, e.target.checked)} />
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}

interface CommitsProps extends ReviewProps {
  info: GitInfo | null;
  logRef: string;
  author: string;
  locked: string | null;
  cache: Record<string, Changes>;
  onFilter: (ref: string, author: string) => void;
  onLock: (t: string | null) => void;
  onHover: (t: string | null) => void;
  onLoad: (t: string) => void;
  onRefresh: () => void;
}

export function CommitsPanel(p: CommitsProps) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  const { info } = p;
  const graph = useMemo(() => layoutGitGraph(info?.commits ?? []), [info?.commits]);
  const graphWidth = graph.width * 14 + 10;
  if (!info) return <div className="gp-empty">读取 git 信息…</div>;
  if (!info.isRepo)
    return (
      <div className="gp-empty">
        这个工程还不是 git 仓库。
        <br />
        让 harness 执行 <code>git init</code> 并提交一次，之后就能在这里按提交审阅 AI 的改动。
      </div>
    );
  const toggle = (t: string) => {
    p.onLoad(t);
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(t)) n.delete(t);
      else n.add(t);
      return n;
    });
  };
  const viewing = p.logRef;
  const row = (t: string, title: string, meta: React.ReactNode, short?: string, pseudo?: boolean, layout?: GraphRow, refs: string[] = []) => (
    <div key={t} className={layout ? "cm-tree-row" : undefined}>
      <div
        className={`cm ${p.locked === t ? "on" : ""} ${pseudo ? "pseudo" : ""}`}
        style={layout ? { paddingLeft: graphWidth + 6 } : undefined}
        onMouseEnter={() => (p.onLoad(t), p.onHover(t))}
        onMouseLeave={() => p.onHover(null)}
        onClick={() => p.onLock(p.locked === t ? null : t)}
      >
        {layout ? <CommitGraph row={layout} width={graphWidth} head={refs.includes("HEAD")} /> : <span className="cm-ic">Σ</span>}
        <div className="cm-m">
          <div className="cm-s" title={title}>{refs.map(ref => <span key={ref} title={ref} className={`cm-ref ${ref.startsWith("tag: ") ? "tag" : ""} ${refs.includes("HEAD") && (ref === "HEAD" || ref === info.branch) ? "head" : ""}`}>{ref.startsWith("tag: ") ? ref.slice(5) : ref}</span>)}{title}</div>
          <div className="cm-meta">
            {meta}
            {short && <span className="cm-sha">#{short}</span>}
          </div>
        </div>
        <button className={`cm-x ${open.has(t) ? "open" : ""}`} title="展开改动的函数" aria-expanded={open.has(t)} onClick={(e) => (e.stopPropagation(), toggle(t))}>
          ›
        </button>
      </div>
      {open.has(t) && <div className={layout ? "cm-expanded" : undefined} style={layout ? { paddingLeft: graphWidth + 6 } : undefined}>
        {layout && <svg className="cm-graph-continuation" width={graphWidth} height="100%" viewBox={`0 0 ${graphWidth} 1`} preserveAspectRatio="none" aria-hidden="true">
          {layout.bottom.map(l => <line key={l.lane} x1={graphX(l.lane)} x2={graphX(l.lane)} y1={0} y2={1} stroke={graphColor(l.color)} strokeWidth={1.6} vectorEffect="non-scaling-stroke" />)}
        </svg>}
        <FnList changes={p.cache[t]} {...p} />
      </div>}
    </div>
  );
  return (
    <div className="gp">
      <div className="gf">
        <label className="gf-b" title="查看哪个分支的提交（只是查看，不会切换分支）">
          {Icon.branch}
          <select aria-label="提交分支" value={viewing} onChange={(e) => p.onFilter(e.target.value, p.author)}>
            <option value="">全部分支</option>
            {!info.branch && <option value="HEAD">HEAD（游离）</option>}
            {info.branches.map((b) => (
              <option key={b} value={b}>
                {b === info.branch ? `HEAD ${b}` : b}
              </option>
            ))}
          </select>
        </label>
        <label className="gf-a">
          <select aria-label="提交作者" value={p.author} onChange={(e) => p.onFilter(p.logRef, e.target.value)}>
            <option value="">全部作者</option>
            {info.authors.map((a) => (
              <option key={a} value={a}>
                {a}
              </option>
            ))}
          </select>
        </label>
        <button className="icon-btn" title="刷新" onClick={p.onRefresh}>
          {Icon.refresh}
        </button>
      </div>
      <div className="gp-hint">悬停预览 · 单击在画布上锁定高亮 · › 展开改动的函数</div>
      {!info.base && <div className="gc-note">{info.commits.length ? "当前无可比较的主线，本分支全部改动不可用" : "尚无提交，首次提交后可按提交审阅"}</div>}
      {(!p.logRef || p.logRef === info.branch || p.logRef === "HEAD") && info.base && info.ahead > 0 && row("branch", `本分支全部改动（相对 ${info.base}）`, <>{info.ahead} 个提交 + 未提交</>, undefined, true)}
      {info.commits.map((c, i) =>
        row(
          c.sha,
          c.subject,
          <>
            {c.author} · {ago(c.time)}
          </>,
          c.short,
          false,
          graph.rows[i],
          c.refs,
        ),
      )}
      {info.commits.length === 0 && <div className="gp-empty">没有提交</div>}
    </div>
  );
}

export interface WorktreeProps extends ReviewProps {
  info: GitInfo | null;
  status: GitStatus | null;
  changes: Changes | undefined;
  onRefresh: () => Promise<void>;
  onOpenFile: (rel: string) => void;
  onCommitted: (sha: string) => void;
}

export function WorktreePanel(p: WorktreeProps) {
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const staged = p.status?.staged ?? [];
  const unstaged = p.status?.unstaged ?? [];
  const filePaths = (files: FileStatus[]) => [...new Set(files.flatMap(f => f.originalPath ? [f.path, f.originalPath] : [f.path]))];
  const run = async (action: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError(null);
    try { await action(); }
    catch (e) { setError(String(e)); }
    finally {
      await p.onRefresh().catch(e => setError(String(e)));
      running.current = false;
      setBusy(false);
    }
  };
  const submit = (stageAll = false) => {
    if (running.current || !p.status || !message.trim() || (!staged.length && !unstaged.length)) return;
    if (!staged.length && !stageAll) { setConfirm(true); return; }
    setConfirm(false);
    void run(async () => {
      if (stageAll) await api.gitStage(filePaths(unstaged));
      const sha = await api.gitCommit(message);
      setMessage("");
      p.onCommitted(sha);
    });
  };
  const group = (title: string, files: FileStatus[], isStaged: boolean) => (
    <section className="gc-group" aria-label={title}>
      <div className="gc-group-head">
        <strong>{title} ({files.length})</strong>
        <button disabled={busy || !files.length} title={isStaged ? "全部取消暂存" : "全部暂存"} onClick={() => { setConfirm(false); void run(() => isStaged ? api.gitUnstage(filePaths(files)) : api.gitStage(filePaths(files))); }}>{isStaged ? "全部取消暂存" : "全部暂存"}</button>
      </div>
      {files.map(f => {
        const split = f.path.lastIndexOf("/");
        return <div className="gc-file" key={f.path}>
          <span className={`gc-status gc-status-${f.status}`} title={f.status === "U" ? "未跟踪或冲突" : f.status}>{f.status}</span>
          <button className="gc-path" title={f.originalPath ? `${f.originalPath} → ${f.path}` : f.path} onClick={() => p.onOpenFile(f.path)}>
            <span>{f.path.slice(split + 1)}</span><small>{split < 0 ? "" : f.path.slice(0, split)}</small>
          </button>
          <button className="gc-file-action" disabled={busy} title={`${isStaged ? "取消暂存" : "暂存"} ${f.path}`} onClick={() => { setConfirm(false); void run(() => isStaged ? api.gitUnstage(filePaths([f])) : api.gitStage(filePaths([f]))); }}>{isStaged ? "−" : "+"}</button>
        </div>;
      })}
      {!files.length && <div className="gc-note">{isStaged ? "没有暂存的改动" : "没有更改"}</div>}
    </section>
  );
  if (!p.info) return <div className="gp-empty">读取 git 信息…</div>;
  if (!p.info.isRepo) return <div className="gp-empty">这个工程还不是 git 仓库。</div>;
  return (
    <div className="gp">
      <div className="gf">
        <span className="gp-br">
          {Icon.branch}
          {p.info.branch ?? "HEAD"}
        </span>
        <span className="dim small">{p.info.dirty ? `${p.info.dirty} 个文件未提交` : "工作区是干净的"}</span>
        <button className="icon-btn" title="刷新" disabled={busy} onClick={() => { void run(async () => {}); }}>
          {Icon.refresh}
        </button>
      </div>
      <div className="gc-compose">
        <textarea aria-label="提交说明" placeholder="提交说明（Ctrl+Enter 提交）" value={message} disabled={busy} onChange={e => { setMessage(e.target.value); setConfirm(false); }} onKeyDown={e => { if ((e.ctrlKey || e.metaKey) && e.key === "Enter") { e.preventDefault(); submit(); } }} />
        <div className="gc-submit-row"><button className="gc-submit" disabled={busy || !p.status || !message.trim() || (!staged.length && !unstaged.length)} onClick={() => submit()}>{busy ? "处理中…" : "提交"}</button>{!staged.length && !!unstaged.length && <small>没有暂存的改动</small>}</div>
        {confirm && <div className="gc-confirm" role="alertdialog" aria-label="暂存全部改动并提交？"><p>暂存全部改动并提交？</p><button className="gc-submit" onClick={() => submit(true)}>暂存并提交</button><button onClick={() => setConfirm(false)}>取消</button></div>}
        {error && <div className="gc-error" role="alert">{error}</div>}
      </div>
      {!p.status ? <div className="gc-note">读取文件状态…</div> : <>{group("暂存的更改", staged, true)}{group("更改", unstaged, false)}</>}
      <details className="gc-review"><summary>按函数审阅</summary><FnList {...p} /></details>
    </div>
  );
}
