// 与 vibec-core 的 serde 结构一一对应
import {createLoopRequests} from './loop/loopRequests';
import { invoke } from "@tauri-apps/api/core";
import { isExcluded, SETTINGS_STORAGE_KEY } from './settingsModel';

export type Status = "fresh" | "stale" | "missing";
export type EdgeKind = "call" | "spawn" | "shared" | "flow";
export type FindingSeverity = "error" | "warn" | "info";

export interface Finding {
  rule: string;
  severity: FindingSeverity;
  function?: string;
  file: string;
  line: number;
  message: string;
  related?: string[];
}

export interface IndirectCall {
  text: string;
  line: number;
}

export interface Annotation {
  agent?: string | null;
  hash: string;
  summary: string;
  steps: string[];
  note?: string;
  choices?: string[];
  review?: string[];
  updated: number;
  /** 积木块标签：相对函数首行的行偏移 → 白话 */
  blocks?: Record<string, string>;
  /** 写说明时记录的依赖指纹（直接调用函数哈希与全局变量声明指纹） */
  deps?: Record<string, string>;
}

export interface Fn {
  library: boolean;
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
  externCalls?: string[];
  indirect?: IndirectCall[];
  status: Status;
  annotation: Annotation | null;
  suspect?: string[];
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

export interface ScopeRule { path: string; library: boolean; reason: string }
export function isLibrary(project: ProjectView, path: string): boolean {
  const rules = (project.scope?.rules ?? []).filter(r => path === r.path || path.startsWith(r.path + "/"));
  rules.sort((a, b) => Number(b.reason.startsWith("手动")) - Number(a.reason.startsWith("手动")) || b.path.length - a.path.length || Number(a.library) - Number(b.library));
  return rules[0]?.library ?? false;
}
export interface ProjectView {
  scope?: { rules: ScopeRule[] };
  root: string;
  files: string[];
  functions: Fn[];
  classes: ClassInfo[];
  globals: Global[];
  edges: GEdge[];
  flows: GEdge[];
  threadMap: ThreadMap;
  stats: { files: number; total: number; fresh: number; stale: number; missing: number };
  /** 打开时 .vibec/SKILL.md 的同步结果：created / updated / same */
  skill?: string;
  findings?: Finding[];
  layout: { views: Record<string, Record<string, [number, number]>> & { 'framework.v4'?: Record<string, import('./canvas/programPages').PageState>; 'framework.v4.hidden'?: Record<string, true> }; notes?: Record<string, string>; stickies?: Sticky[]; answers?: Record<string, Answer> };
}

export interface Answer {
  hash: string;
  question: string;
  choice: string;
  custom: boolean;
  ignored: boolean;
  at: number;
}

/** 画布上的自由便签（用户层，存在 .vibec/layout.json） */
export interface Sticky {
  id: string;
  x: number;
  y: number;
  text: string;
}

// ---------- git 审阅 ----------
export interface Commit {
  actor?: string;
  sha: string;
  short: string;
  subject: string;
  author: string;
  time: number;
  parents: string[];
  refs: string[];
}
export interface GitInfo {
  isRepo: boolean;
  branch: string | null;
  base: string | null;
  dirty: number;
  commits: Commit[];
  branches: string[];
  authors: string[];
  ahead: number;
}
export interface FileStatus { additions?: number | null; deletions?: number | null; path: string; status: string; originalPath: string | null }
export interface GitStatus { staged: FileStatus[]; unstaged: FileStatus[] }
export type ChangeKind = "added" | "modified" | "deleted";
export interface ChangedFn {
  id: string;
  file: string;
  qual: string;
  name: string;
  kind: ChangeKind;
  line: number | null;
  oldLine: number | null;
  old: string | null;
  new: string | null;
  hash: string;
  /** 改动的行，相对函数首行的偏移 */
  ranges: [number, number][];
}

export interface Changes {
  target: string;
  label: string;
  files: string[];
  functions: ChangedFn[];
}

export interface SymbolInfo { name: string; kind: string; detail: string; file: string; line: number }
export type Encoding = "utf-8" | "utf-8-bom" | "gbk";
export interface FileMeta { text: string; mtime: number; encoding: Encoding }
export interface LineChanges { added: [number, number][]; modified: [number, number][]; deleted: number[] }

export const inTauri = "__TAURI_INTERNALS__" in window;

export interface SearchQuery {
  query: string;
  caseSensitive?: boolean;
  wholeWord?: boolean;
  regex?: boolean;
  include?: string | null;
  maxResults?: number;
  includeExcluded?: boolean;
}
export interface Hit {
  line: number;
  col: number;
  len: number;
  text: string;
  /** 截取内容在原行中的字符偏移。 */
  textStart: number;
}
export interface FileHits { rel: string; hits: Hit[] }
export interface SearchResult { files: FileHits[]; total: number; truncated: boolean }

const getJson = async (u: string) => {
  const r = await fetch(u);
  if (!r.ok) throw new Error(await r.text());
  return r.json();
};

export interface AiConfig { baseUrl: string; model: string; hasKey: boolean }
export interface AiSave { baseUrl: string; model: string; key?: string | null }
const aiPost = async <T,>(op: string, data: object): Promise<T> => {
  const r = await fetch(`/__vibec/ai/${op}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
};

const gitPost = async <T,>(op: string, data: object): Promise<T> => {
  const r = await fetch(`/__vibec/git-${op}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
};

/** 浏览器预览模式（仅 vite dev）：通过中间件调用 CLI，见 vite.config.ts */
const fsRequest = async (op: string, data: object): Promise<void> => {
  const r = await fetch(`/__vibec/fs-${op}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data) });
  if (!r.ok) throw new Error(await r.text());
};
const loopPost = async <T,>(op: string, data: object): Promise<T> => {
  const r = await fetch(`/__vibec/loop/${op}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) });
  if (!r.ok) throw new Error(await r.text()); return r.json();
};
export type PrCanvasSide = 'before' | 'after';
export type PrCanvasSnapshot = { commit: string; project: ProjectView };

