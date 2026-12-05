import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, shortName, type Fn, type ProjectView } from "./api";
import { buildTree, fileCounts, visibleRows } from "./ExplorerTree";

export interface ExplorerProps {
  project: ProjectView;
  version: number;
  currentFile: string | null;
  reveal?: { rel: string; key: number };
  selectedFn: string | null;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn: (id: string) => void;
}

function savedStrings(key: string): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(value) ? value.filter((s): s is string => typeof s === "string") : [];
  } catch { return []; }
}
function save(key: string, value: unknown) {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* 存储不可用时保留本次会话状态 */ }
}

const Dot = ({ fn }: { fn: Fn }) => <i className={`ex-dot ex-dot-${fn.status}`} title={{ fresh: "说明最新", stale: "待重读", missing: "未说明" }[fn.status]} />;
function FileIcon({ name }: { name: string }) {
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  const kind = ["c", "h", "cpp", "hpp", "cc", "cxx", "hh", "hxx"].includes(ext) ? ext : "other";
  return <span className={`ex-file-icon ex-icon-${kind}`} aria-hidden="true">{{ c: "C", h: "H", cpp: "C+", cc: "C+", cxx: "C+", hpp: "H+", hh: "H+", hxx: "H+" }[kind] ?? (ext.slice(0, 2) || "·")}</span>;
}

