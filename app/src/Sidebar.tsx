import { useMemo, useState } from "react";
import { shortName, type Fn, type ProjectView, type Status } from "./api";

interface Props {
  project: ProjectView;
  /** 积木视图里正在看的函数 */
  current: string | null;
  selected: string | null;
  onFn: (id: string) => void;
}

const Dot = ({ s }: { s: Status }) => <i className={`dot dot-${s}`} title={{ fresh: "说明最新", stale: "代码已变，说明待更新", missing: "尚无说明" }[s]} />;

export default function Sidebar({ project, current, selected, onFn }: Props) {
  const [q, setQ] = useState("");
  const [onlyTodo, setOnlyTodo] = useState(false);
  const [openFiles, setOpenFiles] = useState<Set<string>>(new Set());
  const toggleFile = (f: string) =>
    setOpenFiles((s) => {
      const n = new Set(s);
      if (n.has(f)) n.delete(f);
      else n.add(f);
      return n;
    });

  const byFile = useMemo(() => {
    const m = new Map<string, Fn[]>();
    for (const f of project.functions) (m.get(f.file) ?? m.set(f.file, []).get(f.file)!).push(f);
    for (const v of m.values()) v.sort((a, b) => a.line - b.line);
    return m;
  }, [project]);

  const modules = useMemo(() => {
    const m = new Map<string, string[]>();
    for (const file of byFile.keys()) {
      const mod = file.includes("/") ? file.slice(0, file.lastIndexOf("/")) : ".";
      (m.get(mod) ?? m.set(mod, []).get(mod)!).push(file);
    }
    return [...m].sort(([a], [b]) => a.localeCompare(b));
  }, [byFile]);

  const hits = useMemo(() => {
    const s = q.trim().toLowerCase();
    if (!s) return null;
    return project.functions
      .filter((f) => f.qual.toLowerCase().includes(s) || f.annotation?.summary.toLowerCase().includes(s))
      .slice(0, 200);
  }, [q, project]);

  const focusId = current ?? selected;
  const curFile = focusId ? project.functions.find((f) => f.id === focusId)?.file : undefined;
  const threads = project.threadMap.roots.map((id) => project.functions.find((f) => f.id === id)!).filter(Boolean);
  const todoCount = (fs: Fn[]) => fs.filter((f) => f.status !== "fresh").length;

  const fnRow = (f: Fn, withFile = false) => (
    <div key={f.id} className={`row fn-row ${focusId === f.id ? "active" : ""}`} onClick={() => onFn(f.id)} title={f.signature}>
      <Dot s={f.status} />
      <span className="fn-name">{f.class && !withFile ? "" : f.class ? f.class + "::" : ""}{shortName(f)}</span>
      {withFile && <span className="dim small">{f.file.split("/").pop()}</span>}
    </div>
  );

  return (
    <aside className="sidebar">
      <div className="search">
        <input placeholder="搜索函数 / 说明…" value={q} onChange={(e) => setQ(e.target.value)} />
        <label className="small">
          <input type="checkbox" checked={onlyTodo} onChange={(e) => setOnlyTodo(e.target.checked)} /> 只看待更新
        </label>
      </div>
      <div className="side-scroll">
        {hits ? (
          <>
            <div className="sec-h">搜索结果 {hits.length}</div>
            {hits.map((f) => fnRow(f, true))}
          </>
        ) : (
          <>
            <div className="sec-h">线程 {threads.length}</div>
            {threads.map((f) => fnRow(f, true))}
            <div className="sec-h">文件</div>
            {modules.map(([mod, files]) => (
              <div key={mod} className="mod">
                <div className="mod-h">{mod}</div>
                {files.map((file) => {
                  const fs = byFile.get(file)!;
                  const open = file === curFile || openFiles.has(file);
                  const todo = todoCount(fs);
                  if (onlyTodo && todo === 0) return null;
                  return (
                    <div key={file}>
                      <div className={`row file-row ${open ? "open" : ""}`} onClick={() => toggleFile(file)}>
                        <span>{file.split("/").pop()}</span>
                        <span className="dim small">{todo > 0 ? `${todo}/${fs.length}` : fs.length}</span>
                      </div>
                      {open && <div className="fn-list">{fs.filter((f) => !onlyTodo || f.status !== "fresh").map((f) => fnRow(f))}</div>}
                    </div>
                  );
                })}
              </div>
            ))}
          </>
        )}
      </div>
    </aside>
  );
}
