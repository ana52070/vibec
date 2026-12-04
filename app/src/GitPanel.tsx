// 左栏 Git 页：选审阅范围（未提交 / 本分支 / 某个提交）→ 列出改动的函数 → 逐个审、打勾
import type { ChangedFn, Changes, GitInfo } from "./api";
import { Icon } from "./TitleBar";

interface Props {
  info: GitInfo | null;
  target: string | null;
  changes: Changes | null;
  loading: boolean;
  reviewed: Record<string, string>;
  picked: string | null;
  groupOf: (c: ChangedFn) => string;
  onTarget: (t: string | null) => void;
  onPick: (c: ChangedFn) => void;
  onReview: (c: ChangedFn, ok: boolean) => void;
  onRefresh: () => void;
}

function ago(sec: number) {
  const d = Date.now() / 1000 - sec;
  if (d < 60) return "刚刚";
  if (d < 3600) return `${Math.floor(d / 60)} 分钟前`;
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  return `${Math.floor(d / 86400)} 天前`;
}

const KIND = { added: "新", modified: "改", deleted: "删" };

export default function GitPanel({ info, target, changes, loading, reviewed, picked, groupOf, onTarget, onPick, onReview, onRefresh }: Props) {
  if (!info) return <div className="gp-empty">读取 git 信息…</div>;
  if (!info.isRepo)
    return (
      <div className="gp-empty">
        这个工程还不是 git 仓库。
        <br />
        让 harness 执行 <code>git init</code> 并提交一次，之后就能在这里审阅 AI 的每次改动。
      </div>
    );

  const done = changes ? changes.functions.filter((c) => reviewed[c.id] === c.hash).length : 0;
  const total = changes?.functions.length ?? 0;
  const groups = new Map<string, ChangedFn[]>();
  for (const c of changes?.functions ?? []) (groups.get(groupOf(c)) ?? groups.set(groupOf(c), []).get(groupOf(c))!).push(c);

  const item = (t: string, title: string, sub: string) => (
    <div key={t} className={`gp-t ${target === t ? "on" : ""}`} onClick={() => onTarget(target === t ? null : t)}>
      <div className="gp-t-n">{title}</div>
      <div className="gp-t-s">{sub}</div>
    </div>
  );

  return (
    <div className="gp">
      <div className="gp-h">
        <span className="gp-br">
          {Icon.branch}
          {info.branch ?? "（游离 HEAD）"}
        </span>
        {info.base && <span className="dim small">基于 {info.base}</span>}
        <button className="icon-btn" title="刷新" onClick={onRefresh}>
          {Icon.refresh}
        </button>
      </div>

      <div className="gp-sec">审阅范围</div>
      {item("worktree", "未提交的改动", info.dirty ? `${info.dirty} 个文件` : "工作区是干净的")}
      {info.base && item("branch", "本分支全部改动", `相对 ${info.base}，${info.commits.length} 个提交 + 未提交`)}

      {changes && target && (
        <div className="gp-review">
          <div className="gp-rh">
            <span>{changes.label}</span>
            <button className="btn-text" onClick={() => onTarget(null)}>
              退出审阅
            </button>
          </div>
          {loading ? (
            <div className="dim small">分析中…</div>
          ) : total === 0 ? (
            <div className="dim small">没有函数级的改动（可能只改了注释、空白或非 C/C++ 文件）</div>
          ) : (
            <>
              <div className="gp-prog">
                <i style={{ width: `${(100 * done) / total}%` }} />
              </div>
              <div className="gp-pn">
                已审 {done} / {total} 个函数 · {changes.files.length} 个文件
              </div>
              {[...groups].map(([g, cs]) => (
                <div key={g}>
                  <div className="gp-g">{g}</div>
                  {cs.map((c) => {
                    const ok = reviewed[c.id] === c.hash;
                    return (
                      <div key={c.id + c.kind} className={`gp-f ${picked === c.id ? "on" : ""} ${ok ? "ok" : ""}`} onClick={() => onPick(c)} title={c.id}>
                        <span className={`chg k-${c.kind}`}>{KIND[c.kind]}</span>
                        <span className="gp-fn">{c.name}</span>
                        <input type="checkbox" checked={ok} title="标记为已审" onClick={(e) => e.stopPropagation()} onChange={(e) => onReview(c, e.target.checked)} />
                      </div>
                    );
                  })}
                </div>
              ))}
            </>
          )}
        </div>
      )}

      <div className="gp-sec">{info.base ? `本分支的提交（${info.commits.length}）` : `最近的提交`}</div>
      <div className="gp-commits">
        {info.commits.map((c) => (
          <div key={c.sha} className={`gp-c ${target === c.sha ? "on" : ""}`} onClick={() => onTarget(target === c.sha ? null : c.sha)} title={`${c.sha}\n${c.author}`}>
            <div className="gp-c-s">{c.subject}</div>
            <div className="gp-c-m">
              <code>{c.short}</code> · {c.author} · {ago(c.time)}
            </div>
          </div>
        ))}
        {info.commits.length === 0 && <div className="dim small" style={{ padding: "4px 12px" }}>还没有提交</div>}
      </div>
    </div>
  );
}
