import { MI } from "./menuIcons";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, reviewToken, inTauri, launcher, shortName, type Answer, type ChangedFn, type Changes, type Finding, type OwnershipStore, type ReviewInfo, type GitInfo, type GitStatus, type ProjectView, type SetOwnershipInput, type Sticky } from "./api";
import { pendingAnswers } from "./answers";
import { createAnswerSaver } from "./answerSaver";
import { OwnerRailIcon } from "./Ownership";
import OwnershipPanel from "./OwnershipPanel";
import { buildVerifyRequestSeed, effectiveLevel, summarizeOwnership } from "./ownershipModel";
import BlockView from "./BlockView";
import CodePane from "./CodePane";
import { ChecksPanel } from "./Findings";
import { buildFixRequestText, findingCounts, findingsForFunction, findingsForVar } from "./findingsModel";
import TerminalPanel from "./Terminal";
import NotesPanel, { useProjectNotes } from "./NotesPanel";
import EditorWorkspace from "./EditorWorkspace";
import EditorStatusBar from "./EditorStatusBar";
import { useEditorGroups } from "./useEditorGroups";
import { NavHistory, type Location as NavLocation } from "./navHistory";
import DiffView from "./DiffView";
import { CommitsPanel, WorktreePanel } from "./GitPanel";
import Inspector, { VarInspector } from "./Inspector";
import LaneCanvas from "./LaneCanvas";
import ReviewPanel from "./ReviewPanel";
import { buildLoopPrompt, copyLoopPrompt, copyPreparedPrompt, loopItems, type LoopInput } from './loopPrompt';
import RequestsPanel, { RequestEditor } from './RequestsPanel';
import { activeRequest, type Request, type RequestPatch } from './requests';
import Explorer from "./Explorer";
import { QuickOpen, useQuickOpenHotkey } from "./QuickOpen";
import { SearchPanel } from "./SearchPanel";
import { Resizer, useSidebarResize } from "./Resizer";
import TitleBar, { Icon } from "./TitleBar";
import ContextMenu, { type MenuState, type MenuItem } from "./ContextMenu";
import { buildIndex } from "./graph";
import { buildLanes } from "./lanes";
import { useSettings } from './settings';
import { isExcluded } from './settingsModel';
import FlowHome from "./FlowHome";

/** 工程窗口由启动器打开：index.html?root=<工程路径>；浏览器预览模式下由 VIBEC_ROOT 决定 */
const ROOT = new URLSearchParams(location.search).get("root") ?? (inTauri ? null : "web");

type Mode = { mode: "zones" } | { mode: "blocks"; id: string };
/** 右侧图标栏：检查 / 变更单 / 审阅 / 负责 / 笔记 / 详情 / 提交 / 未提交改动 */
type Rail = "checks" | "requests" | "review" | "owner" | "notes" | "info" | "commits" | "worktree";

