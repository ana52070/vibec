import Composer from "./composer/Composer";
import { useComposer } from './composer/ComposerContext';
import { setPendingRoute } from './loop/pendingRoute';
import type { LoopRoute } from './loop/route';
import { inboxGroups, sidebarSections } from './loop/pageModel';
import StatusBadge, { issueBadge, prBadge } from "./ui/StatusBadge";
import NavIcon from "./ui/Icon";
import "./workbench.css";
import { MI } from "./menuIcons";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, inTauri, launcher, shortName, type ChangedFn, type Changes, type GitInfo, type GitStatus, type LoopState, type ProjectView, type Sticky } from "./api";
import { ChecksPanel } from "./Findings";
import { findingCounts, findingsForFunction, findingsForVar } from "./findingsModel";
import TerminalPanel from "./Terminal";
import NotesPanel, { useProjectNotes } from "./NotesPanel";
import EditorWorkspace from "./EditorWorkspace";
import LoopHome from "./loop/LoopHome";
import EditorStatusBar from "./EditorStatusBar";
import { useEditorGroups } from "./useEditorGroups";
import { NavHistory, type Location as NavLocation } from "./navHistory";
import DiffView from "./DiffView";
import { WorktreePanel } from "./GitPanel";
import Inspector, { FileInspector, VarInspector } from "./Inspector";
import { type FrameworkSelection } from "./canvas/Framework";
import FrameworkInspector from "./canvas/FrameworkInspector";
import CanvasSidebar from "./canvas/CanvasSidebar";
import CanvasEditor, { type CanvasDraftBridge } from './canvas/CanvasEditor';
import HiddenCardsPanel from './canvas/HiddenCardsPanel';
import { HIDDEN_FUNCTIONS_VIEW, hideFunctionId, listHiddenFunctions, readHiddenIds, restoreFunctionId, writeHiddenIds } from './canvas/hiddenCards';
import type { FrameworkFilter } from "./canvas/frameworkModel";
import { pageForFunction, programPages } from "./canvas/programPages";
import Explorer from "./Explorer";
import { QuickOpen, useQuickOpenHotkey } from "./QuickOpen";
import { Resizer, useSidebarResize } from "./Resizer";
import TitleBar, { Icon } from "./TitleBar";
import ContextMenu, { type MenuState, type MenuItem } from "./ContextMenu";
import { buildIndex } from "./graph";
import { buildLanes } from "./lanes";
import { useSettings } from './settings';
import { isExcluded } from './settingsModel';

/** 工程窗口由启动器打开：index.html?root=<工程路径>；浏览器预览模式下由 VIBEC_ROOT 决定 */
const ROOT = new URLSearchParams(location.search).get("root") ?? (inTauri ? null : "web");

/** 画布与文件的检查器分节。 */
type Rail = "checks" | "notes" | "info" | "hidden";