export type LayoutViewPayload = Record<string, [number, number]> | Record<string, import('./canvas/programPages').PageState> | Record<string, true>;

const web = {
  aiConfig: (): Promise<AiConfig> => getJson('/__vibec/ai/config'),
  aiSave: (config: AiSave): Promise<AiConfig> => aiPost('set', config),
  aiTest: async (): Promise<void> => { await aiPost('test', {}); },
  aiSlugs: (title: string, body: string): Promise<string[]> => aiPost('slug', { title, body }),
  loopState: (): Promise<LoopState> => getJson('/__vibec/loop/state'),
  loopInitPreview: (gitignoreText?: string): Promise<InitPreview> => loopPost('init-preview', { gitignoreText }),
  loopInitRepo: (gitignoreText: string, message: string, previewFingerprint: string): Promise<LoopState> => loopPost('init-repo', { gitignoreText, message, previewFingerprint }),
  loopAct: (action: LoopAction): Promise<LoopState> => loopPost('act', action),
  loopPrompt: (options: PromptOptions): Promise<string> => loopPost('prompt', { ...options, includeDrafts: options.includeDrafts ?? false }),
  loopCanvas: (prId: string, side: PrCanvasSide): Promise<PrCanvasSnapshot> => getJson(`/__vibec/loop/canvas?${new URLSearchParams({ prId, side })}`),
  loopCanvasBlocks: (prId: string, side: PrCanvasSide, fnId: string, commit: string): Promise<Block[]> => getJson(`/__vibec/loop/canvas-blocks?${new URLSearchParams({ prId, side, fnId, commit })}`),
  loopChanges: (prId: string): Promise<Changes> => getJson(`/__vibec/loop/changes?prId=${encodeURIComponent(prId)}`),
  loopFile: (prId: string, rel: string): Promise<PrFile> => getJson(`/__vibec/loop/file?prId=${encodeURIComponent(prId)}&rel=${encodeURIComponent(rel)}`),
  loopSaveImage: (issueId: number, name: string, dataBase64: string): Promise<string> => loopPost('save-image', { issueId, name, dataBase64 }),
  loopImage: (issueId: number, name: string): Promise<string> => getJson(`/__vibec/loop/image?issueId=${issueId}&name=${encodeURIComponent(name)}`),
  readProjectNotes: (): Promise<string> => getJson("/__vibec/project-notes"),
  writeProjectNotes: async (content: string): Promise<void> => { const r = await fetch("/__vibec/project-notes", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ content }) }); if (!r.ok) throw new Error(await r.text()); },
  gitFilePatch: (rel: string): Promise<string> => getJson(`/__vibec/git-file-patch?rel=${encodeURIComponent(rel)}`),
  gitStatus: (): Promise<GitStatus> => getJson("/__vibec/git-status"),
  gitStage: (paths: string[]) => gitPost<void>("stage", { paths }),
  gitUnstage: (paths: string[]) => gitPost<void>("unstage", { paths }),
  gitCommit: (message: string) => gitPost<string>("commit", { message }),
  setLibrary: (path: string, library: boolean) => fsRequest("set-library", { rel: path, library }),
  saveAnswers: async (answers: Record<string, Answer>) => {
    const r = await fetch("/__vibec/answers", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ answers }) });
    if (!r.ok) throw new Error(await r.text());
  },
  listDirs: (): Promise<string[]> => getJson("/__vibec/dirs"),
  createFile: (rel: string) => fsRequest("create-file", { rel }),
  createDir: (rel: string) => fsRequest("create-dir", { rel }),
  renamePath: (from: string, to: string) => fsRequest("rename", { from, to }),
  deletePath: (rel: string) => fsRequest("delete", { rel }),
  revealPath: (rel: string) => fsRequest("reveal", { rel }),
  getSettings: async (): Promise<unknown> => { try { return JSON.parse(localStorage.getItem(SETTINGS_STORAGE_KEY) ?? '{}'); } catch { return {}; } },
  saveSettings: async (value: unknown): Promise<void> => { localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(value)); },
  openSettings: async (): Promise<void> => { window.open('/?settings=1', 'settings', 'width=880,height=620'); },
  settingsInfo: async () => ({ version: '0.2.0（浏览器预览）', directory: '浏览器 localStorage' }),
  openSettingsDirectory: async (): Promise<void> => { throw new Error('浏览器预览的设置保存在 localStorage 中'); },
  listFiles: (): Promise<string[]> => getJson("/__vibec/files"),
  excludedDirs: (): Promise<string[]> => getJson("/__vibec/excluded"),
  searchText: async (q: SearchQuery): Promise<SearchResult> => {
    const params = new URLSearchParams({ q: q.query });
    if (q.caseSensitive) params.set("case", "1");
    if (q.wholeWord) params.set("word", "1");
    if (q.regex) params.set("regex", "1");
    if (q.include) params.set("include", q.include);
    if (q.includeExcluded) params.set("all", "1");
    if (q.maxResults !== undefined) params.set("max", String(q.maxResults));
    return getJson(`/__vibec/grep?${params}`) as Promise<SearchResult>;
  },
  readFileMeta: (rel: string, encoding?: Encoding): Promise<FileMeta> => getJson(`/__vibec/file-meta?rel=${encodeURIComponent(rel)}${encoding ? `&encoding=${encoding}` : ""}`),
  writeFile: async (rel: string, content: string, expectedMtime?: number, encoding?: Encoding): Promise<number> => {
    const r = await fetch("/__vibec/write", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ rel, content, expectedMtime, encoding }) });
    if (!r.ok) throw new Error(await r.text());
    return r.json();
  },
  complete: (prefix: string): Promise<SymbolInfo[]> => getJson(`/__vibec/symbols?prefix=${encodeURIComponent(prefix)}`),
  fileLineChanges: (rel: string): Promise<LineChanges> => getJson(`/__vibec/file-changes?rel=${encodeURIComponent(rel)}`),
  open: async (_path: string) => {
    const r = await fetch("/__vibec/view");
    if (!r.ok) throw new Error(await r.text());
    return (await r.json()) as ProjectView;
  },
  reload: () => web.open(""),
  readFile: async (rel: string) => {
    const r = await fetch(`/__vibec/file?rel=${encodeURIComponent(rel)}`);
    if (!r.ok) throw new Error(await r.text());
    return r.text();
  },
  blocks: async (id: string) => {
    const r = await fetch(`/__vibec/blocks?id=${encodeURIComponent(id)}`);
    if (!r.ok) throw new Error(await r.text());
    return (await r.json()) as Block[];
  },
  saveLayout: async (view: string, positions: LayoutViewPayload) => {
    const r = await fetch("/__vibec/layout", { method: "POST", body: JSON.stringify({ view, positions }) });
    if (!r.ok) throw new Error(await r.text());
  },
  saveNotes: async (notes: Record<string, string>, stickies: Sticky[]) => {
    await fetch("/__vibec/notes", { method: "POST", body: JSON.stringify({ notes, stickies }) });
  },
  gitInfo: async (ref?: string, author?: string): Promise<GitInfo> => (await getJson(`/__vibec/git-info?ref=${encodeURIComponent(ref ?? "")}&author=${encodeURIComponent(author ?? "")}`)) as GitInfo,
  gitChanges: async (target: string): Promise<Changes> => (await getJson(`/__vibec/git-changes?target=${encodeURIComponent(target)}`)) as Changes,
};

