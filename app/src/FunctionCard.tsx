import { Handle, Position, type NodeProps } from "@xyflow/react";
import { memo } from "react";
import { shortName } from "./api";
import type { CardNode } from "./views";

const fileShort = (f: string) => f.split("/").pop();

function FunctionCard({ data, selected }: NodeProps<CardNode>) {
  const { fn, role } = data;
  const a = fn.annotation;
  const cls = ["card", `role-${role}`, `st-${fn.status}`, selected ? "selected" : "", fn.threadEntry || role === "thread" ? "is-thread" : ""].join(" ");

  if (role === "ghost") {
    return (
      <div className={cls}>
        <Handle type="target" position={Position.Left} />
        <div className="card-head">
          {fn.class && <div className="card-class">{fn.class}</div>}
          <div className="card-name">{shortName(fn)}</div>
        </div>
        {a && <div className="card-summary ghost-summary">{a.summary}</div>}
        <Handle type="source" position={Position.Right} />
      </div>
    );
  }

  return (
    <div className={cls}>
      <Handle type="target" position={Position.Left} />
      <div className="card-bar" />
      <div className="card-head">
        <div className="card-class">
          {fn.class ?? (fn.module === "." ? fn.file : fn.module)}
          {(fn.threadEntry || role === "thread") && <span className="tag tag-thread">{fn.name === "main" ? "主线程" : /Handler$/.test(fn.name) ? "中断" : "线程"}</span>}
          {fn.isLoop && <span className="tag">循环</span>}
        </div>
        <div className="card-name">{shortName(fn)}</div>
      </div>

      {a ? (
        <div className="card-body">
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
        <div className="card-body card-empty">尚无白话说明</div>
      )}

      {data.syncs && data.syncs.length > 0 && (
        <div className="card-sync">
          <div className="card-sync-h">跨线程对象</div>
          {data.syncs.slice(0, 6).map((s) => (
            <div key={s} className="mono">{s.split("::").pop()}</div>
          ))}
          {data.syncs.length > 6 && <div className="dim">… 另 {data.syncs.length - 6} 个</div>}
        </div>
      )}

      <div className="card-foot">
        <span className="mono">
          {fileShort(fn.file)}:{fn.line}
        </span>
        {data.groupSize != null && data.groupSize > 1 && <span>执行 {data.groupSize} 个函数</span>}
        {fn.status === "stale" && <span className="stale-badge">代码已变 · 待重读</span>}
      </div>
      <Handle type="source" position={Position.Right} />
    </div>
  );
}

export default memo(FunctionCard);
