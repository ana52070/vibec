import { useEffect, useMemo, useRef, useState } from "react";
import { api, shortName, type ProjectView, type LoopState, type SearchResult } from "./api";
import { setPendingRoute } from './loop/pendingRoute';
import { useComposer } from './composer/ComposerContext';
import { searchExpression } from './SearchPanel';
import { MI } from './menuIcons';

export interface QuickOpenProps {
  loopState?: LoopState | null;
  open: boolean;
  onClose: () => void;
  files: string[];
  project: ProjectView;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn?: (id: string) => void;
  onLocate?: (id: string) => void;
}

export interface FuzzyMatch { score: number; indices: number[] }

/** 字符子序列匹配，连续片段和词首得到更高分；索引以字符计数。 */
export function fuzzyMatch(text: string, query: string): FuzzyMatch | null {
  const source = Array.from(text);
  const target = Array.from(query.toLocaleLowerCase());
  if (!target.length) return { score: 0, indices: [] };
  let best: FuzzyMatch | null = null;
  for (let start = 0; start < source.length; start++) {
    if (source[start].toLocaleLowerCase() !== target[0]) continue;
    let j = 0, score = 0, previous = -2;
    const indices: number[] = [];
    for (let i = start; i < source.length && j < target.length; i++) {
      if (source[i].toLocaleLowerCase() !== target[j]) continue;
      score += 10 + (i === previous + 1 ? 20 : 0);
      if (i === 0 || /[\s/\\_.:\-]/.test(source[i - 1]) || (/[a-z]/.test(source[i - 1]) && /[A-Z]/.test(source[i]))) score += 12;
      indices.push(i); previous = i; j++;
    }
    if (j !== target.length) continue;
    score -= start * 0.3 + (previous - start + 1 - target.length) * 2;
    if (source.length === target.length) score += 30;
    if (!best || score > best.score) best = { score, indices };
  }
  return best;
}

export function parseQuickQuery(value: string): { query: string; functionsOnly: boolean; line?: number } {
  let query = value.trim();
  const functionsOnly = query.startsWith("@");
  if (functionsOnly) query = query.slice(1).trimStart();
  const suffix = /:(\d+)$/.exec(query);
  const n = suffix ? Number(suffix[1]) : 0;
  if (suffix && Number.isSafeInteger(n) && n > 0) return { query: query.slice(0, suffix.index), functionsOnly, line: n };
  return { query, functionsOnly };
}

interface QuickItem {
  kind: "file" | "fn" | "task" | "code" | "command";
  run?: () => void;
  key: string;
  rel: string;
  id?: string;
  library?: boolean;
  line?: number;
  label: string;
  detail: string;
  summary: string;
  indices: number[];
  detailIndices?: number[];
  summaryIndices?: number[];
  score: number;
}

export function rankQuickOpen(files: string[], project: ProjectView, value: string): QuickItem[] {
  const { query, functionsOnly } = parseQuickQuery(value);
  const items: QuickItem[] = [];
  if (!functionsOnly) for (const rel of files) {
    const slash = rel.lastIndexOf("/");
    const label = rel.slice(slash + 1);
    const name = fuzzyMatch(label, query);
    const full = fuzzyMatch(rel, query);
    if (!name && !full) continue;
    const offset = Array.from(rel.slice(0, slash + 1)).length;
    items.push({ kind: "file", key: `file:${rel}`, rel, label, detail: rel.slice(0, slash + 1), summary: "", indices: name?.indices ?? full!.indices.filter(i => i >= offset).map(i => i - offset), detailIndices: name ? [] : full!.indices.filter(i => i < offset), score: name ? name.score + 120 : full!.score + 20 });
  }
  for (const f of project.functions) {
    const name = fuzzyMatch(f.name, query);
    const qual = fuzzyMatch(f.qual, query);
    const summary = fuzzyMatch(f.annotation?.summary ?? "", query);
    if (!name && !qual && !summary) continue;
    const label = shortName(f);
    // 匿名函数短名去掉尖括号，字符位置随之平移。
    const indices = name?.indices.map(i => f.name.startsWith("<") ? i - 1 : i).filter(i => i >= 0 && i < Array.from(label).length) ?? [];
    items.push({ kind: "fn", key: `fn:${f.id}`, id: f.id, library: f.library, rel: f.file, line: f.line, label, detail: `${f.file}:${f.line}`, summary: f.annotation?.summary ?? "", indices, summaryIndices: summary?.indices ?? [], score: Math.max(name ? name.score + 110 : -Infinity, qual ? qual.score + 50 : -Infinity, summary ? summary.score - 30 : -Infinity) });
  }
  return items.sort((a, b) => b.score - a.score || a.key.localeCompare(b.key)).slice(0, 50);
}