export const api = inTauri
  ? {
      loopState: () => invoke<LoopState>('loop_state'),
      aiConfig: () => invoke<AiConfig>('ai_config'),
      aiSave: (config: AiSave) => invoke<AiConfig>('ai_save', { config }),
      aiTest: () => invoke<void>('ai_test'),
      aiSlugs: (title: string, body: string) => invoke<string[]>('ai_slugs', { title, body }),
      loopInitPreview: (gitignoreText?: string) => invoke<InitPreview>('loop_init_preview', { gitignoreText: gitignoreText ?? null }),
      loopInitRepo: (gitignoreText: string, message: string, previewFingerprint: string) => invoke<LoopState>('loop_init_repo', { gitignoreText, message, previewFingerprint }),
      loopAct: (action: LoopAction) => invoke<LoopState>('loop_act', { action }),
      loopPrompt: (options: PromptOptions) => invoke<string>('loop_prompt', { issues: options.issues ?? [], comments: options.comments ?? [], extra: options.extra ?? '', annotate: options.annotate ?? null, includeDrafts: options.includeDrafts ?? false }),
      loopCanvas: (prId: string, side: PrCanvasSide) => invoke<PrCanvasSnapshot>('loop_canvas', { prId, side }),
      loopCanvasBlocks: (prId: string, side: PrCanvasSide, fnId: string, commit: string) => invoke<Block[]>('loop_canvas_blocks', { prId, side, fnId, commit }),
      loopChanges: (prId: string) => invoke<Changes>('loop_changes', { prId }),
      loopFile: (prId: string, rel: string) => invoke<PrFile>('loop_file', { prId, rel }),
      loopSaveImage: (issueId: number, name: string, dataBase64: string) => invoke<string>('loop_save_image', { issueId, name, dataBase64 }),
      loopImage: (issueId: number, name: string) => invoke<string>('loop_image', { issueId, name }),
      readProjectNotes: () => invoke<string>("read_project_notes"),
      writeProjectNotes: (content: string) => invoke<void>("write_project_notes", { content }),
      gitFilePatch: (rel: string) => invoke<string>("git_file_patch", { rel }),
      gitStatus: () => invoke<GitStatus>("git_status"),
      gitStage: (paths: string[]) => invoke<void>("git_stage", { paths }),
      gitUnstage: (paths: string[]) => invoke<void>("git_unstage", { paths }),
      gitCommit: (message: string) => invoke<string>("git_commit", { message }),
      saveAnswers: (answers: Record<string, Answer>) => invoke<void>("save_answers", { answers }),
      listDirs: () => invoke<string[]>("list_dirs"),
      setLibrary: (path: string, library: boolean) => invoke<void>("set_library", { path, library }),
      createFile: (rel: string) => invoke<void>("create_file", { rel }),
      createDir: (rel: string) => invoke<void>("create_dir", { rel }),
      renamePath: (from: string, to: string) => invoke<void>("rename_path", { from, to }),
      deletePath: (rel: string) => invoke<void>("delete_path", { rel }),
      revealPath: (rel: string) => invoke<void>("reveal_path", { rel }),
      getSettings: () => invoke<unknown>('get_settings'),
      saveSettings: (value: unknown) => invoke<void>('save_settings', { value }),
      openSettings: () => invoke<void>('open_settings'),
      settingsInfo: () => invoke<{ version: string; directory: string }>('settings_info'),
      openSettingsDirectory: () => invoke<void>('open_settings_directory'),
      listFiles: () => invoke<string[]>("list_files"),
      excludedDirs: () => invoke<string[]>("excluded_dirs"),
      searchText: (q: SearchQuery) => invoke<SearchResult>("search_text", { q }),
      open: (path: string) => invoke<ProjectView>("open_project", { path }),
      reload: () => invoke<ProjectView>("reload"),
      readFileMeta: (rel: string, encoding?: Encoding) => invoke<FileMeta>("read_file_meta", { rel, encoding: encoding ?? null }),
      writeFile: (rel: string, content: string, expectedMtime?: number, encoding?: Encoding) => invoke<number>("write_file", { rel, content, expectedMtime: expectedMtime ?? null, encoding: encoding ?? null }),
      complete: (prefix: string) => invoke<SymbolInfo[]>("complete", { prefix, limit: 100 }),
      fileLineChanges: (rel: string) => invoke<LineChanges>("file_line_changes", { rel }),
      readFile: (rel: string) => invoke<string>("read_file", { rel }),
      blocks: (id: string) => invoke<Block[]>("function_blocks", { id }),
      saveLayout: (view: string, positions: LayoutViewPayload) => invoke<void>("save_layout", { view, positions }),
      saveNotes: (notes: Record<string, string>, stickies: Sticky[]) => invoke<void>("save_notes", { notes, stickies }),
      gitInfo: (ref?: string, author?: string) => invoke<GitInfo>("git_info", { logRef: ref || null, author: author || null }),
      gitChanges: (target: string) => invoke<Changes>("git_changes", { target }),
    }
  : web;