export default function App() {
  const [flowOpen, setFlowOpen] = useState(() => new URLSearchParams(location.search).has("flow") || location.search.includes("flow=1") || location.hash.startsWith("#flow"));
  const flowInitial = useMemo(() => {
    const m = location.hash.match(/^#flow=(pr|final):(.+)$/);
    return m ? { kind: m[1] as "pr" | "final", id: decodeURIComponent(m[2]) } : undefined;
  }, []);
  const settings = useSettings();
  const resize = useSidebarResize();
  const [project, setProject] = useState<ProjectView | null>(null);
  const projectNotes = useProjectNotes(project?.root);
  const [attachNotes, setAttachNotes] = useState(() => localStorage.getItem('vibec.notes.attach') === 'true');
  const [terminalOpen, setTerminalOpen] = useState(() => localStorage.getItem('vibec.terminal.open') === 'true');
  useEffect(() => { localStorage.setItem('vibec.notes.attach', String(attachNotes)); }, [attachNotes]);
  useEffect(() => { localStorage.setItem('vibec.terminal.open', String(terminalOpen)); }, [terminalOpen]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.code === 'Backquote') { e.preventDefault(); e.stopPropagation(); setTerminalOpen(value => !value); }
    };
    window.addEventListener('keydown', key, true);
    return () => window.removeEventListener('keydown', key, true);
  }, []);
  const [projectMenu, setProjectMenu] = useState<MenuState | null>(null);
  const openProjectMenu = async (element: HTMLElement) => {
    const rect = element.getBoundingClientRect();
    const run = (task: Promise<void>) => { void task.catch(e => setError(String(e))); };
    const items: MenuItem[] = [{ label: "打开其他工程…", icon: MI.open, onClick: () => run(launcher.show()) }];
    try {
      const normalize = (path: string) => path.replace(/\\/g, '/').replace(/\/$/, '').toLowerCase();
      const recent = (await launcher.recent()).filter(item => normalize(item.path) !== normalize(project?.root ?? '')).slice(0, 8);
      if (recent.length) items.push("-", ...recent.map(item => ({ label: `最近工程 · ${item.name}`, icon: MI.recent, hint: item.path, disabled: !item.exists, onClick: () => run(launcher.openWindow(item.path)) })));
    } catch (e) { setError(String(e)); }
    if (project) items.push("-", { label: "在文件资源管理器中显示工程目录", icon: MI.reveal, onClick: () => run(api.revealPath("")) });
    setProjectMenu({ x: rect.left, y: rect.bottom + 4, items });
  };
  const [mode, setMode] = useState<Mode>({ mode: "zones" });
  const navigation = useRef(new NavHistory({ kind: "canvas", selected: null }));
  const [, updateNavigation] = useState(0);
  const restoring = useRef(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [focus, setFocus] = useState<{ file: string; from: number; to: number } | null>(null);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [requests, setRequests] = useState<Request[]>([]);
  const [requestEditor, setRequestEditor] = useState<Request | null>(null);
  const [excluded, setExcluded] = useState<string[]>([]);
  const [requestsCopied, setRequestsCopied] = useState(false);
  const requestQueue = useRef<Promise<void>>(Promise.resolve());
  const requestSequence = useRef(0);
  const patchRequests = (patches: RequestPatch[]): Promise<void> => {
    const sequence = ++requestSequence.current;
    const task = requestQueue.current.catch(() => {}).then(async () => {
      const items = await api.saveRequests(patches);
      if (sequence === requestSequence.current) setRequests(old => JSON.stringify(old) === JSON.stringify(items) ? old : items);
    });
    requestQueue.current = task;
    void task.catch(e => setError(String(e)));
    return task;
  };
  useEffect(() => {
    if (!project) return;
    let alive = true;
    const refresh = () => {
      const seq = requestSequence.current;
      requestQueue.current.catch(() => {}).then(() => api.requests()).then(items => {
        if (alive && seq === requestSequence.current) setRequests(old => JSON.stringify(old) === JSON.stringify(items) ? old : items);
      }).catch(e => { if (alive) setError(String(e)); });
    };
    refresh();
    const timer = window.setInterval(refresh, 2000);
    window.addEventListener('focus', refresh);
    return () => { alive = false; clearInterval(timer); window.removeEventListener('focus', refresh); };
  }, [project?.root]);
  const draftCount = requests.filter(r => r.status === 'draft').length;
  const editRequest = (seed: Partial<Request> & Pick<Request, 'kind'>) => {
    const f = project?.functions.find(f => f.id === seed.target);
    const existing = seed.id ? requests.find(r => r.id === seed.id) : seed.kind === 'spec' ? requests.find(r => r.kind === 'spec' && r.target === seed.target && activeRequest(r)) : undefined;
    const spec = { summary: f?.annotation?.summary ?? '', steps: f?.annotation?.steps ?? [] };
    setRequestEditor(existing ?? { id: crypto.randomUUID(), text: seed.kind === 'spec' ? '按新说明修改实现并更新注释' : '', status: 'draft', created: Math.floor(Date.now() / 1000), hash: f?.hash, ...(seed.kind === 'spec' ? { old: spec, new: spec } : {}), ...seed });
  };
  const [flash, setFlash] = useState<string | null>(null);
  const ix = useMemo(() => (project ? buildIndex(project) : null), [project]);
  const checkCounts = useMemo(() => findingCounts(project?.findings), [project?.findings]);
  const fixFinding = (f: Finding) => {
    const fallback = f.related?.find(id => ix?.byId.has(id)) ?? project?.functions.find(fn => !fn.library && fn.file === f.file)?.id ?? project?.functions.find(fn => !fn.library)?.id ?? null;
    const target = (f.function && ix?.byId.has(f.function) ? f.function : fallback);
    editRequest({ kind: "modify", target, file: f.file, line: [f.line, f.line], text: buildFixRequestText(f) });
  };
  const editorGroups = useEditorGroups();
  const { openFile } = editorGroups;
  const activeTab = editorGroups.currentTab?.rel ?? "canvas";
  const setActiveTab = (_key: string) => editorGroups.showCanvas();
  const [reveal, setReveal] = useState<{ rel: string; key: number }>();
  const locate = (id: string) => { setActiveTab("canvas"); setMode({ mode: "zones" }); setSelected(id); };
  const refreshExplorer = () => { api.reload().then(p => { setProject(p); if (p.ownership) { ownershipRef.current = p.ownership; setOwnership(p.ownership); } setVersion(v => v + 1); }).catch(e => setError(String(e))); };
  const pathMatches = (rel: string, prefix: string) => rel === prefix || rel.startsWith(prefix + "/");
  const explorerRenamed = (from: string, to: string) => {
    editorGroups.dispatch({ type: "rename", from, to }); refreshExplorer();
  };
  const explorerDeleted = (rel: string) => {
    editorGroups.dispatch({ type: "close", ids: editorGroups.state.tabs.filter(t => pathMatches(t.rel, rel)).map(t => t.id) }); refreshExplorer();
  };

  // 左栏：资源管理器 / 搜索；Ctrl+P 快速打开；Ctrl+Shift+F 全工程搜索
  const [leftTab, setLeftTab] = useState<"explorer" | "search">("explorer");
  const [searchKey, setSearchKey] = useState(0);
  const [quickOpen, setQuickOpen] = useState(false);
  const [files, setFiles] = useState<string[]>([]);
  useQuickOpenHotkey(setQuickOpen);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setLeftOpen(true);
        setLeftTab("search");
        setSearchKey((k) => k + 1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => {
    if (quickOpen) api.listFiles().then(setFiles, () => {});
  }, [quickOpen, settings['files.exclude']]);


  // 用户层：备注和便签（只由用户写，存在 .vibec/layout.json）
  const [notes, setNotes] = useState<Record<string, string>>({});
  const [ownership, setOwnership] = useState<OwnershipStore>({ version: 1, entries: {} });
  const ownershipRef = useRef(ownership);
  ownershipRef.current = ownership;
  const ownershipQueue = useRef<Promise<void>>(Promise.resolve());
  const saveOwnership = useCallback((input: SetOwnershipInput): Promise<void> => {
    const task = ownershipQueue.current.catch(() => {}).then(async () => {
      const store = await api.setOwnership(input);
      ownershipRef.current = store;
      setOwnership(store);
    });
    ownershipQueue.current = task;
    return task;
  }, []);
  const refreshOwnership = useCallback(() => {
    void ownershipQueue.current.catch(() => {}).then(() => api.ownership()).then(store => {
      ownershipRef.current = store;
      setOwnership(store);
    }).catch(() => {});
  }, []);
  const promoteOwnership = useCallback((c: ChangedFn) => {
    const fn = project?.functions.find(f => f.id === c.id);
    if (!fn || fn.library || fn.hash !== c.hash) return;
    if (effectiveLevel(ownershipRef.current.entries[fn.id], fn.hash) < 2) {
      void saveOwnership({ fnId: fn.id, level: 2, hash: fn.hash }).catch(e => setError(`负责状态联动失败：${String(e)}`));
    }
  }, [project, saveOwnership]);
  const ownerSummary = useMemo(() => (project ? summarizeOwnership(project, ownership.entries) : null), [project, ownership]);
  const [answers, setAnswers] = useState<Record<string, Answer>>({});
  const answersRef = useRef(answers);
  answersRef.current = answers;
  const saveAnswers = useMemo(() => createAnswerSaver(api.saveAnswers), []);
  const pending = useMemo(() => pendingAnswers(project?.functions ?? [], answers), [project, answers]);
  const setAnswer = (id: string, answer: Answer | null) => {
    const next = { ...answersRef.current };
    if (answer) next[id] = answer;
    else delete next[id];
    answersRef.current = next;
    setAnswers(next);
    setProject(p => p ? { ...p, layout: { ...p.layout, answers: next } } : p);
    saveAnswers(next).catch(e => setError(`回答保存失败：${String(e)}`));
  };
  const [stickies, setStickies] = useState<Sticky[]>([]);
  const saveNotes = (n: Record<string, string>, st: Sticky[]) => {
    setNotes(n);
    setStickies(st);
    api.saveNotes(n, st).catch((e) => setError(String(e)));
  };
  const setNote = (id: string, text: string) => {
    const n = { ...notes };
    if (text.trim()) n[id] = text.trim();
    else delete n[id];
    saveNotes(n, stickies);
  };

  // 面板
  const [leftOpen, setLeftOpen] = useState(() => window.innerWidth > 1100);
  const [rail, setRail] = useState<Rail>("info");
  const [rightOpen, setRightOpen] = useState(false);
  const [infoTab, setInfoTab] = useState<"info" | "diff">("info");

  // ---------- git ----------
  const [reviewInfo, setReviewInfo] = useState<ReviewInfo | null>(null);
  const [git, setGit] = useState<GitInfo | null>(null);
  const gitRef = useRef<GitInfo | null>(null);
  const [gitStatus, setGitStatus] = useState<GitStatus | null>(null);
  const [filter, setFilter] = useState({ ref: "", author: "" });
  const [cache, setCache] = useState<Record<string, Changes>>({});
  const cacheRef = useRef(cache);
  cacheRef.current = cache;
  const [locked, setLocked] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [reviewed, setReviewed] = useState<Record<string, string>>({});
  const pickedTarget = useRef<string | null>(null);
  const [picked, setPicked] = useState<ChangedFn | null>(null);
  const loading = useRef(new Set<string>());
  const analysisSequence = useRef<Record<string, number>>({});
  const refreshSequence = useRef(0);
  const filterRef = useRef(filter);
  filterRef.current = filter;

  const loadInfo = useCallback(() => {
    const f = filterRef.current;
    return api.gitInfo(f.ref, f.author);
  }, []);
  /** 取某个审阅范围的改动；提交是不变的，缓存一次就够；未提交 / 本分支要 force 重算 */
  const load = useCallback(async (t: string, force = false) => {
    if (!gitRef.current?.isRepo || (t === "branch" && !gitRef.current.base)) return;
    if (!force && (cacheRef.current[t] || loading.current.has(t))) return;
    const seq = (analysisSequence.current[t] ?? 0) + 1;
    analysisSequence.current[t] = seq;
    loading.current.add(t);
    try {
      const ch = await api.gitChanges(t);
      if (analysisSequence.current[t] !== seq) return;
      setCache(x => ({ ...x, [t]: ch }));
      if (pickedTarget.current === t) setPicked(p => p ? ch.functions.find(x => x.id === p.id) ?? null : p);
    } catch (e) {
      if (analysisSequence.current[t] === seq) setError(String(e));
    } finally {
      if (analysisSequence.current[t] === seq) loading.current.delete(t);
    }
  }, []);
  const refreshLive = useCallback(async () => {
    const seq = ++refreshSequence.current;
    try {
      const info = await loadInfo();
      if (refreshSequence.current !== seq) return;
      gitRef.current = info;
      setGit(info);
      if (!info.isRepo) { setGitStatus({ staged: [], unstaged: [] }); setCache({}); return; }
      const status = await api.gitStatus();
      if (refreshSequence.current !== seq) return;
      setGitStatus(status);
      setReviewInfo(await api.reviewInfo());
      await load("review", true);
      const worktree = load("worktree", true);
      if (info.base) await Promise.all([worktree, load("branch", true)]);
      else {
        setCache(c => { const next = { ...c }; delete next.branch; return next; });
        setLocked(t => t === "branch" ? null : t);
        setHover(t => t === "branch" ? null : t);
        await worktree;
      }
    } catch (e) { if (refreshSequence.current === seq) setError(String(e)); }
  }, [loadInfo, load]);

  const review = (c: ChangedFn, ok: boolean) => {
    const n = { ...reviewed };
    if (ok) n[c.id] = reviewToken(c);
    else delete n[c.id];
    setReviewed(n);
    api.saveReviewed(n).catch((e) => setError(String(e)));
  };

  const openPath = useCallback(
    async (path: string) => {
      setBusy(true);
      setError(null);
      try {
        const p = await api.open(path);
        setProject(p);
        const own = p.ownership ?? { version: 1, entries: {} };
        ownershipRef.current = own;
        setOwnership(own);
        setNotes(p.layout.notes ?? {});
        setAnswers(p.layout.answers ?? {});
        setStickies(p.layout.stickies ?? []);
        setReviewed(p.layout.reviewed ?? {});
        if (p.skill === "created" || p.skill === "updated") {
          setFlash(p.skill === "created" ? "已在 .vibec/SKILL.md 放好 AI 规则" : "已把 .vibec/SKILL.md 更新到最新版");
          window.setTimeout(() => setFlash(null), 4000);
        }
        void refreshLive();
        // 深链接：#fn=<函数 ID 或限定名> 直接打开函数逻辑
        const want = decodeURIComponent(location.hash.match(/^#fn=(.+)$/)?.[1] ?? "");
        const hit = want ? p.functions.find((f) => f.id === want || f.qual === want) : undefined;
        setMode(hit ? { mode: "blocks", id: hit.id } : { mode: "zones" });
        setSelected(hit?.id ?? null);
        navigation.current = new NavHistory(hit ? { kind: "blocks", id: hit.id } : { kind: "canvas", selected: null });
        updateNavigation(n => n + 1);
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [refreshLive],
  );

  useEffect(() => {
    if (ROOT) openPath(ROOT);
  }, [openPath]);

  // 文件变化 → 防抖重新解析，未提交的改动也重算
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!inTauri) return;
    const un = listen("vibec://changed", () => {
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(async () => {
        try {
          const p = await api.reload();
          if (p.ownership) { ownershipRef.current = p.ownership; setOwnership(p.ownership); }
          setProject((old) => {
            if (old) {
              const before = new Map(old.functions.map((f) => [f.id, f.status]));
              const changed = p.functions.filter((f) => before.get(f.id) !== f.status).length;
              setFlash(changed ? `已刷新 · ${changed} 个函数状态变化` : "已刷新");
              window.setTimeout(() => setFlash(null), 2500);
            }
            return p;
          });
          setVersion((v) => v + 1);
          refreshLive();
        } catch (e) {
          setError(String(e));
        }
      }, 400);
    });
    return () => {
      un.then((f) => f());
    };
  }, [refreshLive]);

  // 浏览器预览保存后也刷新工程，使画布说明状态与源码保持一致。
  useEffect(() => {
    if (inTauri) return;
    const saved = () => { api.reload().then(p => { setProject(p); if (p.ownership) { ownershipRef.current = p.ownership; setOwnership(p.ownership); } setVersion(v => v + 1); refreshLive(); }).catch(e => setError(String(e))); };
    const poll = window.setInterval(saved, 5000);
    window.addEventListener("vibec:editor-saved", saved);
    return () => { window.clearInterval(poll); window.removeEventListener("vibec:editor-saved", saved); };
  }, [refreshLive]);

  // harness 在外面提交了：回到窗口时刷新
  useEffect(() => {
    if (!project) return;
    const onFocus = () => { void refreshLive(); refreshOwnership(); };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [project, refreshLive, refreshOwnership]);

  useEffect(() => {
    if (project) void refreshLive();
  }, [filter, project, refreshLive]);

  // 函数被删了就退回画布
  useEffect(() => {
    if (!ix) return;
    if (mode.mode === "blocks" && !ix.byId.has(mode.id)) setMode({ mode: "zones" });
  }, [ix, mode]);

  const pick = () => (inTauri ? launcher.show().catch((e) => setError(String(e))) : openPath("web"));
  const loopInput: LoopInput | null = project ? { project, requests, answers: pending, notes: projectNotes.text, attachNotes, extra: settings['prompt.extra'], excluded } : null;
  const pendingCount = loopInput ? loopItems(loopInput).length : 0;
  const preparePrompt = async () => {
    await requestQueue.current;
    const current = await api.requests();
    setRequests(current);
    return buildLoopPrompt({ ...loopInput!, requests: current });
  };
  const copyPrompt = async (preview?: ReturnType<typeof buildLoopPrompt>) => {
    if (!loopInput) return;
    if (preview) await copyPreparedPrompt(preview, text => navigator.clipboard.writeText(text), patchRequests);
    else await copyLoopPrompt(requestQueue.current, api.requests, loopInput, text => navigator.clipboard.writeText(text), patchRequests);
    setRequestsCopied(true);
    window.setTimeout(() => setRequestsCopied(false), 2000);
  };

  const openBlocks = (id: string) => {
    setActiveTab("canvas");
    setMode({ mode: "blocks", id });
    setSelected(id);
    setFocus(null);
  };
  // 状态提交时统一记录，覆盖标签、侧栏、画布及现有文件跳转入口。
  const recordLocation = (loc: NavLocation) => {
    if (!restoring.current && navigation.current.push(loc)) updateNavigation(n => n + 1);
  };
  const currentEditor = editorGroups.currentTab;
  useLayoutEffect(() => {
    if (!project) return;
    recordLocation(currentEditor
      ? { kind: "editor", rel: currentEditor.rel, line: editorGroups.editors.current.get(currentEditor.id)?.getLine() ?? currentEditor.line ?? 1 }
      : mode.mode === "blocks" ? { kind: "blocks", id: mode.id } : { kind: "canvas", selected });
  }, [project?.root, currentEditor?.id, currentEditor?.rel, currentEditor?.jumpKey, mode, selected]);
  const travel = async (forward: boolean) => {
    if (restoring.current || editorGroups.closing) return;
    const h = navigation.current, origin = h.current;
    try {
      // 直接检查候选文件，避免把被资源管理器排除的文件误判为已删除。
      const invalid = new Set<NavLocation>();
      for (const loc of h.destinations(forward)) {
        if (loc.kind === "blocks" && !ix?.byId.has(loc.id)) { invalid.add(loc); continue; }
        if (loc.kind === "editor") {
          try { await api.readFileMeta(loc.rel); }
          catch { invalid.add(loc); continue; }
        }
        break;
      }
      if (navigation.current !== h || h.current !== origin) return;
      const valid = (loc: NavLocation) => !invalid.has(loc);
      const loc = forward ? h.forward(valid) : h.back(valid);
      updateNavigation(n => n + 1);
      if (!loc) return;
      restoring.current = true;
      setFocus(null);
      if (loc.kind === "editor") editorGroups.openFile(loc.rel, loc.line);
      else {
        editorGroups.showCanvas();
        setMode(loc.kind === "blocks" ? { mode: "blocks", id: loc.id } : { mode: "zones" });
        setSelected(loc.kind === "blocks" ? loc.id : loc.selected);
      }
    } catch (e) { setError(`导航失败：${String(e)}`); }
  };
  useLayoutEffect(() => { restoring.current = false; });
  const navigationActions = useRef(travel); navigationActions.current = travel;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || !["ArrowLeft", "ArrowRight"].includes(e.key)) return;
      e.preventDefault(); e.stopImmediatePropagation();
      void navigationActions.current(e.key === "ArrowRight");
    };
    let pressed: number | null = null;
    let released: number | null = null;
    const mouse = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      // 侧键不应先触发编辑组的 pointerdown 激活，导致后退目标被改变。
      if (e.type === "pointerdown") { e.stopImmediatePropagation(); return; }
      e.preventDefault(); e.stopImmediatePropagation();
      // 按下时导航，后续 mouseup/auxclick 仅拦截默认行为。
      if (e.type === "mousedown") { pressed = e.button; released = null; void navigationActions.current(e.button === 4); }
      else if (e.type === "mouseup") {
        if (pressed !== e.button) void navigationActions.current(e.button === 4);
        pressed = null; released = e.button;
      } else {
        if (pressed !== e.button && released !== e.button) void navigationActions.current(e.button === 4);
        pressed = null; released = null;
      }
    };
    window.addEventListener("keydown", key, true);
    for (const type of ["pointerdown", "mousedown", "mouseup", "auxclick"] as const) window.addEventListener(type, mouse, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      for (const type of ["pointerdown", "mousedown", "mouseup", "auxclick"] as const) window.removeEventListener(type, mouse, true);
    };
  }, []);

  // 右侧图标栏：再点一次当前图标 = 收起
  const openRail = (r: Rail) => {
    if (rail === r && rightOpen) return setRightOpen(false);
    setRail(r);
    setRightOpen(true);
    if (r === "worktree") {
      void refreshLive();
      setLocked("worktree");
    }
    if (r === "commits" || r === "review") void refreshLive();
    if (r === "owner") refreshOwnership();
  };
  const lock = (t: string | null) => {
    setLocked(t);
    setPicked(null);
    if (t) load(t);
  };

  // ---------- 高亮 ----------
  const reviewChanges = cache.review;
  const unreviewed = reviewChanges?.functions.filter(c => reviewed[c.id] !== reviewToken(c)).length ?? 0;
  // 悬停提交优先预览；其次审阅面板；再次锁定的提交；都没有时有未审改动就显示审阅高亮
  const active = hover ?? (rail === "review" && rightOpen ? "review" : locked ?? (unreviewed > 0 ? "review" : null));
  const changes = active ? cache[active] : undefined;
  const lanes = useMemo(() => (project && ix ? buildLanes(project, ix, new Set(), new Set()) : null), [project, ix]);
  const changedMap = useMemo(() => {
    if (!changes) return undefined;
    const m = new Map<string, { kind: ChangedFn["kind"]; reviewed: boolean }>();
    for (const c of changes.functions) if (ix?.byId.has(c.id)) m.set(c.id, { kind: c.kind, reviewed: reviewed[c.id] === reviewToken(c) });
    return m;
  }, [changes, reviewed, ix]);
  /** 函数逻辑视图里：这个函数改了哪几行（绝对行号） */
  const rangesOf = useCallback(
    (id: string): [number, number][] => {
      const c = changes?.functions.find((x) => x.id === id);
      const f = ix?.byId.get(id);
      return c && f ? c.ranges.map(([a, b]) => [f.line + a, f.line + b] as [number, number]) : [];
    },
    [changes, ix],
  );
  const groupOf = (c: ChangedFn) => {
    const li = lanes?.laneOf.get(c.id);
    if (li !== undefined && lanes) return lanes.lanes[li].root === lanes.boot ? "主线程" : lanes.lanes[li].title;
    return c.kind === "deleted" ? "已删除" : "不属于任何线程";
  };
  const pickChange = (c: ChangedFn) => {
    pickedTarget.current = rail === "review" ? "review" : hover ?? locked;
    setPicked(c);
    setActiveTab("canvas");
    setMode({ mode: "zones" });
    setSelected(ix?.byId.has(c.id) ? c.id : null);
    setRail("info");
    setInfoTab("diff");
    setRightOpen(true);
  };

  const s = project?.stats;
  const cur = mode.mode === "blocks" && ix ? ix.byId.get(mode.id) : undefined;
  const sel = selected && ix ? ix.byId.get(selected) : undefined;
  const selVar = selected && project && !sel ? selected : null;
  const focusId = cur?.id ?? sel?.id ?? null;
  const lockedChanges = locked ? cache[locked] : undefined;
  const diffFn = picked && (!focusId || picked.id === focusId) ? picked : focusId ? lockedChanges?.functions.find((c) => c.id === focusId) ?? null : null;
  const tab = infoTab === "diff" && diffFn ? "diff" : "info";
  const done = lockedChanges ? lockedChanges.functions.filter((c) => reviewed[c.id] === reviewToken(c)).length : 0;
  const name = project?.root.split(/[\\/]/).pop();
  const lockedLabel = locked === "worktree" ? "未提交的改动" : locked === "branch" ? "本分支全部改动" : lockedChanges?.label ?? "提交";
  const review_ = { reviewed, picked: diffFn?.id ?? null, groupOf, onPick: pickChange, onReview: review };

  const infoPane = () => {
    if (tab === "diff" && diffFn) return <DiffView key={diffFn.id + diffFn.hash} c={diffFn} />;
    if (mode.mode === "blocks" && cur)
      return (
        <div className="inspector">
          {focus && focus.file !== cur.file ? (
            <CodePane file={focus.file} from={focus.from} to={focus.to} focus={focus} version={version} onOpen={openFile} />
          ) : (
            <CodePane file={cur.file} from={cur.line} to={cur.endLine} focus={focus} version={version} onOpen={openFile} />
          )}
        </div>
      );
    if (sel && ix) return <Inspector findings={findingsForFunction(project?.findings, sel.id)} onFix={fixFinding} specRequest={requests.find(r => r.kind === 'spec' && r.target === sel.id && activeRequest(r))} onEditSpec={() => editRequest({ kind: 'spec', target: sel.id })} answer={answers[sel.id]} onAnswer={a => setAnswer(sel.id, a)} onOpenFile={openFile} key={sel.id} onClose={() => setSelected(null)} fn={sel} ix={ix} version={version} note={notes[sel.id] ?? ""} onNote={(t) => setNote(sel.id, t)} ownership={ownership.entries[sel.id]} onOwnership={saveOwnership} onSelect={setSelected} onFocus={openBlocks} />;
    if (selVar && project && ix) return <VarInspector findings={findingsForVar(project.findings, selVar)} onFix={fixFinding} onOpenFile={openFile} project={project} ix={ix} varKey={selVar} version={version} onClose={() => setSelected(null)} onSelect={setSelected} />;
    return <div className="empty-right">在画布上单击一张卡片，这里显示它的说明和源码。</div>;
  };

  const appendProjectNote = (text: string) => { projectNotes.append(text); setRail('notes'); setRightOpen(true); };
  const rightPane = () => {
    if (rail === 'checks' && project && ix) return <ChecksPanel findings={project.findings} ix={ix} onLocate={id => { locate(id); }} onLocateVar={varKey => { setActiveTab('canvas'); setMode({ mode: 'zones' }); setSelected(varKey); setRail('info'); setRightOpen(true); }} onOpenFile={openFile} onFix={fixFinding} />;
    if (rail === 'requests' && project) return <RequestsPanel requests={requests} project={project} copied={requestsCopied} input={loopInput!} onExcluded={setExcluded} onPrepare={preparePrompt} onCopy={copyPrompt} onSelect={id => { setActiveTab('canvas'); setMode({ mode: 'zones' }); setSelected(id); }} onEdit={editRequest} onPatch={patches => patchRequests(patches).catch(e => setError(String(e)))} />;
    if (rail === 'notes') return <NotesPanel notes={projectNotes} attach={attachNotes} onAttach={setAttachNotes} />;
    if (rail === "commits")
      return (
        <CommitsPanel
          info={git}
          logRef={filter.ref}
          author={filter.author}
          locked={locked}
          cache={cache}
          onFilter={(ref, author) => setFilter({ ref, author })}
          onLock={lock}
          onHover={setHover}
          onLoad={(t) => load(t)}
          onRefresh={refreshLive}
          {...review_}
        />
      );
    if (rail === "review") return <ReviewPanel isRepo={!!git?.isRepo} changes={reviewChanges} baseline={reviewInfo}
      annotationOf={id => project?.functions.find(f => f.id === id)?.annotation}
      onSelect={locate} onOpenCode={c => openFile(c.file, c.line ?? undefined)}
      onPromoteOwnership={promoteOwnership}
      onComplete={async () => {
        setReviewInfo(await api.reviewMark());
        setPicked(null);
        await refreshLive();
      }} {...review_} />;
    if (rail === "owner" && project) return <OwnershipPanel project={project} ownership={ownership} onLocate={locate} onInspect={id => { locate(id); setRail("info"); setInfoTab("info"); setRightOpen(true); }} onRequestVerify={fns => editRequest(buildVerifyRequestSeed(fns))} />;
    if (rail === "worktree") return <WorktreePanel info={git} status={gitStatus} changes={cache.worktree} onRefresh={refreshLive} onOpenFile={openFile} onCommitted={sha => { setPicked(null); setFlash(`已提交 ${sha.slice(0, 7)}`); window.setTimeout(() => setFlash(null), 4000); }} {...review_} />;
    return (
      <>
        {(diffFn || mode.mode === "blocks") && (
          <div className="ptabs">
            <button className={tab === "info" ? "on" : ""} onClick={() => setInfoTab("info")}>
              {mode.mode === "blocks" ? "源码" : "详情"}
            </button>
            {diffFn && (
              <button className={tab === "diff" ? "on" : ""} onClick={() => setInfoTab("diff")}>
                改动
              </button>
            )}
            {diffFn && (
              <label className="ptab-ok">
                <input type="checkbox" checked={reviewed[diffFn.id] === reviewToken(diffFn)} onChange={(e) => review(diffFn, e.target.checked)} /> 已审
              </label>
            )}
          </div>
        )}
        <div className="pane-right-in" key={tab + (diffFn?.id ?? focusId ?? selVar ?? "")}>
          {infoPane()}
        </div>
      </>
    );
  };

  return (
    <div className="app">
      <TitleBar
        right={
          <div className="tb-r">
            <button title="协作 V2 / Git 树" onClick={() => setFlowOpen(true)} style={{ fontSize: 12, padding: "3px 10px" }}>协作 V2 / Git 树</button>
            <button className="icon-btn" title="设置（Ctrl+,）" onClick={() => void api.openSettings()}>{Icon.settings}</button>
            <button className={`icon-btn ${rightOpen ? "on" : ""}`} title="右侧栏" onClick={() => setRightOpen((o) => !o)}>
              {Icon.right}
            </button>
          </div>
        }
      >
        <button className={`icon-btn ${leftOpen ? "on" : ""}`} title="左侧栏" onClick={() => setLeftOpen((o) => !o)}>
          {Icon.left}
        </button>
        <div className="crumbs">
          <button className="nav-history-btn" title="后退 (Alt+←)" aria-label="后退 (Alt+←)" disabled={!project || !navigation.current.canBack} onClick={() => void travel(false)}>←</button>
          <button className="nav-history-btn" title="前进 (Alt+→)" aria-label="前进 (Alt+→)" disabled={!project || !navigation.current.canForward} onClick={() => void travel(true)}>→</button>
          <button className="crumb-p et-project-menu" title={`${project?.root ?? 'vibec'} · 点击切换工程`} aria-haspopup="menu" aria-expanded={!!projectMenu} onClick={e => void openProjectMenu(e.currentTarget)}>
            {name ?? "vibec"}
          </button>
          {project && activeTab !== "canvas" && <span className="crumb on et-crumb-file" title={activeTab}>{activeTab}</span>}
          {project && activeTab === "canvas" && (
            <>
              <span className="sep">›</span>
              <button className={`crumb ${mode.mode === "zones" ? "on" : ""}`} onClick={() => { setMode({ mode: "zones" }); setFocus(null); }}>
                线程画布
              </button>
            </>
          )}
          {activeTab === "canvas" && cur && ix && (
            <>
              <span className="sep">›</span>
              <button className="crumb on">{shortName(cur)}</button>
            </>
          )}
          {locked && (
            <span className="crumb-review" title={lockedLabel}>
              <span onClick={() => openRail(locked === "worktree" ? "worktree" : "commits")}>
                高亮：{lockedLabel.length > 18 ? lockedLabel.slice(0, 18) + "…" : lockedLabel}
                {lockedChanges && ` · 已审 ${done}/${lockedChanges.functions.length}`}
              </span>
              <b onClick={() => lock(null)} title="清除高亮">
                ×
              </b>
            </span>
          )}
        </div>
      </TitleBar>
      {projectMenu && <ContextMenu {...projectMenu} onClose={() => setProjectMenu(null)} />}
      {flowOpen && <FlowHome initial={flowInitial} onClose={() => setFlowOpen(false)} onLocateFunction={(name) => {
        const hit = project?.functions.find(f => f.name === name) ?? project?.functions.find(f => name.includes(f.name));
        setFlowOpen(false);
        if (hit) locate(hit.id);
      }} />}

      {error && (
        <div className="error" onClick={() => setError(null)}>
          {error}
        </div>
      )}
      {project && project.stats.fresh + project.stats.stale === 0 && (
        <div className="banner">
          <b>这个工程还没有白话说明。</b>卡片上暂时只有函数名。把提示词发给 harness（Claude Code 等），AI 会按 vibec skill 补说明，写完这里会自动刷新。
        </div>
      )}

      {project && ix ? (
        <div style={resize.style} className={`body ${leftOpen ? "l-on" : "l-off"} ${rightOpen ? "r-on" : "r-off"} ${resize.className}`}>
          <section className="pane-left">
            <div className="ptabs">
              <button className={leftTab === "explorer" ? "on" : ""} onClick={() => setLeftTab("explorer")}>
                资源管理器
              </button>
              <button className={leftTab === "search" ? "on" : ""} onClick={() => (setLeftTab("search"), setSearchKey((k) => k + 1))} title="Ctrl+Shift+F">
                搜索
              </button>
            </div>
            <div className="left-body" style={{ display: leftTab === "explorer" ? undefined : "none" }}>
              <Explorer
                key={project.root + settings['files.exclude']}
                project={{ ...project, functions: project.functions.filter(f => !isExcluded(f.file, settings['files.exclude'])) }}
                version={version}
                reveal={reveal}
                currentFile={activeTab !== "canvas" ? activeTab : sel?.file ?? cur?.file ?? null}
                selectedFn={selected}
                onOpenFile={openFile}
                onLocate={locate}
                onRenamed={explorerRenamed}
                onBeforeRename={rel => { if (editorGroups.state.tabs.some(t => t.dirty && pathMatches(t.rel, rel))) throw new Error("请先保存该路径下已修改的文件，再重命名"); }}
                onBeforeDelete={rel => { if (editorGroups.state.tabs.some(t => t.dirty && pathMatches(t.rel, rel))) throw new Error("请先保存或关闭该路径下已修改的文件，再删除"); }}
                onDeleted={explorerDeleted}
                onRefresh={refreshExplorer}
                onOpenFn={(id) => (setActiveTab("canvas"), openBlocks(id))}
              />
            </div>
            <div className="left-body" style={{ display: leftTab === "search" ? undefined : "none" }}>
              <SearchPanel project={project} autoFocusKey={searchKey} onOpenFile={openFile} onOpenFn={(id) => (setActiveTab("canvas"), openBlocks(id))} />
            </div>
          </section>
          <Resizer {...resize.props("left")} />
          <section className="center">
            <EditorWorkspace groups={editorGroups} canvasLabel={cur ? `逻辑 · ${shortName(cur)}` : "画布"}
              editorProps={{ project, ix, version, onCursor: (rel, line) => {
                if (editorGroups.currentTab?.rel === rel) recordLocation({ kind: "editor", rel, line });
              }, onOpenFile: openFile, onOpenFn: openBlocks, onLocate: locate, onAddToNotes: appendProjectNote, onQuestion: editRequest }}
              ranges={rel => changes?.functions.filter(f => f.file === rel).flatMap(f => f.ranges.map(([a, b]) => [(ix.byId.get(f.id)?.line ?? f.line ?? 1) + a, (ix.byId.get(f.id)?.line ?? f.line ?? 1) + b] as [number, number])) ?? []}
              onReveal={rel => { setLeftOpen(true); setLeftTab("explorer"); setReveal(old => ({ rel, key: (old?.key ?? 0) + 1 })); }}>
            {mode.mode === "zones" ? (
              <LaneCanvas
                requests={requests}
                onEditRequest={editRequest}
                onPatchRequests={patches => { void patchRequests(patches).catch(e => setError(String(e))); }}
                project={project}
                ix={ix}
                selected={selected}
                notes={notes}
                answers={answers}
                stickies={stickies}
                ownership={ownership.entries}
                changed={changedMap}
                onStickies={(st) => saveNotes(notes, st)}
                onPaneClick={() => { if (rail === "info") setRightOpen(false); }}
                onSelect={(id) => {
                  setSelected(id);
                  setPicked(null);
                  if (id) (setRail("info"), setRightOpen(true));
                }}
                onOpen={openBlocks}
                onOpenFile={openFile}
              />
            ) : (
              cur && <BlockView answer={answers[cur.id]} onAnswer={a => setAnswer(cur.id, a)} onOpenFile={openFile} key={cur.id} fn={cur} ix={ix} version={version} note={notes[cur.id] ?? ""} onNote={(t) => setNote(cur.id, t)} onOpen={openBlocks} onHover={setFocus} changedLines={rangesOf} />
            )}
            </EditorWorkspace>
            <TerminalPanel open={terminalOpen} onClose={() => setTerminalOpen(false)} onAddToNotes={appendProjectNote} />
          </section>
          <Resizer {...resize.props("right")} />
          <section className="pane-right">
            <div className="pane-right-wrap" key={rail}>
              {rightPane()}
            </div>
          </section>
          <nav className="rail">
            <button className={`review-rail ${rail === "checks" && rightOpen ? "on" : ""}`} title={`代码检查 · ${checkCounts.total} 个问题`} aria-label="代码检查" onClick={() => openRail("checks")}>
              {Icon.checks}{checkCounts.total > 0 && <span className={`review-badge ${checkCounts.error > 0 ? "chk-rail-err" : "chk-rail-warn"}`}>{checkCounts.total}</span>}
            </button>
            <button className={`review-rail ${rail === "review" && rightOpen ? "on" : ""}`} title={`审阅 · ${unreviewed} 个未审`} aria-label="审阅" onClick={() => openRail("review")}>
              {Icon.review}{unreviewed > 0 && <span className="review-badge">{unreviewed}</span>}
            </button>
            <button className={`review-rail ${rail === "owner" && rightOpen ? "on" : ""}`} title={ownerSummary ? `负责清单 · 负责度 ${ownerSummary.score}%` : "负责清单"} aria-label="负责" onClick={() => openRail("owner")}>
              {OwnerRailIcon}{ownerSummary && ownerSummary.counts.stale > 0 && <span className="review-badge own-rail-badge">{ownerSummary.counts.stale}</span>}
            </button>
            <button className={`review-rail ${rail === 'requests' && rightOpen ? 'on' : ''}`} title="变更单" aria-label="变更单" onClick={() => openRail('requests')}>{Icon.request}{draftCount > 0 && <span className="review-badge request-badge">{draftCount}</span>}</button>
            <button className={rail === "notes" && rightOpen ? "on" : ""} title="笔记" onClick={() => openRail("notes")}>{Icon.pen}</button>
            <button className={rail === "info" && rightOpen ? "on" : ""} title="详情 / 源码" onClick={() => openRail("info")}>
              {Icon.doc}
            </button>
            <button className={rail === "commits" && rightOpen ? "on" : ""} title="提交" onClick={() => openRail("commits")}>
              {Icon.commit}
            </button>
            <button className={rail === "worktree" && rightOpen ? "on" : ""} title="未提交的改动" onClick={() => openRail("worktree")}>
              {Icon.diff}
              {git?.isRepo && git.dirty > 0 && <i className="rail-dot" />}
            </button>
          </nav>
        </div>
      ) : (
        <div className="welcome">
          <div className="big">vibec</div>
          <p>{busy ? "正在解析工程…" : "线程画布 ⇄ 函数逻辑 ⇄ 源码。"}</p>
          {!busy && <button onClick={pick}>打开工程</button>}
        </div>
      )}

      {project && requestEditor && <RequestEditor key={requestEditor.id} request={requestEditor} project={project} onClose={() => setRequestEditor(null)} onSave={r => {
        const patch: RequestPatch = { id: r.id };
        const original = requests.find(v => v.id === requestEditor.id) ? requestEditor : null;
        if (!original) return patchRequests([r]);
        for (const key of Object.keys(r) as (keyof Request)[]) {
          if (key !== 'id' && key !== 'status' && JSON.stringify(r[key]) !== JSON.stringify(original[key])) Object.assign(patch, { [key]: r[key] });
        }
        return Object.keys(patch).length > 1 ? patchRequests([{ ...patch, status: 'draft' }]) : Promise.resolve();
      }} />}
      {project && (
        <QuickOpen open={quickOpen} onClose={() => setQuickOpen(false)} files={files.filter(f => !isExcluded(f, settings['files.exclude']))} project={{ ...project, functions: project.functions.filter(f => !isExcluded(f.file, settings['files.exclude'])) }} onOpenFile={openFile} onOpenFn={(id) => (setActiveTab("canvas"), openBlocks(id))} />
      )}
      {project && s && (
        <footer className="statusbar">
          {git?.isRepo && (
            <span className="sb-i link" onClick={() => openRail("commits")} title="打开提交列表">
              {Icon.branch}
              {git.branch ?? "HEAD"}
              {git.dirty > 0 && <em>· {git.dirty} 个未提交</em>}
            </span>
          )}
          <span className="sb-i">{s.files} 文件</span>
          <span className="sb-i">{s.total} 函数</span>
          <span className="sb-i">
            <span className="sb-cov">
              <i style={{ width: `${(100 * s.fresh) / Math.max(1, s.total)}%` }} />
            </span>
            已说明 {s.fresh}
          </span>
          {s.stale > 0 && <span className="sb-i red">待重读 {s.stale}</span>}
          <button
            className={`sb-i link sb-checks ${checkCounts.error > 0 ? "red" : checkCounts.warn > 0 ? "warn" : ""}`}
            onClick={() => { setRail("checks"); setRightOpen(true); }}
            title={checkCounts.total > 0 ? `错误 ${checkCounts.error} / 警告 ${checkCounts.warn} / 提示 ${checkCounts.info}，点击查看检查列表` : "确定性代码检查无问题，点击查看"}
          >
            检查 {checkCounts.total} 个问题
          </button>
          {ownerSummary && (
            <button className={`sb-i link sb-owner ${ownerSummary.counts.stale > 0 ? "warn" : ""}`} onClick={() => openRail("owner")} title="打开函数负责清单">
              负责度 {ownerSummary.score}%{ownerSummary.counts.stale > 0 ? ` · ${ownerSummary.counts.stale} 失效` : ""}
            </button>
          )}
          <button className="sb-i link" onClick={() => { setRail('requests'); setRightOpen(true); }} title="打开变更单，选择本轮交给 AI 的内容">变更单 · 待发送 {pendingCount}</button>
          <button className="sb-term" aria-pressed={terminalOpen} title="切换终端（Ctrl+`）" onClick={() => setTerminalOpen(value => !value)}>终端</button>
          {flash && <span className="sb-i flash">{flash}</span>}
          {editorGroups.currentTab ? <EditorStatusBar groups={editorGroups} /> : <span className="sb-hint">{mode.mode === "zones" ? "单击看详情 · 双击看逻辑 · 拖动会记住位置" : "悬停看对应代码 · 点 ▸ 就地展开 · 双击函数名进入"}</span>}
        </footer>
      )}
    </div>
  );
}
