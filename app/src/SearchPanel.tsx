import { useEffect, useMemo, useRef, useState } from "react";
import { api, shortName, type Hit, type ProjectView, type SearchResult } from "./api";

export interface SearchPanelProps {
  project: ProjectView;
  autoFocusKey?: number;
  initialQuery?: string;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn: (id: string) => void;
}

/** 与后端共用正则子集；提前拦截 Rust regex 不支持的回溯引用和环视。 */
export function searchExpression(query: string, caseSensitive: boolean, wholeWord: boolean, regex: boolean): RegExp {
  if (regex && /(^|[^\\])(\\\\)*\(\?(?:[=!]|<[=!])|(^|[^\\])(\\\\)*\\(?:[1-9]|k<)/.test(query)) {
    throw new Error("正则不支持环视或回溯引用");
  }
  let source = regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  if (wholeWord) source = `(?<![\\p{L}\\p{M}\\p{N}_])(?:${source})(?![\\p{L}\\p{M}\\p{N}_])`;
  return new RegExp(source, caseSensitive ? "u" : "iu");
}

function HitText({ hit }: { hit: Hit }) {
  const chars = Array.from(hit.text);
  const start = Math.max(0, hit.col - hit.textStart);
  const end = Math.min(chars.length, start + hit.len);
  // 侧栏较窄，压缩命中前的上下文，避免橙色片段落在省略号之后。
  const visibleStart = Math.max(0, start - 16);
  return <>{hit.textStart + visibleStart > 0 && <span className="sr-ellipsis">…</span>}{chars.slice(visibleStart, start).join("")}<mark className={hit.len === 0 ? "sr-zero" : undefined}>{chars.slice(start, end).join("")}</mark>{chars.slice(end).join("")}</>;
}

const empty: SearchResult = { files: [], total: 0, truncated: false };

export function SearchPanel({ project, autoFocusKey, initialQuery = "", onOpenFile, onOpenFn }: SearchPanelProps) {
  const [query, setQuery] = useState(initialQuery);
  const [caseSensitive, setCase] = useState(false);
  const [wholeWord, setWord] = useState(false);
  const [regex, setRegex] = useState(false);
  const [include, setInclude] = useState("");
  const [includeExcluded, setAll] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [result, setResult] = useState(empty);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);
  const [composing, setComposing] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const immediate = useRef(false);
  const validation = useMemo(() => {
    try { return { expression: searchExpression(query, caseSensitive, wholeWord, regex), error: "" }; }
    catch (e) { return { expression: null, error: `正则表达式无效：${String(e instanceof Error ? e.message : e)}` }; }
  }, [query, caseSensitive, wholeWord, regex]);

  useEffect(() => { setQuery(initialQuery); }, [initialQuery]);
  useEffect(() => { input.current?.focus(); input.current?.select(); }, [autoFocusKey]);
  useEffect(() => { setCollapsed(new Set()); }, [project.root, query]);
  useEffect(() => {
    let active = true;
    setError(""); setResult(empty);
    if (!query || validation.error || composing) { setBusy(false); return; }
    setBusy(true);
    const delay = immediate.current ? 0 : 250;
    immediate.current = false;
    const timer = window.setTimeout(() => {
      api.searchText({ query, caseSensitive, wholeWord, regex, include: include || null, includeExcluded, maxResults: 2000 })
        .then(r => { if (active) setResult(r); })
        .catch(e => { if (active) setError(`搜索失败：${String(e)}`); })
        .finally(() => { if (active) setBusy(false); });
    }, delay);
    // 已发出的请求仍可结束，只有最新一次结果能够更新界面。
    return () => { active = false; window.clearTimeout(timer); };
  }, [query, caseSensitive, wholeWord, regex, include, includeExcluded, project.root, validation.error, revision, composing]);

  const functions = useMemo(() => {
    const expression = validation.expression;
    if (!query || !expression || composing) return [];
    return project.functions.filter(f => [f.name, f.qual, f.annotation?.summary ?? ""].some(s => expression.test(s))).slice(0, 20);
  }, [project.functions, query, validation, composing]);

  return <section className="sr-panel" aria-label="全工程搜索">
    <div className="sr-title">搜索</div>
    <form className="sr-controls" onSubmit={e => { e.preventDefault(); if (!composing) { immediate.current = true; setRevision(v => v + 1); } }}>
      <div className={`sr-searchbox${validation.error ? " sr-invalid" : ""}`}>
        <input ref={input} aria-label="搜索工程文本" aria-invalid={!!validation.error} aria-describedby={validation.error ? "sr-query-error" : undefined} placeholder="搜索工程文本" value={query} onChange={e => setQuery(e.target.value)} onCompositionStart={() => setComposing(true)} onCompositionEnd={() => setComposing(false)} />
        <button type="button" title="区分大小写" aria-label="区分大小写" aria-pressed={caseSensitive} onClick={() => setCase(v => !v)}>Aa</button>
        <button type="button" className="sr-word" title="全词匹配" aria-label="全词匹配" aria-pressed={wholeWord} onClick={() => setWord(v => !v)}>ab</button>
        <button type="button" title="正则表达式" aria-label="正则表达式" aria-pressed={regex} onClick={() => setRegex(v => !v)}>.*</button>
      </div>
      {validation.error && <p id="sr-query-error" className="sr-error" role="alert">{validation.error}</p>}
      <button type="button" className="sr-options" aria-expanded={expanded} onClick={() => setExpanded(v => !v)}>{expanded ? "▾" : "▸"} 搜索范围</button>
      {expanded && <div className="sr-filters"><label>要包含的文件<input placeholder="例如 *.cpp 或 src/" value={include} onChange={e => setInclude(e.target.value)} /></label><label className="sr-check"><input type="checkbox" checked={includeExcluded} onChange={e => setAll(e.target.checked)} />也搜第三方目录</label></div>}
    </form>
    <div className="sr-results" aria-busy={busy}>
      {error && <p className="sr-error" role="alert">{error}</p>}
      {functions.length > 0 && <div className="sr-functions"><h3>函数 <span>{functions.length === 20 ? "前 20 条" : functions.length}</span></h3>{functions.map(f => <button className="sr-function" key={f.id} onClick={() => onOpenFn(f.id)} title={`${f.qual}\n${f.annotation?.summary ?? ""}`}><strong>{shortName(f)}</strong><span>{f.annotation?.summary || f.qual}</span></button>)}</div>}
      {query && !validation.error && <p className="sr-stat" role="status">{busy ? "正在搜索…" : `${result.total} 个结果，${result.files.length} 个文件`}{result.truncated && " · 已达上限，请缩小搜索范围"}</p>}
      {result.files.map(file => {
        const slash = file.rel.lastIndexOf("/");
        const closed = collapsed.has(file.rel);
        return <div className="sr-file" key={file.rel}>
          <button className="sr-file-head" aria-expanded={!closed} title={file.rel} onClick={() => setCollapsed(prev => { const next = new Set(prev); if (closed) next.delete(file.rel); else next.add(file.rel); return next; })}><span>{closed ? "▸" : "▾"}</span><strong>{file.rel.slice(slash + 1)}</strong><span className="sr-dir">{file.rel.slice(0, slash + 1)}</span><span className="sr-count">{file.hits.length}</span></button>
          {!closed && file.hits.map((hit, i) => <button className="sr-hit" key={`${hit.line}:${hit.col}:${i}`} title={`${file.rel}:${hit.line}:${hit.col + 1}`} onClick={() => onOpenFile(file.rel, hit.line)}><span className="sr-line">{hit.line}</span><code><HitText hit={hit} /></code></button>)}
        </div>;
      })}
      {!query && <p className="sr-hint">输入文字，搜索代码与函数说明</p>}
    </div>
  </section>;
}