// 串行化布局写入，避免不同模块并发 saveLayout 时发生写乱序。
let layoutSaveQueue: Promise<void> = Promise.resolve();
const rawSaveLayout = api.saveLayout;
api.saveLayout = (view, positions) => {
  const task = layoutSaveQueue.catch(() => {}).then(() => rawSaveLayout(view, positions));
  layoutSaveQueue = task.catch(() => {});
  return task;
};

// 外壳、任务页与草稿托盘共用请求队列；变更后不复用旧的状态读取。
const loopRequests=createLoopRequests<LoopState>();
const rawLoopState=api.loopState,rawLoopAct=api.loopAct,rawLoopPrompt=api.loopPrompt,rawLoopChanges=api.loopChanges,rawLoopFile=api.loopFile;
api.loopState=()=>loopRequests.read(rawLoopState);
api.loopAct=action=>loopRequests.mutate(()=>rawLoopAct(action));
api.loopPrompt=options=>loopRequests.run(()=>rawLoopPrompt(options));
api.loopChanges=id=>loopRequests.run(()=>rawLoopChanges(id));
api.loopFile=(id,rel)=>loopRequests.run(()=>rawLoopFile(id,rel));

// 统一过滤文件列表，资源管理器和快速打开共用；不影响底层文件读写。
const rawListFiles = api.listFiles;
api.listFiles = async () => {
  const [paths, value] = await Promise.all([rawListFiles(), api.getSettings()]);
  const exclude = (value as Record<string, unknown> | null)?.['files.exclude'];
  return typeof exclude === 'string' ? paths.filter(path => !isExcluded(path, exclude)) : paths;
};

