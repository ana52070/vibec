// 右栏 Git：提交列表（像 codeg：分支 / 作者筛选，悬停预览、单击锁定、› 展开改动的函数）和未提交改动
import { useState } from "react";
import type { ChangedFn, Changes, GitInfo } from "./api";
import { Icon } from "./TitleBar";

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
  const done = fs.filter((c) => reviewed[c.id] === c.hash).length;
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
            const ok = reviewed[c.id] === c.hash;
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
  const viewing = p.logRef || info.branch || "HEAD";
  const row = (t: string, title: string, meta: React.ReactNode, short?: string, pseudo?: boolean) => (
    <div key={t}>
      <div
        className={`cm ${p.locked === t ? "on" : ""} ${pseudo ? "pseudo" : ""}`}
        onMouseEnter={() => (p.onLoad(t), p.onHover(t))}
        onMouseLeave={() => p.onHover(null)}
        onClick={() => p.onLock(p.locked === t ? null : t)}
      >
        <span className="cm-ic">{pseudo ? "Σ" : <i />}</span>
        <div className="cm-m">
          <div className="cm-s">{title}</div>
          <div className="cm-meta">
            {meta}
            {short && <span className="cm-sha">#{short}</span>}
          </div>
        </div>
        <button className={`cm-x ${open.has(t) ? "open" : ""}`} title="展开改动的函数" onClick={(e) => (e.stopPropagation(), toggle(t))}>
          ›
        </button>
      </div>
      {open.has(t) && <FnList changes={p.cache[t]} {...p} />}
    </div>
  );
  return (
    <div className="gp">
      <div className="gf">
        <label className="gf-b" title="查看哪个分支的提交（只是查看，不会切换分支）">
          {Icon.branch}
          <select value={viewing} onChange={(e) => p.onFilter(e.target.value === info.branch ? "" : e.target.value, p.author)}>
            {info.branches.map((b) => (
              <option key={b} value={b}>
                {b === info.branch ? `HEAD ${b}` : b}
              </option>
            ))}
          </select>
        </label>
        <label className="gf-a">
          <select value={p.author} onChange={(e) => p.onFilter(p.logRef, e.target.value)}>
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
      {!p.logRef && info.base && info.ahead > 0 && row("branch", `本分支全部改动（相对 ${info.base}）`, <>{info.ahead} 个提交 + 未提交</>, undefined, true)}
      {info.commits.map((c) =>
        row(
          c.sha,
          c.subject,
          <>
            {c.author} · {ago(c.time)}
          </>,
          c.short,
        ),
      )}
      {info.commits.length === 0 && <div className="gp-empty">没有提交</div>}
    </div>
  );
}

export function WorktreePanel(p: { info: GitInfo | null; changes: Changes | undefined; onRefresh: () => void } & ReviewProps) {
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
        <button className="icon-btn" title="刷新" onClick={p.onRefresh}>
          {Icon.refresh}
        </button>
      </div>
      <FnList {...p} />
    </div>
  );
}
