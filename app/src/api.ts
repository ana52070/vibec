// 与 vibec-core 的 serde 结构一一对应
import { invoke } from "@tauri-apps/api/core";

export type Status = "fresh" | "stale" | "missing";
export type EdgeKind = "call" | "spawn" | "shared" | "flow";

export interface Annotation {
  hash: string;
  summary: string;
  steps: string[];
  note?: string;
  updated: number;
  /** 积木块标签：相对函数首行的行偏移 → 白话 */
  blocks?: Record<string, string>;
}

export interface Fn {
  id: string;
  name: string;
  qual: string;
  class: string | null;
  file: string;
  module: string;
  line: number;
  endLine: number;
  signature: string;
  hash: string;
  isLoop: boolean;
  threadEntry: boolean;
  fields: string[];
  globals: string[];
  writes: string[];
  status: Status;
  annotation: Annotation | null;
}

export interface GEdge {
  from: string;
  to: string;
  kind: EdgeKind;
  label?: string;
  inferred: boolean;
}

export interface ClassInfo {
  name: string;
  file: string;
  line: number;
  fields: { name: string; ty: string; sync: boolean }[];
}

export interface Global {
  name: string;
  ty: string;
  file: string;
  line: number;
  isConst: boolean;
}

export type BlockKind = "stmt" | "call" | "if" | "loop" | "switch" | "return" | "jump";
export interface Block {
  kind: BlockKind;
  line: number;
  endLine: number;
  code: string;
  cond?: string;
  calls?: string[];
  merged?: number;
  branches?: { label: string; blocks: Block[] }[];
  body?: Block[];
}

export interface ThreadMap {
  roots: string[];
  spawners: string[];
  groups: Record<string, string[]>;
  sync: Record<string, string[]>;
  edges: GEdge[];
}

export interface ProjectView {
  root: string;
  files: string[];
  functions: Fn[];
  classes: ClassInfo[];
  globals: Global[];
  edges: GEdge[];
  flows: GEdge[];
  threadMap: ThreadMap;
  stats: { files: number; total: number; fresh: number; stale: number; missing: number };
  layout: { views: Record<string, Record<string, [number, number]>>; notes?: Record<string, string>; stickies?: Sticky[] };
}

/** 画布上的自由便签（用户层，存在 .vibec/layout.json） */
export interface Sticky {
  id: string;
  x: number;
  y: number;
  text: string;
}

export const inTauri = "__TAURI_INTERNALS__" in window;

/** 浏览器预览模式（仅 vite dev）：通过中间件调用 CLI，见 vite.config.ts */
const web = {
  open: async (_path: string) => {
    const r = await fetch("/__vibec/view");
    if (!r.ok) throw new Error(await r.text());
    return (await r.json()) as ProjectView;
  },
  reload: () => web.open(""),
  readFile: async (rel: string) => (await fetch(`/__vibec/file?rel=${encodeURIComponent(rel)}`)).text(),
  blocks: async (id: string) => {
    const r = await fetch(`/__vibec/blocks?id=${encodeURIComponent(id)}`);
    if (!r.ok) throw new Error(await r.text());
    return (await r.json()) as Block[];
  },
  saveLayout: async (view: string, positions: Record<string, [number, number]>) => {
    await fetch("/__vibec/layout", { method: "POST", body: JSON.stringify({ view, positions }) });
  },
  saveNotes: async (notes: Record<string, string>, stickies: Sticky[]) => {
    await fetch("/__vibec/notes", { method: "POST", body: JSON.stringify({ notes, stickies }) });
  },
};

export const api = inTauri
  ? {
      open: (path: string) => invoke<ProjectView>("open_project", { path }),
      reload: () => invoke<ProjectView>("reload"),
      readFile: (rel: string) => invoke<string>("read_file", { rel }),
      blocks: (id: string) => invoke<Block[]>("function_blocks", { id }),
      saveLayout: (view: string, positions: Record<string, [number, number]>) => invoke<void>("save_layout", { view, positions }),
      saveNotes: (notes: Record<string, string>, stickies: Sticky[]) => invoke<void>("save_notes", { notes, stickies }),
    }
  : web;

/** 显示用短名：匿名线程 `<线程@251>` → `线程@251` */
export const shortName = (f: Fn) => (f.name.startsWith("<") ? f.name.slice(1, -1) : f.name + "()");