// ---------- 启动器 ----------

export interface RecentItem {
  path: string;
  name: string;
  opened: number;
  exists: boolean;
  initialized: boolean;
}
export interface Brief {
  files: number;
  total: number;
  fresh: number;
  stale: number;
  missing: number;
  threads: number;
}
export interface ScanResult {
  path: string;
  initialized: boolean;
  dirs: { name: string; files: number; excluded: boolean; library?: boolean; reason?: string }[];
}
export interface Tools {
  cliOnPath: boolean;
  cliDir: string | null;
}

/** 启动器只在桌面版里有；浏览器预览时给一份示例数据，方便调样式 */
export const launcher = inTauri
  ? {
      recent: () => invoke<RecentItem[]>("recent_list"),
      remove: (path: string) => invoke<void>("recent_remove", { path }),
      brief: (path: string) => invoke<Brief>("project_brief", { path }),
      scan: (path: string) => invoke<ScanResult>("scan_dirs", { path }),
      init: (path: string, include: string[], library: string[], notLibrary: string[]) => invoke<void>("init_project", { path, include, library, notLibrary }),
      openWindow: (path: string) => invoke<void>("open_project_window", { path }),
      show: () => invoke<void>("open_launcher"),
      tools: () => invoke<Tools>("tools_status"),
      installCli: () => invoke<string>("install_cli"),
      reveal: (path: string) => invoke<void>("launcher_reveal", { path }),
    }
  : {
      recent: async (): Promise<RecentItem[]> => [
        { path: "D:/work/total_project", name: "total_project", opened: Date.now() / 1000 - 3600, exists: true, initialized: true },
        { path: "D:/work/lidar_scanner", name: "lidar_scanner", opened: Date.now() / 1000 - 86400 * 3, exists: true, initialized: true },
        { path: "D:/old/gone", name: "gone", opened: Date.now() / 1000 - 86400 * 40, exists: false, initialized: false },
      ],
      remove: async (_p: string) => {},
      brief: async (p: string): Promise<Brief> => (p.includes("total") ? { files: 19, total: 68, fresh: 14, stale: 0, missing: 54, threads: 5 } : { files: 96, total: 612, fresh: 10, stale: 2, missing: 600, threads: 28 }),
      scan: async (p: string): Promise<ScanResult> => ({ path: p, initialized: false, dirs: [{ name: ".", files: 3, excluded: false }, { name: "src", files: 80, excluded: false }, { name: "3rdpart", files: 412, excluded: false, library: true, reason: "第三方库目录" }, { name: "test", files: 6, excluded: false }] }),
      init: async (_p: string, _i: string[], _l: string[], _n: string[]) => {},
      openWindow: async (_p: string) => {},
      show: async () => {},
      tools: async (): Promise<Tools> => ({ cliOnPath: false, cliDir: "C:/Program Files/vibec", }),
      installCli: async () => "",
      reveal: async (path: string) => {
        const r = await fetch("/__vibec/launcher-reveal", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ path }) });
        if (!r.ok) throw new Error(await r.text());
      },
    };