export default function App() {
  const settings = useSettings();
  const composer = useComposer();
  const resize = useSidebarResize();
  const [project, setProject] = useState<ProjectView | null>(null);
  const projectNotes = useProjectNotes(project?.root);
  const [loopState, setLoopState] = useState<LoopState | null>(null);
  const [loopError, setLoopError] = useState<string | null>(null);
  const pendingTasks = loopState ? inboxGroups(loopState).reduce((count, group) => count + group.items.length, 0) : 0;

  useEffect(() => {
    if (!project) return;
    let disposed = false, loading = false;
    const refresh = async () => {
      if (loading || document.hidden) return;
      loading = true;
      try {
        const state = await api.loopState();
        if (!disposed) { setLoopState(state); setLoopError(null); }
      } catch (e) { if (!disposed) { setLoopState(null); setLoopError(String(e)); } }
      finally { loading = false; }
    };
    void refresh();
    const timer = window.setInterval(refresh, 4000);
    window.addEventListener('focus', refresh);
    window.addEventListener('visibilitychange', refresh);
    window.addEventListener('vibec:git-initialized', refresh);
    return () => {
      disposed = true;
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
      window.removeEventListener('visibilitychange', refresh);
      window.removeEventListener('vibec:git-initialized', refresh);
    };
  }, [project?.root]);

  const [terminalOpen, setTerminalOpen] = useState(() => localStorage.getItem('vibec.terminal.open') === 'true');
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

  const navigation = useRef(new NavHistory({ kind: "canvas", selected: null }));
  const taskRoute = useRef<LoopRoute>({ page: 'home' });
  const [, updateNavigation] = useState(0);
  const restoring = useRef(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [canvasProject, setCanvasProject] = useState<ProjectView | null>(null);
  const [canvasSelection, setCanvasSelection] = useState<FrameworkSelection | null>(null);
  const [canvasThreads, setCanvasThreads] = useState<string[]>([]);
  const [canvasOnly, setCanvasOnly] = useState<FrameworkFilter["only"]>("all");
  const [canvasPageKey, setCanvasPageKey] = useState<string | null>(null);
  const [canvasTools, setCanvasTools] = useState<string[]>([]);
  const [hiddenIds, setHiddenIds] = useState<Set<string>>(() => new Set());
  const hiddenIdsRef = useRef(hiddenIds);
  const toggleCanvasTool = useRef<((id: string) => void) | null>(null);
  const [canvasDrafts, setCanvasDrafts] = useState<CanvasDraftBridge | null>(null);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [flash, setFlash] = useState<string | null>(null);

  // 文件模式光标联动与右侧检查器状态
  const [cursorPos, setCursorPos] = useState<{ rel: string; line: number } | null>(null);
  const [inspectedFileFn, setInspectedFileFn] = useState<string | null>(null);
  const [selectedFileVar, setSelectedFileVar] = useState<string | null>(null);
  const [editorHoverRange, setEditorHoverRange] = useState<{ file: string; from: number; to: number } | null>(null);
  const [checksModalOpen, setChecksModalOpen] = useState(false);

  const ix = useMemo(() => (project ? buildIndex(project) : null), [project]);
  const canvasPages = useMemo(() => (project ? programPages(project) : []), [project]);
  const activeCanvasPage = useMemo(() => canvasPages.find(pg => pg.key === canvasPageKey) ?? canvasPages[0] ?? null, [canvasPages, canvasPageKey]);
  const checkCounts = useMemo(() => findingCounts(project?.findings), [project?.findings]);
  const editorGroups = useEditorGroups();
  const { openFile } = editorGroups;

  const openAndSyncFile = useCallback((rel: string, line?: number) => {
    setCursorPos(line != null ? { rel, line } : null);
    setInspectedFileFn(null);
    setSelectedFileVar(null);
    setEditorHoverRange(null);
    openFile(rel, line);
  }, [openFile]);

  const showTimedFlash = useCallback((text: string, ms = 2500) => {
    setFlash(text);
    window.setTimeout(() => setFlash(null), ms);
  }, []);

  useEffect(() => {
    const openLoop = () => { setLeftTab(null); editorGroups.dispatch({ type: "activate", group: 0, id: "loop" }); };
    const openPr = (e: Event) => {
      const prId = String((e as CustomEvent).detail ?? '');
      if (!prId) return;
      setPendingRoute({ page: 'pr', prId });
      openLoop();
    };
    window.addEventListener("vibec:new-issue", openLoop);
    window.addEventListener("vibec:open-loop", openLoop);
    window.addEventListener("vibec:open-pr", openPr);
    return () => {
      window.removeEventListener("vibec:new-issue", openLoop);
      window.removeEventListener("vibec:open-loop", openLoop);
      window.removeEventListener("vibec:open-pr", openPr);
    };
  }, [editorGroups.dispatch]);

  useEffect(() => {
    const show = () => { setLeftTab(null); editorGroups.showCanvas(); };
    window.addEventListener('vibec:show-canvas', show);
    return () => window.removeEventListener('vibec:show-canvas', show);
  }, [editorGroups.dispatch]);

  const activeTab = editorGroups.currentTab?.rel ?? editorGroups.state.active[editorGroups.state.current] ?? "loop";

  useEffect(() => {
    if (composer.expanded) {
      setLeftTab(null);
      editorGroups.activate(0, 'ai');
      composer.setExpanded(false);
    }
  }, [composer.expanded, composer.setExpanded, editorGroups.dispatch]);

  useEffect(() => {
    if (!checksModalOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setChecksModalOpen(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [checksModalOpen]);

  const setActiveTab = (_key: string) => {
    setLeftTab(null);
    editorGroups.showCanvas();
  };

  const [reveal, setReveal] = useState<{ rel: string; key: number }>();
  const selectCanvasFunction = (id: string) => {
    setSelected(id);
    setCanvasSelection({ kind: 'function', fnId: id });
    const pg = pageForFunction(canvasPages, id);
    if (pg) setCanvasPageKey(pg.key);
    setRail("info");
    setRightOpen(true);
  };

  const locate = (id: string) => {
    setActiveTab("canvas");
    setCanvasThreads([]);
    setCanvasOnly("all");
    selectCanvasFunction(id);
  };

  const persistHiddenIds = useCallback((next: Set<string>) => {
    hiddenIdsRef.current = next;
    setHiddenIds(next);
    void api.saveLayout(HIDDEN_FUNCTIONS_VIEW, writeHiddenIds(next)).catch(e => setError(String(e)));
  }, []);

  const hideCanvasFunction = useCallback((fnId: string) => {
    const current = hiddenIdsRef.current;
    if (!current.has(fnId)) persistHiddenIds(hideFunctionId(current, fnId));
    if (selected === fnId || (canvasSelection && canvasSelection.kind !== 'variable' && canvasSelection.fnId === fnId)) {
      setSelected(null);
      setCanvasSelection(null);
      setPicked(null);
    }
    setRail('hidden');
    setRightOpen(true);
  }, [persistHiddenIds, selected, canvasSelection]);

  const restoreCanvasFunction = useCallback((fnId: string) => {
    const current = hiddenIdsRef.current;
    if (current.has(fnId)) persistHiddenIds(restoreFunctionId(current, fnId));
  }, [persistHiddenIds]);

  const restoreAllCanvasFunctions = useCallback(() => {
    if (hiddenIdsRef.current.size) persistHiddenIds(new Set<string>());
  }, [persistHiddenIds]);

  const hiddenFunctionItems = useMemo(
    () =>
      project
        ? listHiddenFunctions(
            canvasProject?.root === project.root ? canvasProject.functions : project.functions,
            hiddenIds,
            activeCanvasPage?.ids,
          )
        : [],
    [project, canvasProject, hiddenIds, activeCanvasPage],
  );

  const locateCanvasVariable = (key: string) => {
    setActiveTab('canvas');
    setSelected(key);
    setCanvasSelection(key.startsWith('g:') ? { kind: 'variable', name: key.slice(2) } : null);
    setRail('info');
    setRightOpen(true);
  };

  const refreshExplorer = () => {
    api.reload().then(p => { setProject(p); setVersion(v => v + 1); }).catch(e => setError(String(e)));
  };
  const pathMatches = (rel: string, prefix: string) => rel === prefix || rel.startsWith(prefix + "/");
  const explorerRenamed = (from: string, to: string) => {
    editorGroups.dispatch({ type: "rename", from, to });
    refreshExplorer();
  };
  const explorerDeleted = (rel: string) => {
    editorGroups.dispatch({ type: "close", ids: editorGroups.state.tabs.filter(t => pathMatches(t.rel, rel)).map(t => t.id) });
    refreshExplorer();
  };

  // 侧栏按当前入口显示上下文；两个搜索快捷键均打开统一搜索。
  const [leftTab, setLeftTab] = useState<"explorer" | null>(null);
  useEffect(() => {
    if (activeTab !== 'loop' && activeTab !== 'canvas' && activeTab !== 'ai') setLeftTab('explorer');
  }, [activeTab]);

  const [quickOpen, setQuickOpen] = useState(false);
  const [files, setFiles] = useState<string[]>([]);
  useQuickOpenHotkey(setQuickOpen);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); setQuickOpen(true); }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setLeftOpen(true);
        setQuickOpen(true);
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

  // 面板与可关闭冷启动提示
  const [leftOpen, setLeftOpen] = useState(() => localStorage.getItem("vibec.sidebar.open") !== "false");
  useEffect(() => { localStorage.setItem("vibec.sidebar.open", String(leftOpen)); }, [leftOpen]);
  const [loopRightOpen, setLoopRightOpen] = useState(() => localStorage.getItem("vibec.loopRight.open") !== "false");
  useEffect(() => { localStorage.setItem("vibec.loopRight.open", String(loopRightOpen)); }, [loopRightOpen]);
  const [rail, setRail] = useState<Rail>("info");
  const [rightOpen, setRightOpen] = useState(false);
  const [infoTab, setInfoTab] = useState<"info" | "diff">("info");

  const bannerStorageKey = project ? `vibec.banner.dismissed:${project.root}` : "";
  const [bannerDismissed, setBannerDismissed] = useState(false);
  useEffect(() => {
    if (!bannerStorageKey) { setBannerDismissed(false); return; }
    try { setBannerDismissed(localStorage.getItem(bannerStorageKey) === "1"); }
    catch { setBannerDismissed(false); }
  }, [bannerStorageKey]);
  const dismissBanner = () => {
    setBannerDismissed(true);
    if (bannerStorageKey) {
      try { localStorage.setItem(bannerStorageKey, "1"); } catch { /* 忽略 */ }
    }
  };

  // ---------- git ----------
  const [git, setGit] = useState<GitInfo | null>(null);
  const gitRef = useRef<GitInfo | null>(null);
  const [gitStatus, setGitStatus] = useState<GitStatus | null>(null);
  const [filter, setFilter] = useState({ ref: "", author: "" });
  const [cache, setCache] = useState<Record<string, Changes>>({});
  const cacheRef = useRef(cache);
  cacheRef.current = cache;
  const [locked, setLocked] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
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

  const openPath = useCallback(
    async (path: string) => {
      setBusy(true);
      setError(null);
      try {
        const p = await api.open(path);
        setProject(p);
        hiddenIdsRef.current = readHiddenIds(p.layout);
        setHiddenIds(hiddenIdsRef.current);
        setNotes(p.layout.notes ?? {});
        setStickies(p.layout.stickies ?? []);
        if (p.skill === "created" || p.skill === "updated") {
          setFlash(p.skill === "created" ? "已放好 AI 规则（SKILL.md）" : "已把 AI 规则（SKILL.md）更新到最新版");
          window.setTimeout(() => setFlash(null), 4000);
        }
        void refreshLive();
        // 深链接：#fn=<函数 ID 或限定名> 直接在画布定位并选中该函数
        const want = decodeURIComponent(location.hash.match(/^#fn=(.+)$/)?.[1] ?? "");
        const hit = want ? p.functions.find((f) => f.id === want || f.qual === want) : undefined;
        if (hit) {
          const pages = programPages(p);
          const pg = pageForFunction(pages, hit.id);
          editorGroups.showCanvas();
          setSelected(hit.id);
          setCanvasSelection({ kind: 'function', fnId: hit.id });
          setCanvasPageKey(pg?.key ?? null);
          setCanvasThreads([]);
          setRail("info");
          setRightOpen(true);
          navigation.current = new NavHistory({ kind: "canvas", selected: hit.id });
        } else {
          setSelected(null);
          setCanvasSelection(null);
          setCanvasPageKey(null);
          setCanvasThreads([]);
          navigation.current = new NavHistory({ kind: "canvas", selected: null });
        }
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

  useEffect(() => {
    const initialized = () => { void refreshLive(); };
    window.addEventListener("vibec:git-initialized", initialized);
    return () => window.removeEventListener("vibec:git-initialized", initialized);
  }, [refreshLive]);

  useEffect(() => {
    if (inTauri) return;
    const saved = () => { api.reload().then(p => { setProject(p); setVersion(v => v + 1); refreshLive(); }).catch(e => setError(String(e))); };
    const poll = window.setInterval(saved, 5000);
    window.addEventListener("vibec:editor-saved", saved);
    return () => { window.clearInterval(poll); window.removeEventListener("vibec:editor-saved", saved); };
  }, [refreshLive]);

  useEffect(() => {
    if (!project) return;
    const onFocus = () => { void refreshLive(); };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [project, refreshLive]);

  useEffect(() => {
    if (project) void refreshLive();
  }, [filter, project, refreshLive]);

  const pick = () => (inTauri ? launcher.show().catch((e) => setError(String(e))) : openPath("web"));

  // 状态提交时统一记录，覆盖标签、侧栏、画布及现有文件跳转入口。
  const recordLocation = (loc: NavLocation) => {
    if (!restoring.current && navigation.current.push(loc)) updateNavigation(n => n + 1);
  };
  const currentEditor = editorGroups.currentTab;
  useEffect(() => {
    const changed = (e: Event) => {
      taskRoute.current = (e as CustomEvent<LoopRoute>).detail;
      if (!restoring.current && navigation.current.push({ kind: 'loop', route: taskRoute.current })) updateNavigation(n => n + 1);
    };
    window.addEventListener('vibec:task-location', changed);
    return () => window.removeEventListener('vibec:task-location', changed);
  }, []);
  useLayoutEffect(() => {
    if (!project || activeTab === 'ai') return;
    recordLocation(
      activeTab === 'loop'
        ? { kind: 'loop', route: taskRoute.current }
        : currentEditor
          ? { kind: "editor", rel: currentEditor.rel, line: editorGroups.editors.current.get(currentEditor.id)?.getLine() ?? currentEditor.line ?? 1 }
          : { kind: "canvas", selected },
    );
  }, [project?.root, activeTab, currentEditor?.id, currentEditor?.rel, currentEditor?.jumpKey, selected]);

  const travel = async (forward: boolean) => {
    if (restoring.current || editorGroups.closing) return;
    const h = navigation.current, origin = h.current;
    try {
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
      if (loc.kind === "editor") openAndSyncFile(loc.rel, loc.line);
      else if (loc.kind === 'loop') {
        taskRoute.current = loc.route ?? { page: 'home' };
        setPendingRoute(taskRoute.current);
        setLeftTab(null);
        editorGroups.activate(0, 'loop');
      } else if (loc.kind === "blocks") {
        locate(loc.id);
      } else {
        setLeftTab(null);
        editorGroups.showCanvas();
        setSelected(loc.selected);
      }
    } catch (e) { setError(`导航失败：${String(e)}`); }
  };
  useLayoutEffect(() => { restoring.current = false; });

  const navigationActions = useRef(travel);
  navigationActions.current = travel;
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
      if (e.type === "pointerdown") { e.stopImmediatePropagation(); return; }
      e.preventDefault(); e.stopImmediatePropagation();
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

  const lock = (t: string | null) => {
    setLocked(t);
    setPicked(null);
    if (t) load(t);
  };

  // ---------- 高亮 ----------
  const active = hover ?? locked;
  const changes = active ? cache[active] : undefined;
  const lanes = useMemo(() => (project && ix ? buildLanes(project, ix, new Set(), new Set()) : null), [project, ix]);
  const sel = selected && ix ? ix.byId.get(selected) : undefined;
  const focusId = sel?.id ?? null;
  const lockedChanges = locked ? cache[locked] : undefined;
  const diffFn = picked && (!focusId || picked.id === focusId) ? picked : focusId ? lockedChanges?.functions.find((c) => c.id === focusId) ?? null : null;
  const tab = infoTab === "diff" && diffFn ? "diff" : "info";
  const name = project?.root.split(/[\\/]/).pop();
  const lockedLabel = locked === "worktree" ? "未提交的改动" : locked === "branch" ? "本分支全部改动" : lockedChanges?.label ?? "提交";
  const groupOf = (c: ChangedFn) => {
    const li = lanes?.laneOf.get(c.id);
    if (li !== undefined && lanes) return lanes.lanes[li].root === lanes.boot ? "主线程" : lanes.lanes[li].title;
    return c.kind === "deleted" ? "已删除" : "不属于任何线程";
  };
  const changeList = { picked: diffFn?.id ?? null, groupOf, onPick: (c: ChangedFn) => {
    pickedTarget.current = hover ?? locked;
    setPicked(c);
    setActiveTab("canvas");
    setSelected(ix?.byId.has(c.id) ? c.id : null);
    const pg = pageForFunction(canvasPages, c.id);
    if (pg) setCanvasPageKey(pg.key);
    setCanvasThreads([]);
    setRail("info");
    setInfoTab("diff");
    setRightOpen(true);
  } };

  // 文件模式光标匹配到的函数（或由编辑器行内横幅显式选中的函数）
  const activeFileFn = useMemo(() => {
    if (!project || !ix || !currentEditor) return undefined;
    const rel = currentEditor.rel;
    if (inspectedFileFn) {
      const explicit = ix.byId.get(inspectedFileFn);
      if (explicit && explicit.file === rel) return explicit;
    }
    const line = cursorPos?.rel === rel ? cursorPos.line : currentEditor.line;
    if (line == null) return undefined;
    return project.functions
      .filter((f) => f.file === rel && !f.library && line >= f.line && line <= f.endLine)
      .sort((a, b) => (a.endLine - a.line) - (b.endLine - b.line))[0];
  }, [project, ix, currentEditor?.rel, currentEditor?.line, inspectedFileFn, cursorPos?.rel, cursorPos?.line]);

  const openAndInspectFn = useCallback((id: string) => {
    const target = ix?.byId.get(id);
    if (!target) return;
    setSelectedFileVar(null);
    setInspectedFileFn(target.id);
    setCursorPos({ rel: target.file, line: target.line });
    setEditorHoverRange(null);
    openFile(target.file, target.line);
    setRail("info");
    setRightOpen(true);
  }, [ix, openFile]);

  const s = project?.stats;
  const taskSections = useMemo(() => (loopState ? sidebarSections(loopState) : null), [loopState]);

  const infoPane = () => {
    if (tab === "diff" && diffFn) return <DiffView key={diffFn.id + diffFn.hash} c={diffFn} />;
    if (activeTab === 'canvas' && project && selected) {
      return (
        <FrameworkInspector
          key={selected}
          project={canvasProject?.root === project.root ? canvasProject : project}
          selection={canvasSelection ?? (sel ? { kind: 'function', fnId: sel.id } : { kind: 'variable', name: selected.slice(2) })}
          version={version}
          loopState={loopState}
          note={notes[selected] ?? ''}
          onNote={t => setNote(selected, t)}
          onAnswer={() => {}}
          onOpen={openAndSyncFile}
          drafts={canvasDrafts?.drafts}
          editing={canvasDrafts?.editing}
          expandedTools={canvasTools}
          onDraft={canvasDrafts?.addDraft}
          onNewFunction={canvasDrafts?.newFunction}
          onToggleTool={id => toggleCanvasTool.current?.(id)}
          onAnnotate={id => composer.add({ kind: 'annot', id, label: `补写说明 · ${id.split('#').pop()}`, payload: { fnIds: [id] } })}
          onClose={() => { setSelected(null); setCanvasSelection(null); setRightOpen(false); }}
          onSelect={selNext => { setCanvasSelection(selNext); setSelected(selNext.kind === 'variable' ? `g:${selNext.name}` : selNext.fnId); }}
        />
      );
    }
    if (activeTab === 'canvas') {
      return <div className="empty-right">在画布上单击一张卡片，或从左侧栏选择函数或共享变量，这里显示它的详情、步骤与备注。</div>;
    }
    if (currentEditor && project && ix) {
      if (selectedFileVar) {
        return (
          <VarInspector
            findings={findingsForVar(project.findings, selectedFileVar)}
            onOpenFile={openAndSyncFile}
            project={project}
            ix={ix}
            varKey={selectedFileVar}
            version={version}
            onClose={() => setSelectedFileVar(null)}
            onSelect={openAndInspectFn}
          />
        );
      }
      if (activeFileFn) {
        return (
          <Inspector
            key={activeFileFn.id}
            hideCodePane
            findings={findingsForFunction(project.findings, activeFileFn.id)}
            fn={activeFileFn}
            ix={ix}
            version={version}
            note={notes[activeFileFn.id] ?? ""}
            onNote={(t) => setNote(activeFileFn.id, t)}
            onOpenFile={openAndSyncFile}
            onLocate={locate}
            onHoverRange={setEditorHoverRange}
            onAnnotate={id => composer.add({ kind: 'annot', id, label: `补写说明 · ${id.split('#').pop()}`, payload: { fnIds: [id] } })}
            onSelect={(target) => {
              if (target.startsWith('g:') || target.startsWith('m:')) setSelectedFileVar(target);
              else openAndInspectFn(target);
            }}
            onClose={() => { setInspectedFileFn(null); setRightOpen(false); }}
          />
        );
      }
      return (
        <FileInspector
          rel={currentEditor.rel}
          functions={project.functions}
          findings={project.findings}
          onOpenFile={openAndSyncFile}
          onInspectFn={(id) => {
            setSelectedFileVar(null);
            setInspectedFileFn(id);
            setRail("info");
            setRightOpen(true);
          }}
          onLocate={locate}
        />
      );
    }
    return <div className="empty-right">打开源码文件或切到画布查看详情。</div>;
  };

  const appendProjectNote = (text: string) => {
    projectNotes.append(text);
    setRail('notes');
    setRightOpen(true);
  };

  const rightPane = () => {
    if (rail === 'checks' && project && ix) {
      return (
        <ChecksPanel
          findings={project.findings}
          ix={ix}
          onLocate={id => locate(id)}
          onLocateVar={locateCanvasVariable}
          onOpenFile={openAndSyncFile}
        />
      );
    }
    if (rail === 'notes') return <NotesPanel notes={projectNotes} />;
    if (rail === 'hidden' && activeTab === 'canvas') return (
      <HiddenCardsPanel
        items={hiddenFunctionItems}
        onRestore={restoreCanvasFunction}
        onRestoreAll={restoreAllCanvasFunctions}
      />
    );
    return (
      <>
        {diffFn && (
          <div className="ptabs">
            <button className={tab === "info" ? "on" : ""} onClick={() => setInfoTab("info")}>
              详情
            </button>
            <button className={tab === "diff" ? "on" : ""} onClick={() => setInfoTab("diff")}>
              改动
            </button>
          </div>
        )}
        <div className="pane-right-in" key={tab + (diffFn?.id ?? activeFileFn?.id ?? selectedFileVar ?? currentEditor?.rel ?? "")}>
          {infoPane()}
        </div>
      </>
    );
  };

  const rightToggleActive = activeTab === 'loop' ? loopRightOpen : rightOpen;
  const toggleRight = () => {
    if (activeTab === 'loop') setLoopRightOpen(o => !o);
    else setRightOpen(o => !o);
  };

  return (
    <div className="app">
      <TitleBar
        right={
          activeTab === 'ai' ? null : (
            <div className="tb-r">
              <button
                className={`icon-btn ${rightToggleActive ? "on" : ""}`}
                style={{ position: 'relative' }}
                aria-label="右侧栏"
                title={activeTab === 'loop' ? '切换任务详情预览栏' : hiddenIds.size ? `切换右侧检查器（已隐藏 ${hiddenIds.size} 张卡片）` : '切换右侧检查器'}
                onClick={toggleRight}
              >
                {Icon.right}
                {activeTab === 'canvas' && hiddenIds.size > 0 && <i className="rail-dot" aria-hidden="true" />}
              </button>
            </div>
          )
        }
      >
        <button className={`icon-btn ${leftOpen ? "on" : ""}`} aria-label="左侧栏" title="左侧栏" onClick={() => setLeftOpen((o) => !o)}>
          {Icon.left}
        </button>
        <div className="crumbs">
          <button className="crumb-p et-project-menu" title={`${project?.root ?? 'vibec'} · 点击切换工程`} aria-haspopup="menu" aria-expanded={!!projectMenu} onClick={e => void openProjectMenu(e.currentTarget)}>
            {name ?? "vibec"}
          </button>
          {project && activeTab === "canvas" && (
            <>
              <span className="sep">›</span>
              <span className="crumb on">线程画布{sel ? ` · ${shortName(sel)}` : ""}</span>
            </>
          )}
          {project && activeTab !== "canvas" && (
            <>
              <span className="sep">›</span>
              <span className="crumb on et-crumb-file" title={activeTab}>
                {activeTab === "loop" ? "任务" : activeTab === 'ai' ? 'AI 任务' : activeTab}
              </span>
            </>
          )}
          {locked && (
            <span className="crumb-review" title={lockedLabel}>
              <span onClick={() => (setPendingRoute({ page: 'home', tab: locked === 'worktree' ? 'worktree' : 'graph' }), setLeftTab(null), editorGroups.activate(0, 'loop'))}>
                高亮：{lockedLabel.length > 18 ? lockedLabel.slice(0, 18) + "…" : lockedLabel}
                {lockedChanges && ` · ${lockedChanges.functions.length} 个函数`}
              </span>
              <b onClick={() => lock(null)} title="清除高亮">
                ×
              </b>
            </span>
          )}
        </div>
        <button className="wb-command btn-ghost" onClick={() => setQuickOpen(true)}><NavIcon name="search" /><span>搜索 / 命令</span><kbd>Ctrl+K</kbd></button>
      </TitleBar>
      {projectMenu && <ContextMenu {...projectMenu} onClose={() => setProjectMenu(null)} />}

      {error && (
        <div className="error" onClick={() => setError(null)}>
          {error}
        </div>
      )}
      {project && !bannerDismissed && activeTab !== 'loop' && activeTab !== 'ai' && project.stats.fresh + project.stats.stale === 0 && (
        <div className="cold-banner" role="status">
          <i className="cold-banner-dot" aria-hidden="true" />
          <span className="cold-banner-text">当前工程还没有白话说明，卡片暂仅显示函数名；交给 harness 按 vibec skill 补说明后会自动刷新。</span>
          <button
            type="button"
            className="cold-banner-cta"
            onClick={() => {
              composer.add({ kind: 'annot', id: 'all-missing', label: '补写缺失的白话说明', payload: { allMissing: true } });
              showTimedFlash('已将补写缺失说明加入 AI 任务');
            }}
          >
            加入补写说明任务 →
          </button>
          <button type="button" className="cold-banner-close" aria-label="关闭提示" title="关闭提示" onClick={dismissBanner}>
            ×
          </button>
        </div>
      )}

      {project && ix ? (
        <div
          style={resize.style}
          className={`body v3-shell ${activeTab === 'loop' || activeTab === 'ai' ? 'v3-task-mode' : ''} ${leftOpen ? "l-on" : "l-off"} ${rightOpen && activeTab !== 'loop' && activeTab !== 'ai' ? "r-on" : "r-off"} ${resize.className}`}
        >
          <nav className="v3-activity" aria-label="主导航">
            {([
              { id: 'loop', label: '任务', icon: 'loop' },
              { id: 'canvas', label: '画布', icon: 'canvas' },
              { id: 'explorer', label: '文件', icon: 'file' },
              { id: 'ai', label: 'AI', icon: 'sparkles' },
            ] as const).map(item => (
              <button
                key={item.id}
                title={item.label}
                aria-label={item.label}
                className={(item.id === 'explorer' ? leftTab === 'explorer' : !leftTab && activeTab === item.id) ? 'on' : ''}
                onClick={() => {
                  setLeftOpen(true);
                  if (item.id === 'explorer') {
                    setLeftTab('explorer');
                    const last = editorGroups.state.tabs.at(-1);
                    if (last) editorGroups.activate(last.group, last.id);
                    else if (files[0]) openAndSyncFile(files[0]);
                  } else {
                    setLeftTab(null);
                    editorGroups.activate(0, item.id);
                    if (item.id === 'loop') setPendingRoute({ page: 'home' });
                  }
                }}
              >
                <NavIcon name={item.icon} />
                {item.id === 'loop' && pendingTasks > 0 && <b>{pendingTasks}</b>}
                {item.id === 'ai' && composer.items.length > 0 && <b>{composer.items.length}</b>}
              </button>
            ))}
            <button className="v3-activity-settings" title="设置（Ctrl+,）" aria-label="设置" onClick={() => void api.openSettings()}>
              <NavIcon name="settings" />
            </button>
          </nav>

          <section className="pane-left">
            <div className="v3-context-title">
              <span>{leftTab === 'explorer' ? '资源管理器' : activeTab === 'loop' ? '任务收件箱' : activeTab === 'ai' ? 'AI 任务' : '画布导航'}</span>
              {!leftTab && activeTab === 'loop' && (
                <button
                  type="button"
                  className="v3-context-add"
                  onClick={() => window.dispatchEvent(new CustomEvent('vibec:new-issue', { detail: {} }))}
                >
                  + 新建 issue
                </button>
              )}
            </div>

            {!leftTab && activeTab === 'ai' && (() => {
              const projectHistory = composer.history.filter(h => h.root === project.root);
              return (
                <div className="ai-sidebar">
                  <div className="ai-sidebar-sec">
                    <div className="ai-sidebar-head">
                      <span>最近生成记录</span>
                      {projectHistory.length > 0 && (
                        <button type="button" className="btn-ghost ai-sidebar-clear" onClick={() => composer.clearHistory(project.root)}>
                          清空
                        </button>
                      )}
                    </div>
                    {projectHistory.length > 0 ? (
                      <div className="ai-sidebar-list">
                        {projectHistory.map(h => (
                          <button
                            type="button"
                            className="ai-history-card"
                            key={h.id}
                            onClick={() => window.dispatchEvent(new CustomEvent('vibec:composer-preview', { detail: h.text }))}
                          >
                            <strong>{new Date(h.at).toLocaleString('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</strong>
                            <span>{h.count} 项上下文 · 点击预览</span>
                            <span className="ai-history-snippet">{h.text.slice(0, 80)}</span>
                          </button>
                        ))}
                      </div>
                    ) : (
                      <p className="ai-sidebar-empty">生成提示词后，历史记录会保存在本地以便随时回看。</p>
                    )}
                  </div>
                  <div className="ai-sidebar-sec">
                    <div className="ai-sidebar-head">
                      <span>本轮上下文</span>
                    </div>
                    <div className="ai-sidebar-summary">已加入 {composer.items.length} 项上下文</div>
                  </div>
                </div>
              );
            })()}

            {!leftTab && activeTab === 'loop' && (
              <div className="tbx-wrap">
                {loopError && <p className="ex-error" role="alert">{loopError}</p>}
                {taskSections && (
                  <>
                    <div className="tbx-sec">
                      <div className="tbx-sec-h">
                        <span>待我处理</span>
                        <b>{taskSections.todo.length}</b>
                      </div>
                      {taskSections.todo.length > 0 ? (
                        <div className="tbx-list">
                          {taskSections.todo.map(item => (
                            <button
                              type="button"
                              key={item.key}
                              className="tbx-row"
                              title={item.subtitle}
                              onClick={() => {
                                setPendingRoute(item.route);
                                editorGroups.activate(0, 'loop');
                              }}
                            >
                              <span className="tbx-row-title">{item.title}</span>
                              <StatusBadge tone={item.tone}>{item.badge}</StatusBadge>
                            </button>
                          ))}
                        </div>
                      ) : (
                        <p className="tbx-empty">暂无待审 PR 或待验收项</p>
                      )}
                    </div>

                    <div className="tbx-sec">
                      <div className="tbx-sec-h">
                        <span>进行中的 Issue</span>
                        <b>{taskSections.active.length}</b>
                      </div>
                      {taskSections.active.length > 0 ? (
                        <div className="tbx-list">
                          {taskSections.active.map(({ issue, pendingPrs }) => (
                            <div key={issue.id} className="tbx-issue-group">
                              <button
                                type="button"
                                className="tbx-row"
                                onClick={() => {
                                  setPendingRoute({ page: 'issue', issueId: issue.id });
                                  editorGroups.activate(0, 'loop');
                                }}
                              >
                                <i className={`wb-status-dot tone-${issueBadge(issue, loopState!).tone}`} />
                                <span className="tbx-row-title">#{issue.id} {issue.title}</span>
                                <StatusBadge status={issueBadge(issue, loopState!)} />
                              </button>
                              {pendingPrs.length > 0 && (
                                <div className="tbx-sub-prs">
                                  {pendingPrs.map(pr => (
                                    <button
                                      type="button"
                                      key={pr.id}
                                      className="tbx-pr-chip"
                                      onClick={() => {
                                        setPendingRoute({ page: 'pr', prId: pr.id });
                                        editorGroups.activate(0, 'loop');
                                      }}
                                    >
                                      <span>PR {pr.id} · {pr.title}</span>
                                      <StatusBadge status={prBadge(pr)} />
                                    </button>
                                  ))}
                                </div>
                              )}
                            </div>
                          ))}
                        </div>
                      ) : (
                        <p className="tbx-empty">暂无进行中的 issue</p>
                      )}
                    </div>

                    {taskSections.archived.length > 0 && (
                      <details className="tbx-sec tbx-archived">
                        <summary>
                          <span>已完成 / 已取消</span>
                          <b>{taskSections.archived.length}</b>
                        </summary>
                        <div className="tbx-list">
                          {taskSections.archived.map(issue => (
                            <button
                              type="button"
                              key={issue.id}
                              className="tbx-row"
                              onClick={() => {
                                setPendingRoute({ page: 'issue', issueId: issue.id });
                                editorGroups.activate(0, 'loop');
                              }}
                            >
                              <i className={`wb-status-dot tone-${issueBadge(issue, loopState!).tone}`} />
                              <span className="tbx-row-title">#{issue.id} {issue.title}</span>
                              <StatusBadge status={issueBadge(issue, loopState!)} />
                            </button>
                          ))}
                        </div>
                      </details>
                    )}
                  </>
                )}
              </div>
            )}

            {!leftTab && activeTab === 'canvas' && (
              <CanvasSidebar
                project={canvasProject?.root === project.root ? canvasProject : project}
                pages={canvasPages}
                activePage={activeCanvasPage}
                onPageChange={key => { setCanvasPageKey(key); setCanvasThreads([]); }}
                threads={canvasThreads}
                onThreadsChange={setCanvasThreads}
                only={canvasOnly}
                onOnlyChange={setCanvasOnly}
                selected={selected}
                hiddenIds={hiddenIds}
                onSelectFunction={selectCanvasFunction}
                onSelectVariable={name => locateCanvasVariable(`g:${name}`)}
                drafts={canvasDrafts?.drafts ?? loopState?.drafts ?? []}
                onCreateFreeCard={() => window.dispatchEvent(new Event('vibec:canvas-new-free-card'))}
              />
            )}

            <div className="left-body" style={{ display: leftTab === "explorer" ? undefined : "none" }}>
              <Explorer
                key={project.root + settings['files.exclude']}
                project={{ ...project, functions: project.functions.filter(f => !isExcluded(f.file, settings['files.exclude'])) }}
                version={version}
                reveal={reveal}
                currentFile={activeTab !== "canvas" && activeTab !== "loop" && activeTab !== "ai" ? activeTab : sel?.file ?? null}
                selectedFn={activeFileFn?.id ?? selected}
                onOpenFile={openAndSyncFile}
                onLocate={locate}
                onRenamed={explorerRenamed}
                onBeforeRename={rel => { if (editorGroups.state.tabs.some(t => t.dirty && pathMatches(t.rel, rel))) throw new Error("请先保存该路径下已修改的文件，再重命名"); }}
                onBeforeDelete={rel => { if (editorGroups.state.tabs.some(t => t.dirty && pathMatches(t.rel, rel))) throw new Error("请先保存或关闭该路径下已修改的文件，再删除"); }}
                onDeleted={explorerDeleted}
                onRefresh={refreshExplorer}
              />
            </div>
          </section>

          <Resizer {...resize.props("left")} />

          <section className="center">
            <EditorWorkspace
              ai={<Composer state={loopState} project={project} active={activeTab === 'ai'} />}
              loop={
                <LoopHome
                  rightOpen={loopRightOpen}
                  authors={Object.fromEntries((git?.commits ?? []).map(c => [c.sha, c.author]))}
                  key={project.root}
                  worktree={
                    <WorktreePanel
                      info={git}
                      status={gitStatus}
                      changes={cache.worktree}
                      onRefresh={refreshLive}
                      onOpenFile={openAndSyncFile}
                      onCommitted={sha => { showTimedFlash(`已提交 ${sha.slice(0, 7)}`); void refreshLive(); }}
                      {...changeList}
                    />
                  }
                  project={project}
                  onLocateFunction={locate}
                  onOpenFile={openAndSyncFile}
                />
              }
              groups={editorGroups}
              canvasLabel="画布"
              editorProps={{
                project,
                ix,
                version,
                hoverRange: editorHoverRange,
                onCursor: (rel, line) => {
                  setCursorPos({ rel, line });
                  setInspectedFileFn(null);
                  setSelectedFileVar(null);
                  if (editorGroups.currentTab?.rel === rel) recordLocation({ kind: "editor", rel, line });
                },
                onOpenFile: openAndSyncFile,
                onInspectFn: id => {
                  setInspectedFileFn(id);
                  setSelectedFileVar(null);
                  setRail("info");
                  setRightOpen(true);
                },
                onLocate: locate,
                onAddToNotes: appendProjectNote,
              }}
              ranges={rel =>
                changes?.functions
                  .filter(f => f.file === rel)
                  .flatMap(f => f.ranges.map(([a, b]) => [(ix.byId.get(f.id)?.line ?? f.line ?? 1) + a, (ix.byId.get(f.id)?.line ?? f.line ?? 1) + b] as [number, number])) ?? []
              }
              onReveal={rel => { setLeftOpen(true); setLeftTab("explorer"); setReveal(old => ({ rel, key: (old?.key ?? 0) + 1 })); }}
            >
              {activeTab === 'canvas' && (
                <CanvasEditor
                  onProjectChange={setCanvasProject}
                  onDraftBridge={setCanvasDrafts}
                  onExpandedToolsChange={setCanvasTools}
                  toggleToolRef={toggleCanvasTool}
                  project={project}
                  loopState={loopState}
                  selected={selected}
                  selection={canvasSelection}
                  hiddenIds={hiddenIds}
                  onHideFunction={hideCanvasFunction}
                  pageKey={activeCanvasPage?.key ?? null}
                  onPageChange={key => { setCanvasPageKey(key); setCanvasThreads([]); }}
                  filter={{ threads: canvasThreads, only: canvasOnly }}
                  onSelect={selection => {
                    setCanvasSelection(selection);
                    setSelected(selection ? (selection.kind === 'variable' ? `g:${selection.name}` : selection.fnId) : null);
                    setPicked(null);
                    if (selection) { setRail('info'); setRightOpen(true); }
                    else if (rail === 'info' && hiddenIds.size === 0) setRightOpen(false);
                  }}
                />
              )}
            </EditorWorkspace>
            <TerminalPanel open={terminalOpen} onClose={() => setTerminalOpen(false)} onAddToNotes={appendProjectNote} />
          </section>

          <Resizer {...resize.props("right")} />

          <section className="pane-right">
            <nav className="v3-inspector-tabs">
              {([
                ['info', '详情 / 源码'],
                ...(activeTab === 'canvas' ? [['hidden', `隐藏函数${hiddenIds.size ? ` ${hiddenIds.size}` : ''}`] as const] : []),
                ['notes', '笔记'],
                ['checks', '代码检查'],
              ] as const).map(([id, label]) => (
                <button key={id} className={rail === id || (id === 'info' && rail === 'hidden' && activeTab !== 'canvas') ? 'on' : ''} onClick={() => setRail(id)}>
                  {label}
                </button>
              ))}
            </nav>
            <div className="pane-right-wrap" key={rail}>
              {rightPane()}
            </div>
          </section>
        </div>
      ) : (
        <div className="welcome">
          <div className="big">vibec</div>
          <p>{busy ? "正在解析工程…" : "线程画布 ⇄ 函数详情 ⇄ 源码。"}</p>
          {!busy && <button onClick={pick}>打开工程</button>}
        </div>
      )}

      {project && (
        <QuickOpen
          loopState={loopState}
          open={quickOpen}
          onClose={() => setQuickOpen(false)}
          files={files.filter(f => !isExcluded(f, settings['files.exclude']))}
          project={{ ...project, functions: project.functions.filter(f => !isExcluded(f.file, settings['files.exclude'])) }}
          onOpenFile={openAndSyncFile}
          onLocate={locate}
        />
      )}

      {checksModalOpen && project && ix && (
        <div className="chk-modal-backdrop" onMouseDown={e => { if (e.target === e.currentTarget) setChecksModalOpen(false); }}>
          <div className="chk-modal" role="dialog" aria-modal="true" aria-label="代码检查结果">
            <div className="chk-modal-head">
              <span>代码检查结果</span>
              <button type="button" aria-label="关闭检查列表" onClick={() => setChecksModalOpen(false)}>×</button>
            </div>
            <div className="chk-modal-body">
              <ChecksPanel
                findings={project.findings}
                ix={ix}
                onLocate={id => { setChecksModalOpen(false); locate(id); }}
                onLocateVar={varKey => {
                  setChecksModalOpen(false);
                  locateCanvasVariable(varKey);
                }}
                onOpenFile={(rel, line) => { setChecksModalOpen(false); openAndSyncFile(rel, line); }}
              />
            </div>
          </div>
        </div>
      )}

      {project && s && (
        <footer className="statusbar">
          {git?.isRepo && (
            <span
              className="sb-i link"
              onClick={() => {
                setPendingRoute({ page: 'home', tab: 'worktree' });
                setLeftTab(null);
                editorGroups.activate(0, 'loop');
                void refreshLive();
              }}
              title="打开工作区改动"
            >
              {Icon.branch}
              {git.branch ?? "HEAD"}
              <em>· {git.dirty} 个未提交</em>
            </span>
          )}
          <button
            className={`sb-i link sb-checks ${checkCounts.error > 0 ? "red" : checkCounts.warn > 0 ? "warn" : ""}`}
            onClick={() => {
              if (activeTab === 'loop' || activeTab === 'ai') setChecksModalOpen(o => !o);
              else { setRail("checks"); setRightOpen(true); }
            }}
            title={
              checkCounts.total > 0
                ? `错误 ${checkCounts.error} / 警告 ${checkCounts.warn} / 提示 ${checkCounts.info}，点击查看检查列表`
                : "确定性代码检查无问题，点击查看"
            }
          >
            检查 {checkCounts.total} 个问题
          </button>
          <span className="sb-i">
            <span className="sb-cov">
              <i style={{ width: `${(100 * s.fresh) / Math.max(1, s.total)}%` }} />
            </span>
            <button
              type="button"
              className="sb-annot-btn"
              title={s.missing > 0 ? `已说明 ${s.fresh} 个，尚缺 ${s.missing} 个；点击将补写缺失说明加入 AI 任务` : `全部 ${s.total} 个函数均已有最新说明`}
              onClick={() => {
                composer.add({ kind: 'annot', id: 'all-missing', label: '补写缺失的白话说明', payload: { allMissing: true } });
                showTimedFlash(s.missing > 0 ? `已将 ${s.missing} 个缺失说明加入 AI 任务` : '已将补写说明任务加入 AI 任务');
              }}
            >
              说明 {s.fresh}/{s.total}
            </button>
          </span>
          {s.stale > 0 && (
            <button
              type="button"
              className="sb-i link red sb-annot-btn"
              title={`有 ${s.stale} 个函数源码已变更，点击将待重读函数加入 AI 任务`}
              onClick={() => {
                composer.add({ kind: 'annot', id: 'stale', label: '过期的函数', payload: { stale: true } });
                showTimedFlash(`已将 ${s.stale} 个待重读函数加入 AI 任务`);
              }}
            >
              待重读 {s.stale}
            </button>
          )}
          <button className="sb-term" aria-pressed={terminalOpen} title="切换终端（Ctrl+`）" onClick={() => setTerminalOpen(value => !value)}>
            终端
          </button>
          {flash && <span className="sb-i flash">{flash}</span>}
          {editorGroups.currentTab ? (
            <EditorStatusBar groups={editorGroups} />
          ) : (
            <span className="sb-hint">
              {activeTab === 'canvas'
                ? '单击看详情 · 拖动调布局 · 右键添加草稿'
                : activeTab === 'loop'
                  ? '单击提交行预览 · 双击或点胶囊进入审阅'
                  : '整理本轮上下文与草稿，生成 AI 提示词'}
            </span>
          )}
        </footer>
      )}
    </div>
  );
}