function recentFiles(key: string): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(value) ? [...new Set(value.filter((v): v is string => typeof v === "string"))].slice(0, 10) : [];
  } catch { return []; }
}

export function useQuickOpenHotkey(setOpen: (v: boolean) => void): void {
  useEffect(() => {
    const listener = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "p") { e.preventDefault(); setOpen(true); }
      else if (e.key === "Escape" && !e.isComposing) setOpen(false);
    };
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, [setOpen]);
}

function Matched({ text, indices }: { text: string; indices: number[] }) {
  const hits = new Set(indices);
  return <>{Array.from(text).map((c, i) => hits.has(i) ? <b key={i}>{c}</b> : <span key={i}>{c}</span>)}</>;
}

export function QuickOpen({ open, onClose, files, project, loopState, onOpenFile, onOpenFn, onLocate }: QuickOpenProps) {
  const composer = useComposer();
  const [content, setContent] = useState<SearchResult | null>(null), [searchError,setSearchError] = useState('');
  const [options,setOptions]=useState({caseSensitive:false,wholeWord:false,regex:false,includeExcluded:false});
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [recents, setRecents] = useState<string[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const composing = useRef(false);
  const storageKey = `vibec.quickOpen.recent:${project.root}`;
  const parsed = useMemo(() => parseQuickQuery(query), [query]);
  const baseItems = useMemo<QuickItem[]>(() => {
    if (parsed.query || parsed.functionsOnly) return rankQuickOpen(files, project, query);
    const available = new Set(files);
    return recents.filter(rel => available.has(rel)).map(rel => ({ kind: "file" as const, key: `file:${rel}`, rel, label: rel.slice(rel.lastIndexOf("/") + 1), detail: rel.slice(0, rel.lastIndexOf("/") + 1), summary: "", indices: [], score: 0 }));
  }, [files, project, query, parsed, recents]);
  useEffect(() => {
    let live = true; setContent(null); setSearchError('');
    if(!open || !parsed.query || parsed.functionsOnly || query.startsWith('>')) return;
    try {searchExpression(parsed.query,options.caseSensitive,options.wholeWord,options.regex);} catch(e) {setSearchError(String(e));return;}
    const timer=setTimeout(()=>void api.searchText({query:parsed.query,...options,include:null,maxResults:60}).then(r=>{if(live)setContent(r);},e=>{if(live)setSearchError(String(e));}),250);
    return()=>{live=false;clearTimeout(timer);};
  }, [open,parsed.query,parsed.functionsOnly,project.root,options]);
  const items = useMemo(() => {
    const commands = [
      ['AI 任务草稿',()=>composer.setExpanded(true)],['新建 issue',()=>window.dispatchEvent(new CustomEvent('vibec:new-issue',{detail:{}}))],['任务 · 工作区改动',()=>{setPendingRoute({page:'home',tab:'worktree'});window.dispatchEvent(new Event('vibec:open-loop'));}],['设置',()=>void api.openSettings()],['终端',()=>window.dispatchEvent(new KeyboardEvent('keydown',{ctrlKey:true,code:'Backquote'}))],
    ] as const;
    const commandItems:QuickItem[] = commands.filter(([label])=>fuzzyMatch(label,query.replace(/^>\s*/,''))).map(([label,run])=>({kind:'command',key:label,rel:'',label,detail:'命令',summary:'',indices:[],score:0,run}));
    if(query.startsWith('>')) return commandItems;
    if(parsed.functionsOnly) return baseItems;
    const tasks:QuickItem[]=[...(loopState?.issues ?? []).map(i=>({id:`#${i.id}`,label:`#${i.id} ${i.title}`,run:()=>setPendingRoute({page:'issue',issueId:i.id})})),...(loopState?.prs ?? []).map(p=>({id:p.id,label:`PR ${p.id} ${p.title}`,run:()=>setPendingRoute({page:'pr',prId:p.id})}))].filter(i=>fuzzyMatch(i.label,parsed.query)).map(i=>({kind:'task',key:`task:${i.id}`,rel:'',label:i.label,detail:'Issue · PR',summary:'',indices:[],score:0,run:()=>{i.run();window.dispatchEvent(new Event('vibec:open-loop'));}}));
    const code:QuickItem[]=(content?.files ?? []).flatMap(f=>f.hits.map(h=>({kind:'code' as const,key:`code:${f.rel}:${h.line}:${h.col}`,rel:f.rel,line:h.line,label:h.text,detail:`${f.rel}:${h.line}`,summary:'',indices:[],score:0}))).slice(0,25);
    return [...baseItems.filter(i=>i.kind==='fn').slice(0,12),...tasks.slice(0,12),...baseItems.filter(i=>i.kind==='file').slice(0,15),...code,...commandItems];
  },[baseItems,loopState,content,query,parsed,composer.setExpanded]);
  const index = Math.min(selected, Math.max(0, items.length - 1));

  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setQuery(""); setSelected(0); setRecents(recentFiles(storageKey)); composing.current = false;
    const frame = requestAnimationFrame(() => input.current?.focus());
    return () => { cancelAnimationFrame(frame); if (previous?.isConnected) previous.focus(); };
  }, [open, storageKey]);
  useEffect(() => { setSelected(0); }, [query]);
  useEffect(() => { list.current?.querySelector(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" }); }, [index, open]);

  function activate(item: QuickItem) {
    onClose();
    if(item.run) {item.run();return;}
    const next = [item.rel, ...recentFiles(storageKey).filter(rel => rel !== item.rel)].slice(0, 10);
    try { localStorage.setItem(storageKey, JSON.stringify(next)); } catch { /* 存储不可用时仍可正常打开文件。 */ }
    setRecents(next);
    onOpenFile(item.rel, parsed.line ?? item.line);
  }

  if (!open) return null;
  return <div className="qo-backdrop" onMouseDown={e => { if (e.target === e.currentTarget) onClose(); }}>
    <section className="qo-dialog" role="dialog" aria-modal="true" aria-label="快速打开" onKeyDown={e => {
      if (e.nativeEvent.isComposing || composing.current) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); }
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setSelected(items.length ? (index + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length : 0); }
      else if (e.key === "Enter") { e.preventDefault(); if (items[index]) activate(items[index]); }
      else if (e.key === "Tab") { e.preventDefault(); input.current?.focus(); }
    }}>
      <input ref={input} className="qo-input" role="combobox" aria-label="统一搜索" aria-autocomplete="list" aria-expanded="true" aria-controls="qo-results" aria-activedescendant={items[index] ? `qo-item-${index}` : undefined} placeholder="搜索文件、函数、issue、代码内容，或输入 > 执行命令" value={query} onChange={e => setQuery(e.target.value)} onCompositionStart={() => { composing.current = true; }} onCompositionEnd={() => { composing.current = false; }} />
      <div className="qo-caption">{parsed.functionsOnly ? "函数" : parsed.query ? "文件与函数" : "最近打开"}{parsed.line !== undefined && ` · 跳到第 ${parsed.line} 行`}</div>
      <div className="v3-search-options"><span>代码内容</span>{([['caseSensitive','Aa','区分大小写'],['wholeWord','ab','全词匹配'],['regex','.*','正则表达式'],['includeExcluded','含第三方','也搜第三方目录']] as const).map(([key,label,title])=><button key={key} title={title} aria-label={title} aria-pressed={options[key]} onClick={()=>setOptions(o=>({...o,[key]:!o[key]}))}>{label}</button>)}</div>
      <div ref={list} id="qo-results" className="qo-results" role="listbox" aria-label="匹配结果">
        {searchError && <p role="alert">代码内容搜索失败：{searchError}</p>}
        {items.map((item, i) => <div key={item.key}>{(i===0 || items[i-1].kind!==item.kind) && <div className="qo-caption">{{fn:'函数',task:'Issue · PR',file:'文件',code:'代码内容',command:'命令'}[item.kind]}</div>}<div id={`qo-item-${i}`} data-index={i} role="option" aria-selected={index === i} className={`qo-item${index === i ? " qo-selected" : ""}`} onMouseMove={() => setSelected(i)} onMouseDown={e => e.preventDefault()} onClick={() => activate(item)} title={`${item.label}\n${item.detail}\n${item.summary}`}>
          <span className={`qo-icon qo-${item.kind}`} aria-hidden="true">{item.kind === "fn" ? MI.code : MI.spec}</span>
          <div className="qo-content"><div className="qo-row"><span className="qo-name"><Matched text={item.label} indices={item.indices} /></span><span className="qo-detail"><Matched text={item.detail} indices={item.detailIndices ?? []} /></span></div>{item.summary && <div className="qo-summary"><Matched text={item.summary} indices={item.summaryIndices ?? []} /></div>}</div>
          {item.kind === "fn" && item.id && !item.library && (onLocate ?? onOpenFn) && (
            <button type="button" className="qo-locate-btn" title="在画布中定位该函数" onMouseDown={e => e.preventDefault()} onClick={e => { e.stopPropagation(); onClose(); (onLocate ?? onOpenFn)!(item.id!); }}>画布</button>
          )}
        </div></div>)}
        {items.length === 0 && <p className="qo-empty">{query ? "没有匹配的文件或函数" : "尚无最近文件，输入名称开始查找"}</p>}
      </div>
      <div className="qo-footer">↑ ↓ 选择　Enter 打开　Esc 关闭</div>
    </section>
  </div>;
}