/** 显示用短名：匿名线程 `<线程@251>` → `线程@251` */
export const shortName = (f: Fn) => (f.name.startsWith("<") ? f.name.slice(1, -1) : f.name + "()");

// 终端输出保持字节流，由 xterm 连续执行 UTF-8 解码。
export const terminalApi = {
  spawn: (cols: number, rows: number) => invoke<string>('term_spawn', { cols, rows }),
  write: (id: string, data: string) => invoke<void>('term_write', { id, data }),
  resize: (id: string, cols: number, rows: number) => invoke<void>('term_resize', { id, cols, rows }),
  kill: (id: string) => invoke<void>('term_kill', { id }),
};

// ---------- v0.2.0 协作循环：双端统一契约 ----------
export interface Draft { id:string; kind: 'modify'|'add'|'delete'|'move'|'new_fn'|'new_thread'|'new_var'|'del_var'|'add_call'|'free_card'|'free_link'; fnId?:string; stepKey?:string; before?:string; after?:string; index?:number; name?:string; meta?:Record<string,unknown>; text?:string; x?:number; y?:number; w?:number; h?:number; from?:string; to?:string; fromSide?:'top'|'right'|'bottom'|'left'; toSide?:'top'|'right'|'bottom'|'left' }
export interface Need {id:string;kind:Draft['kind'];fnId?:string;stepKey?:string;before?:string;after?:string;text:string;canvas?:Draft}
export interface Reconcile {items:{needId:string;status:'ok'|'claimed_unverified'|'missing'}[];extra:string[]}
export interface AnnotateTask {fnIds?:string[];allMissing?:boolean;stale?:boolean}
export interface LoopIssue {
  needs?: Need[];
  id: number; title: string; body: string;
  status: 'open' | 'in_progress' | 'awaiting_sync' | 'awaiting_uat' | 'closed' | 'cancelled';
  branch: string; base: string; created: number; finalSummary: string; finalSummaryAgent?: string | null;
  featHead?: string; forkCommit: string; acceptedCommit: string | null; needsSync: boolean; syncConflict: boolean; needsTutorial: boolean; mergedSha: string | null;
}
export interface PrSections { what: string; why: string; principle: string; impact: string; verify: string }
export interface CommentReply { agent?: string | null; text: string; at: number }
export interface PrComment {
  id: string; author: string; fnName: string | null; file: string | null; line: number | null;
  text: string; at: number; resolved: boolean; replies: CommentReply[];
}
export interface DiffHunk { header: string; lines: string[] }
export interface PrFileDiff { path: string; hunks: DiffHunk[] }
export interface SmallPr { agent?: string | null;
  fulfills?:string[]; reconcile?:Reconcile|null;
  id: string; issueId: number; branch: string; title: string; sections: PrSections;
  status: 'open' | 'changes_requested' | 'merged'; stackOn: string | null;
  created: number; mergedSha: string | null; comments: PrComment[]; diff: PrFileDiff[];
  checkFindings: number | null; checkDetails: string[]; head: string; baseCommit: string; blocked: boolean;
  uatImpact: 'none' | 'updated' | null; uatNote: string | null; touchedFunctions: string[];
}
export interface UatStep { agent?: string | null; do: string; expect: string; fail?: string; source: 'ai' | 'user' }
export interface UatStepResult { ok: boolean | null; note: string; images: string[] }
export interface UatReport { commit: string; verdict: 'pass' | 'fail'; submittedAt: number; tutorialHash: string; steps: UatStepResult[] }
export interface UatEntry { tutorialHash: string; issueId: number; tutorial: UatStep[]; report: UatReport | null; valid: boolean }
export interface GraphCommit { actor?: string; author?: string; sha: string; short: string; subject: string; parents: string[]; refs: string[]; time: number }
export interface GraphBranch { name: string; head: string; kind: 'main' | 'feat' | 'pr' | 'other'; issueId: number | null; prId: string | null }
export interface GraphData { commits: GraphCommit[]; branches: GraphBranch[] }
export interface LoopState {
  userName?: string;
  drafts?:Draft[];
  isRepo: boolean; currentBranch: string | null; mainHead: string | null;
  issues: LoopIssue[]; prs: SmallPr[]; uats: UatEntry[]; graph: GraphData;
  warnings: string[]; userSteps: UatStep[];
}
export interface InitPreview {
  fingerprint: string; warnings: string[];
  gitignore: string; appended: boolean; files: number; bytes: number;
  largest: { path: string; size: number }[];
}
export interface PrFile { file: string; old: string | null; new: string | null; baseCommit: string; head: string }
export interface PromptOptions { annotate?:AnnotateTask; issues?: number[]; comments?: string[]; extra?: string; includeDrafts?: boolean }
export interface PrReplyInput { agent?: string | null; commentId: string; text: string }
export interface CommentAnchor { file?: string; line?: number; fnName?: string }
export type LoopAction =
  | { type: 'create_issue'; title: string; body?: string; slug?: string; needs?:Need[] }
  | {type:'append_needs';issueId:number;needs:Need[];body?:string}
  | {type:'save_drafts';drafts:Draft[]}
  | { type: 'cancel_issue'; issueId: number }
  | { type: 'submit_pr'; agent?: string; fulfills?:string[]; issueId: number; branch: string; title: string; sections: PrSections; stackOn?: string; replies?: PrReplyInput[]; uat?: { impact: 'none' | 'updated'; note: string }; tutorial?: UatStep[]; summary?: string }
  | ({ type: 'add_comment' | 'request_changes'; prId: string; text: string; author?: string } & CommentAnchor)
  | { type: 'resolve_comment'; prId: string; commentId: string }
  | { type: 'merge_pr'; prId: string; expectedHead: string; reviewLayouts?: Record<string, import('./loop/reviewLayout').ReviewLayoutPatch> }
  | { type: 'merge_stack'; prId: string; expectedHeads: Record<string, string>; reviewLayouts?: Record<string, import('./loop/reviewLayout').ReviewLayoutPatch> }
  | { type: 'set_tutorial'; agent?: string; issueId: number; steps: UatStep[] }
  | { type: 'add_tutorial_step'; issueId: number; step: UatStep }
  | { type: 'submit_uat'; issueId: number; commit: string; tutorialHash: string; verdict: 'pass' | 'fail'; steps: UatStepResult[] }
  | { type: 'set_final_summary'; agent?: string; issueId: number; summary: string }
  | { type: 'sync_main' | 'merge_final'; issueId: number };
