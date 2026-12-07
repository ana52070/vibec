import { useEffect, useMemo, useRef, useState } from "react";
import { shortName, type ProjectView } from "./api";
import { MI } from './menuIcons';

export interface QuickOpenProps {
  open: boolean;
  onClose: () => void;
  files: string[];
  project: ProjectView;
  onOpenFile: (rel: string, line?: number) => void;
  onOpenFn: (id: string) => void;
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
  kind: "file" | "fn";
  key: string;
  rel: string;
  id?: string;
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
    items.push({ kind: "fn", key: `fn:${f.id}`, id: f.id, rel: f.file, line: f.line, label, detail: `${f.file}:${f.line}`, summary: f.annotation?.summary ?? "", indices, summaryIndices: summary?.indices ?? [], score: Math.max(name ? name.score + 110 : -Infinity, qual ? qual.score + 50 : -Infinity, summary ? summary.score - 30 : -Infinity) });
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

export function QuickOpen({ open, onClose, files, project, onOpenFile, onOpenFn }: QuickOpenProps) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [recents, setRecents] = useState<string[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const composing = useRef(false);
  const storageKey = `vibec.quickOpen.recent:${project.root}`;
  const parsed = useMemo(() => parseQuickQuery(query), [query]);
  const items = useMemo<QuickItem[]>(() => {
    if (parsed.query || parsed.functionsOnly) return rankQuickOpen(files, project, query);
    const available = new Set(files);
    return recents.filter(rel => available.has(rel)).map(rel => ({ kind: "file" as const, key: `file:${rel}`, rel, label: rel.slice(rel.lastIndexOf("/") + 1), detail: rel.slice(0, rel.lastIndexOf("/") + 1), summary: "", indices: [], score: 0 }));
  }, [files, project, query, parsed, recents]);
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
    if (item.kind === "fn" && parsed.line === undefined) onOpenFn(item.id!);
    else {
      const next = [item.rel, ...recentFiles(storageKey).filter(rel => rel !== item.rel)].slice(0, 10);
      try { localStorage.setItem(storageKey, JSON.stringify(next)); } catch { /* 存储不可用时仍可正常打开文件。 */ }
      setRecents(next);
      onOpenFile(item.rel, parsed.line ?? item.line);
    }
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
      <input ref={input} className="qo-input" role="combobox" aria-label="查找文件或函数" aria-autocomplete="list" aria-expanded="true" aria-controls="qo-results" aria-activedescendant={items[index] ? `qo-item-${index}` : undefined} placeholder="查找文件或函数，@ 只搜函数，:行号 跳转" value={query} onChange={e => setQuery(e.target.value)} onCompositionStart={() => { composing.current = true; }} onCompositionEnd={() => { composing.current = false; }} />
      <div className="qo-caption">{parsed.functionsOnly ? "函数" : parsed.query ? "文件与函数" : "最近打开"}{parsed.line !== undefined && ` · 跳到第 ${parsed.line} 行`}</div>
      <div ref={list} id="qo-results" className="qo-results" role="listbox" aria-label="匹配结果">
        {items.map((item, i) => <div key={item.key} id={`qo-item-${i}`} data-index={i} role="option" aria-selected={index === i} className={`qo-item${index === i ? " qo-selected" : ""}`} onMouseMove={() => setSelected(i)} onMouseDown={e => e.preventDefault()} onClick={() => activate(item)} title={`${item.label}\n${item.detail}\n${item.summary}`}>
          <span className={`qo-icon qo-${item.kind}`} aria-hidden="true">{item.kind === "fn" ? MI.code : MI.spec}</span>
          <div className="qo-content"><div className="qo-row"><span className="qo-name"><Matched text={item.label} indices={item.indices} /></span><span className="qo-detail"><Matched text={item.detail} indices={item.detailIndices ?? []} /></span></div>{item.summary && <div className="qo-summary"><Matched text={item.summary} indices={item.summaryIndices ?? []} /></div>}</div>
        </div>)}
        {items.length === 0 && <p className="qo-empty">{query ? "没有匹配的文件或函数" : "尚无最近文件，输入名称开始查找"}</p>}
      </div>
      <div className="qo-footer">↑ ↓ 选择　Enter 打开　Esc 关闭</div>
    </section>
  </div>;
}
