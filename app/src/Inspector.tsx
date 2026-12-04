import { shortName, type Fn, type GEdge } from "./api";
import CodePane from "./CodePane";
import type { Index } from "./views";

interface Props {
  onClose: () => void;
  fn: Fn;
  ix: Index;
  version: number;
  onSelect: (id: string) => void;
  onFocus: (id: string) => void;
}

const STATUS = {
  fresh: ["说明最新", "st-fresh"],
  stale: ["代码已变 · 说明待更新", "st-stale"],
  missing: ["尚无白话说明", "st-missing"],
} as const;

function Links({ title, edges, pick, ix, onSelect }: { title: string; edges: GEdge[]; pick: (e: GEdge) => string; ix: Index; onSelect: (id: string) => void }) {
  if (!edges.length) return null;
  return (
    <div className="ins-links">
      <div className="ins-h">{title}</div>
      {edges.map((e) => {
        const f = ix.byId.get(pick(e));
        if (!f) return null;
        return (
          <div key={e.kind + pick(e)} className="row" onClick={() => onSelect(f.id)}>
            <i className={`dot dot-${f.status}`} />
            <span className="fn-name">
              {f.class ? f.class + "::" : ""}
              {shortName(f)}
            </span>
            {e.kind === "spawn" && <span className="tag tag-thread">线程</span>}
            {e.kind === "flow" && <span className="tag tag-flow">{e.label}</span>}
            {e.inferred && e.kind === "call" && <span className="dim small">推测</span>}
          </div>
        );
      })}
    </div>
  );
}

export default function Inspector({ onClose, fn, ix, version, onSelect, onFocus }: Props) {
  const a = fn.annotation;
  const [label, cls] = STATUS[fn.status];
  const copy = (s: string) => navigator.clipboard.writeText(s);
  return (
    <div className="inspector">
      <div className="ins-top">
        <button className="ins-close" onClick={onClose} title="关闭">×</button>
        <div className="ins-class">{fn.class ?? fn.module}</div>
        <div className="ins-name">{shortName(fn)}</div>
        <div className="ins-meta">
          <span className={`badge ${cls}`}>{label}</span>
          <span className="mono dim">
            {fn.file}:{fn.line}-{fn.endLine}
          </span>
        </div>
        <div className="ins-actions">
          <button onClick={() => onFocus(fn.id)}>展开调用视图</button>
          <button onClick={() => copy(fn.id)} title="复制函数 ID，可在 harness 里用 vibec show <ID>">
            复制 ID
          </button>
        </div>
        {a ? (
          <div className="ins-ann">
            <div className="card-summary">{a.summary}</div>
            {a.steps.length > 0 && (
              <ol className="card-steps">
                {a.steps.map((s, i) => (
                  <li key={i}>
                    <span className="n">{i + 1}</span>
                    <span>{s}</span>
                  </li>
                ))}
              </ol>
            )}
            {a.note && <div className="card-note">⚠ {a.note}</div>}
          </div>
        ) : (
          <div className="ins-ann dim small">
            在 harness 里运行 <code>vibec stale</code>，让 AI 按 skill 补白话说明。
          </div>
        )}
        <div className="ins-grid">
          <Links title="谁调用它" edges={ix.inc.get(fn.id) ?? []} pick={(e) => e.from} ix={ix} onSelect={onSelect} />
          <Links title="它调用谁" edges={ix.out.get(fn.id) ?? []} pick={(e) => e.to} ix={ix} onSelect={onSelect} />
        </div>
        {fn.fields.length > 0 && (
          <div className="ins-fields">
            <span className="ins-h">用到的成员</span> <span className="mono small">{fn.fields.join("  ")}</span>
          </div>
        )}
      </div>
      <CodePane file={fn.file} from={fn.line} to={fn.endLine} version={version} />
    </div>
  );
}
