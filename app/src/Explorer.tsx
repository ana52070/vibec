import { MI } from "./menuIcons";
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { api, isLibrary, shortName, type Fn, type ProjectView, type GitStatus } from "./api";
import { buildChangeTree, changeMap, fileCounts, visibleRows } from "./ExplorerTree";
import ContextMenu, { type MenuItem, type MenuState } from "./ContextMenu";

export interface ExplorerProps {
  project: ProjectView;
  version: number;
  currentFile: string | null;
  reveal?: { rel: string; key: number };
  selectedFn: string | null;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn: (id: string) => void;
  onLocate: (id: string) => void;
  onRenamed: (from: string, to: string) => void;
  onBeforeRename: (rel: string) => void;
  onBeforeDelete: (rel: string) => void;
  onDeleted: (rel: string) => void;
  onRefresh: () => void;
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
  return <span className={`ex-file-icon ex-icon-${kind}`} aria-hidden="true">{kind === 'other' ? MI.spec : MI.code}</span>;
}

export default function Explorer({ project, version, currentFile, reveal, selectedFn, onOpenFile, onOpenFn, onLocate, onRenamed, onBeforeRename, onBeforeDelete, onDeleted, onRefresh }: ExplorerProps) {
  const expandedKey = `vibec.explorer.expanded:${project.root}`;
  const [expanded, setExpanded] = useState(() => new Set(savedStrings(expandedKey)));
  const [closed, setClosed] = useState(() => new Set(savedStrings("vibec.explorer.closed")));
  const [files, setFiles] = useState<string[]>([]);
  const [dirs, setDirs] = useState<string[]>([]);
  const [selection, setSelection] = useState<{ path: string; directory: boolean } | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [edit, setEdit] = useState<{ kind: "file" | "dir" | "rename"; parent: string; path: string; value: string; error?: string } | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const editLock = useRef(false);
  const treeRef = useRef<HTMLDivElement>(null);
  useEffect(() => { if (edit) { input.current?.focus(); input.current?.select(); } }, [edit?.path, edit?.kind]);
  const [excluded, setExcluded] = useState<string[]>([]);
  const query = "";
  const [changedOnly, setChangedOnly] = useState(false);
  const [gitStatus, setGitStatus] = useState<GitStatus>({staged:[],unstaged:[]});
  const [gitError, setGitError] = useState('');
  useEffect(() => {
    let alive=true;
    const refresh=()=>api.gitStatus().then(s=>{if(alive){setGitStatus(s);setGitError('');}},e=>{if(alive)setGitError(String(e));});
    void refresh(); const timer=window.setInterval(refresh,4000);
    window.addEventListener('vibec:file-saved',refresh);
    return ()=>{alive=false;clearInterval(timer);window.removeEventListener('vibec:file-saved',refresh);};
  },[project.root,version]);
  const changes=useMemo(()=>changeMap(gitStatus),[gitStatus]);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [retry, setRetry] = useState(0);
  const lastReveal = useRef<number | undefined>(undefined);
  const activeRow = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError(null);
    Promise.all([api.listFiles(), api.excludedDirs(), api.listDirs()]).then(([paths, excluded, directories]) => {
      if (alive) { setFiles(paths); setExcluded(excluded); setDirs(directories); }
    }, (e) => { if (alive) setError(String(e)); }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [project.root, version, retry]);
  useEffect(() => { save(expandedKey, [...expanded]); }, [expandedKey, expanded]);
  useEffect(() => { save("vibec.explorer.closed", [...closed]); }, [closed]);
  useEffect(() => {
    const rel = reveal?.key !== lastReveal.current ? reveal?.rel ?? currentFile : currentFile;
    lastReveal.current = reveal?.key;
    if (!rel) return;
    setClosed((old) => { const next = new Set(old); next.delete("files"); return next; });
    setExpanded((old) => {
      const next = new Set(old);
      const parts = rel.replace(/\/$/, "").split("/");
      if (rel.endsWith('/')) next.add(rel.slice(0,-1));
      for (let i = 1; i < parts.length; i++) next.add(parts.slice(0, i).join("/"));
      return next;
    });
    setSelection({path:rel.replace(/\/$/, ''),directory:rel.endsWith('/')});
  }, [currentFile, reveal?.key]);

  const tree = useMemo(() => buildChangeTree([...dirs, ...files, ...(edit && edit.kind !== "rename" ? [edit.path + (edit.kind === "dir" ? "/" : "")] : [])], changes, changedOnly), [files, dirs, edit?.path, edit?.kind, changes, changedOnly]);
  const rows = useMemo(() => visibleRows(tree, expanded, query), [tree, expanded, query]);
  useEffect(() => {
    const frame = requestAnimationFrame(() => activeRow.current?.scrollIntoView({ block: "nearest" }));
    return () => cancelAnimationFrame(frame);
  }, [currentFile, files, closed.has("files"), reveal?.key, expanded, selection?.path]);
  const counts = useMemo(() => fileCounts(project.functions.filter(f => !f.library)), [project.functions]);
  const outline = useMemo(() => project.functions.filter((f) => f.file === currentFile).sort((a, b) => a.line - b.line), [project.functions, currentFile]);
  const threads = useMemo(() => {
    const byId = new Map(project.functions.map((f) => [f.id, f]));
    return project.threadMap.roots.map((id) => byId.get(id)).filter((f): f is Fn => !!f && !f.library);
  }, [project.functions, project.threadMap.roots]);
  const toggle = (set: Set<string>, id: string) => { const next = new Set(set); if (next.has(id)) next.delete(id); else next.add(id); return next; };
  const begin = (kind: "file" | "dir" | "rename", path: string, directory = false) => {
    const parent = kind === "rename" || !directory ? path.split("/").slice(0, -1).join("/") : path;
     setClosed(old => { const next = new Set(old); next.delete("files"); return next; });
    setExpanded(old => {
      const next = new Set(old), parts = parent.split("/");
      for (let i = 1; i <= parts.length; i++) next.add(parts.slice(0, i).join("/"));
      return next;
    });
    editLock.current = false;
    setEdit({ kind, parent, path: kind === "rename" ? path : `${parent ? parent + "/" : ""}__vibec_new__`, value: kind === "rename" ? path.split("/").pop()! : "" });
  };
  const commitEdit = async () => {
    if (!edit || editLock.current) return;
    if (!edit.value) { setEdit(null); return; }
    const value = edit.value;
    const target = (edit.parent ? edit.parent + "/" : "") + value;
    const invalid = /[<>:\"/\\|?*\x00-\x1f]/.test(value) || /[ .]$/.test(value) || /^(\.{1,2}|\.git|\.vibec)$/i.test(value) || /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(value);
    const duplicate = [...files, ...dirs.map(d => d.slice(0, -1))].some(p => p.toLowerCase() === target.toLowerCase() && !(edit.kind === "rename" && p === edit.path));
    if (invalid || duplicate) { setEdit({ ...edit, error: duplicate ? "目标已存在" : "名称无效" }); input.current?.focus(); return; }
    if (edit.kind === "rename" && target === edit.path) { setEdit(null); return; }
    editLock.current = true; setWorking(true);
    try {
      if (edit.kind === "rename") { onBeforeRename(edit.path); await api.renamePath(edit.path, target); }
      else if (edit.kind === "dir") await api.createDir(target);
      else await api.createFile(target);
      setEdit(null); setRetry(v => v + 1);
      setSelection({ path: target, directory: edit.kind === "dir" || (edit.kind === "rename" && !!selection?.directory) });
      if (edit.kind === "rename") onRenamed(edit.path, target);
      else { onRefresh(); if (edit.kind === "file") onOpenFile(target); }
      treeRef.current?.focus();
    } catch (e) { setEdit({ ...edit, error: String(e) }); editLock.current = false; requestAnimationFrame(() => input.current?.focus()); }
    finally { setWorking(false); }
  };
  const run = (task: Promise<unknown>) => task.catch(e => setError(String(e)));
  const showMenu = (e: React.MouseEvent, target: { path: string; directory: boolean } | null) => {
    e.preventDefault(); e.stopPropagation(); setSelection(target); treeRef.current?.focus();
    const path = target?.path ?? "";
    const create: MenuItem[] = [
      { label: "新建文件…", icon: MI.newFile, onClick: () => begin("file", path, target?.directory ?? true) },
      { label: "新建文件夹…", icon: MI.newFolder, onClick: () => begin("dir", path, target?.directory ?? true) },
    ];
    const first = project.functions.filter(f => f.file === path && !f.library).sort((a, b) => a.line - b.line)[0];
    const items: MenuItem[] = target && !target.directory ? [
      { label: "打开", icon: MI.open, onClick: () => onOpenFile(path) },
      { label: "在画布中定位", icon: MI.locate, disabled: !first, onClick: () => first && onLocate(first.id) }, "-", ...create,
    ] : [...create];
    if (target) items.push("-", {
      icon: MI.library, label: isLibrary(project, path) ? "取消库代码标记（纳入分析）" : "标记为库代码（不分析）",
      onClick: () => { void run(api.setLibrary(path, !isLibrary(project, path)).then(() => { onRefresh(); })); },
    });
    items.push("-");
    if (target) items.push(
      { label: "复制路径", icon: MI.path, onClick: () => { void run(navigator.clipboard.writeText(project.root.replace(/[\\/]$/, "") + (project.root.includes("\\") ? "\\" + path.replaceAll("/", "\\") : "/" + path))); } },
      { label: "复制相对路径", icon: MI.copy, onClick: () => { void run(navigator.clipboard.writeText(path)); } },
    );
    items.push({ label: "在文件资源管理器中显示", icon: MI.reveal, onClick: () => { void run(api.revealPath(path)); } });
    if (target) items.push("-", { label: "重命名…", icon: MI.rename, hint: "F2", onClick: () => begin("rename", path, target.directory) }, { label: "删除", icon: MI.trash, hint: "Delete", danger: true, onClick: () => setDeleting(path) });
    if (!target || target.directory) { if (target) items.push("-"); items.push({ label: "折叠全部", icon: MI.collapse, onClick: () => {  setExpanded(new Set()); } }); }
    if (!target) items.push({ label: "刷新", icon: MI.refresh, onClick: () => { setRetry(v => v + 1); onRefresh(); } });
    setMenu({ x: e.clientX, y: e.clientY, items });
  };
  const section = (id: string, title: string, count: number, content: ReactNode) => (
    <section className={`ex-section ex-${id}`}>
      <button className="ex-heading" aria-expanded={!closed.has(id)} aria-controls={`ex-${id}-content`} onClick={() => setClosed((old) => toggle(old, id))}>
        <span className={`ex-chevron ${closed.has(id) ? "" : "ex-open"}`} aria-hidden="true">›</span>
        <span>{title}</span><span className="ex-section-count">{count}</span>
      </button>
      {!closed.has(id) && <div id={`ex-${id}-content`} className="ex-content" onContextMenu={id === "files" ? e => showMenu(e, null) : undefined}>{content}</div>}
    </section>
  );
  const fnRow = (fn: Fn, thread = false) => (
    <button key={fn.id} className={`ex-row ex-fn ${selectedFn === fn.id ? "ex-selected" : ""}`}
      title={`${fn.qual} · ${fn.file}:${fn.line}${fn.annotation?.summary ? `\n${fn.annotation.summary}` : ""}`}
      onClick={() => thread ? onOpenFn(fn.id) : onOpenFile(fn.file, fn.line)} onDoubleClick={() => { if (!thread) onOpenFn(fn.id); }}>
      <Dot fn={fn} /><span className="ex-label">{shortName(fn)}</span>{fn.library && <span className="sc-badge">库</span>}
      <span className="ex-summary">{fn.annotation?.summary ?? "未说明"}</span>
    </button>
  );
  return <aside className="ex-explorer" aria-label="工程资源管理器">
    {section("files", "资源管理器", files.length, <>
      <div className="file-segments ex-file-filter" role="group" aria-label="文件范围">{[[false,'全部文件'],[true,'只看改动']] .map(([value,label])=><button key={String(value)} aria-pressed={changedOnly===value} onClick={()=>setChangedOnly(value as boolean)}>{label as string}</button>)}</div>
      {gitError && <div className="ex-error" role="alert">Git 状态读取失败：{gitError}</div>}
      {loading && <div className="ex-empty" role="status">正在读取文件列表…</div>}
      {error && <div className="ex-error" role="alert">{error}<button onClick={() => setRetry((v) => v + 1)}>重试</button></div>}
      <div ref={treeRef} className="exm-tree" role="tree" aria-label="工程文件" tabIndex={0} onContextMenu={e => showMenu(e, null)} onKeyDown={e => {
        if ((e.target as HTMLElement).tagName === "INPUT" || !selection || edit || deleting) return;
        if (e.key === "F2") { e.preventDefault(); begin("rename", selection.path, selection.directory); }
        if (e.key === "Delete") { e.preventDefault(); setDeleting(selection.path); }
      }}>
        {rows.map(({ node, depth }) => {
          const directory = !!node.children;
          const change=changes.get(node.path);
          const open = directory && (!!query.trim() || expanded.has(node.path));
          const library = isLibrary(project, node.path);
          const dim = node.path.split("/").slice(0, directory ? undefined : -1).some((part) => excluded.includes(part));
          const count = /\.(c|h|cpp|hpp|cc|cxx|hh|hxx)$/i.test(node.name) ? counts.get(node.path) : undefined;
          if (edit?.path === node.path) return <div key={node.path} className="exm-edit" style={{ paddingLeft: 24 + depth * 14 }}>
            <input ref={input} aria-label={edit.kind === "rename" ? "重命名" : "新建名称"} value={edit.value} disabled={working} aria-invalid={!!edit.error} onChange={e => setEdit({ ...edit, value: e.target.value, error: undefined })}
              onBlur={() => { void commitEdit(); }} onKeyDown={e => { e.stopPropagation(); if (e.key === "Enter") { e.preventDefault(); void commitEdit(); } if (e.key === "Escape") { e.preventDefault(); editLock.current = true; setEdit(null); treeRef.current?.focus(); } }} />
            {edit.error && <div role="alert" className="exm-validation">{edit.error}</div>}
          </div>;
          return <button key={node.path} ref={node.path === (selection?.path ?? currentFile) ? activeRow : undefined} role="treeitem" aria-level={depth + 1}
            aria-expanded={directory ? open : undefined} aria-selected={node.path === (selection?.path ?? currentFile)}
            className={`ex-row ${dim ? "ex-excluded" : ""} ${node.path === (selection?.path ?? currentFile) ? "ex-selected" : ""}`}
            onContextMenu={e => showMenu(e, { path: node.path, directory })}
            style={{ paddingLeft: 10 + depth * 14, '--tree-indent': `${depth * 14}px` } as CSSProperties} title={node.path} onClick={() => { setSelection({ path: node.path, directory }); directory ? setExpanded((old) => toggle(old, node.path)) : onOpenFile(node.path); }}>
            {depth>0 && <span className="ex-guides" aria-hidden="true">{Array.from({length:depth},(_,i)=><i key={i} style={{left:17+i*14}}/>)}</span>}
            {directory ? <><span className={`ex-chevron ${open ? "ex-open" : ""}`} aria-hidden="true">›</span><span className="ex-folder" aria-hidden="true" /></> : <><span className="ex-indent" /><span className={`ex-git-letter ex-git-${change?.status ?? ""}`}>{change?.status ?? ""}</span><FileIcon name={node.name} /></>}
            <span className="ex-label" style={{ color: library ? "var(--mute)" : undefined }}>{node.name}{directory && !!node.changeCount && <span className="ex-change-count"> ({node.changeCount})</span>}</span>
            {!directory && change && <span className="ex-numstat" title="相对 HEAD 的已保存改动">{change.additions != null && <span>+{change.additions}</span>}{change.deletions != null && <span>−{change.deletions}</span>}{change.additions===null && '二进制'}</span>}
            {library && <span className="sc-badge" title="库代码：保留解析与跳转，不进入画布和待说明列表">库</span>}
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
    {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    {deleting && <div className="exm-backdrop" onKeyDown={e => { if (e.key === "Escape" && !working) setDeleting(null); }}>
      <div className="exm-dialog" role="alertdialog" aria-modal="true" aria-label="确认删除">
        <strong>移到回收站？</strong><p>{deleting}</p><p>文件夹中的内容会一起移到回收站。</p>
        <div><button autoFocus disabled={working} onClick={() => { setDeleting(null); treeRef.current?.focus(); }}>取消</button><button disabled={working} onClick={async () => {
          setWorking(true); try { onBeforeDelete(deleting); await api.deletePath(deleting); onDeleted(deleting); setDeleting(null); setSelection(null); setRetry(v => v + 1); treeRef.current?.focus(); }
          catch (e) { setError(String(e)); setDeleting(null); } finally { setWorking(false); }
        }}>{working ? "正在删除…" : "移到回收站"}</button></div>
      </div>
    </div>}
  </aside>;
}