export default function Explorer({ project, version, currentFile, reveal, selectedFn, onOpenFile, onOpenFn }: ExplorerProps) {
  const expandedKey = `vibec.explorer.expanded:${project.root}`;
  const [expanded, setExpanded] = useState(() => new Set(savedStrings(expandedKey)));
  const [closed, setClosed] = useState(() => new Set(savedStrings("vibec.explorer.closed")));
  const [files, setFiles] = useState<string[]>([]);
  const [excluded, setExcluded] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [retry, setRetry] = useState(0);
  const activeRow = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError(null);
    Promise.all([api.listFiles(), api.excludedDirs()]).then(([paths, dirs]) => {
      if (alive) { setFiles(paths); setExcluded(dirs); }
    }, (e) => { if (alive) setError(String(e)); }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [project.root, version, retry]);
  useEffect(() => { save(expandedKey, [...expanded]); }, [expandedKey, expanded]);
  useEffect(() => { save("vibec.explorer.closed", [...closed]); }, [closed]);
  useEffect(() => {
    const rel = currentFile ?? reveal?.rel;
    if (!rel) return;
    setQuery("");
    setClosed((old) => { const next = new Set(old); next.delete("files"); return next; });
    setExpanded((old) => {
      const next = new Set(old);
      const parts = rel.split("/");
      for (let i = 1; i < parts.length; i++) next.add(parts.slice(0, i).join("/"));
      return next;
    });
  }, [currentFile, reveal?.key]);

  const tree = useMemo(() => buildTree(files), [files]);
  const rows = useMemo(() => visibleRows(tree, expanded, query), [tree, expanded, query]);
  useEffect(() => {
    const frame = requestAnimationFrame(() => activeRow.current?.scrollIntoView({ block: "nearest" }));
    return () => cancelAnimationFrame(frame);
  }, [currentFile, files, closed.has("files"), reveal?.key, expanded]);
  const counts = useMemo(() => fileCounts(project.functions), [project.functions]);
  const outline = useMemo(() => project.functions.filter((f) => f.file === currentFile).sort((a, b) => a.line - b.line), [project.functions, currentFile]);
  const threads = useMemo(() => {
    const byId = new Map(project.functions.map((f) => [f.id, f]));
    return project.threadMap.roots.map((id) => byId.get(id)).filter((f): f is Fn => !!f);
  }, [project.functions, project.threadMap.roots]);
  const toggle = (set: Set<string>, id: string) => { const next = new Set(set); if (next.has(id)) next.delete(id); else next.add(id); return next; };
  const section = (id: string, title: string, count: number, content: ReactNode) => (
    <section className={`ex-section ex-${id}`}>
      <button className="ex-heading" aria-expanded={!closed.has(id)} aria-controls={`ex-${id}-content`} onClick={() => setClosed((old) => toggle(old, id))}>
        <span className={`ex-chevron ${closed.has(id) ? "" : "ex-open"}`} aria-hidden="true">›</span>
        <span>{title}</span><span className="ex-section-count">{count}</span>
      </button>
      {!closed.has(id) && <div id={`ex-${id}-content`} className="ex-content">{content}</div>}
    </section>
  );
  const fnRow = (fn: Fn, thread = false) => (
    <button key={fn.id} className={`ex-row ex-fn ${selectedFn === fn.id ? "ex-selected" : ""}`}
      title={`${fn.qual} · ${fn.file}:${fn.line}${fn.annotation?.summary ? `\n${fn.annotation.summary}` : ""}`}
      onClick={() => thread ? onOpenFn(fn.id) : onOpenFile(fn.file, fn.line)} onDoubleClick={() => { if (!thread) onOpenFn(fn.id); }}>
      <Dot fn={fn} /><span className="ex-label">{shortName(fn)}</span>
      <span className="ex-summary">{fn.annotation?.summary ?? "未说明"}</span>
    </button>
  );
  return <aside className="ex-explorer" aria-label="工程资源管理器">
    <div className="ex-filter"><input aria-label="按文件名过滤" placeholder="按文件名过滤…" value={query} onChange={(e) => setQuery(e.target.value)} /></div>
    {section("files", "资源管理器", files.length, <>
      {loading && <div className="ex-empty" role="status">正在读取文件列表…</div>}
      {error && <div className="ex-error" role="alert">{error}<button onClick={() => setRetry((v) => v + 1)}>重试</button></div>}
      <div role="tree" aria-label="工程文件">
        {rows.map(({ node, depth }) => {
          const directory = !!node.children;
          const open = directory && (!!query.trim() || expanded.has(node.path));
          const dim = node.path.split("/").slice(0, directory ? undefined : -1).some((part) => excluded.includes(part));
          const count = /\.(c|h|cpp|hpp|cc|cxx|hh|hxx)$/i.test(node.name) ? counts.get(node.path) : undefined;
          return <button key={node.path} ref={node.path === currentFile ? activeRow : undefined} role="treeitem" aria-level={depth + 1}
            aria-expanded={directory ? open : undefined} aria-selected={node.path === currentFile}
            className={`ex-row ${dim ? "ex-excluded" : ""} ${node.path === currentFile ? "ex-selected" : ""}`}
            style={{ paddingLeft: 10 + depth * 14 }} title={node.path} onClick={() => directory ? setExpanded((old) => toggle(old, node.path)) : onOpenFile(node.path)}>
            {directory ? <><span className={`ex-chevron ${open ? "ex-open" : ""}`} aria-hidden="true">›</span><span className="ex-folder" aria-hidden="true" /></> : <><span className="ex-indent" /><FileIcon name={node.name} /></>}
            <span className="ex-label">{node.name}</span>
            {!!count?.stale && <span className="ex-count ex-stale" title={`${count.stale} 个函数待重读`}><i />{count.stale}</span>}
            {!!count?.missing && <span className="ex-count" title={`${count.missing} 个函数未说明`}>{count.missing}</span>}
          </button>;
        })}
      </div>
      {!loading && !error && !rows.length && <div className="ex-empty">{query ? "没有匹配的文件" : "工程中没有文件"}</div>}
      {files.length === 20000 && <div className="ex-empty">文件列表已达 20000 项上限</div>}
    </>)}
    {section("outline", "大纲", outline.length, outline.length ? outline.map((f) => fnRow(f)) : <div className="ex-empty">{currentFile ? "当前文件没有函数" : "选择文件查看大纲"}</div>)}
    {section("threads", "线程", threads.length, threads.length ? threads.map((f) => fnRow(f, true)) : <div className="ex-empty">没有线程入口</div>)}
  </aside>;
}
