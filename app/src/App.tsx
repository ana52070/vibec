import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, inTauri, launcher, shortName, type ChangedFn, type Changes, type GitInfo, type ProjectView, type Sticky } from "./api";
import DiffView from "./DiffView";
import GitPanel from "./GitPanel";
import TitleBar, { Icon } from "./TitleBar";
import BlockView from "./BlockView";
import CodePane from "./CodePane";
import Inspector, { VarInspector } from "./Inspector";
import Sidebar from "./Sidebar";
import LaneCanvas from "./LaneCanvas";
import { buildIndex } from "./graph";
import { buildLanes } from "./lanes";

/** 工程窗口由启动器打开：index.html?root=<工程路径>；浏览器预览模式下由 VIBEC_ROOT 决定 */
const ROOT = new URLSearchParams(location.search).get("root") ?? (inTauri ? null : "web");

const harnessPrompt = (root: string) =>
  `请用 vibec skill 更新这个工程的画布说明。工程目录：${root}
先运行 vibec -C "${root}" stale -l 30，按 skill 的写法规则，优先给线程入口、常驻循环和核心流程函数写白话说明（summary / steps / note）和积木块标签，写完再跑一次 stale 确认。`;

type Mode = { mode: "zones" } | { mode: "blocks"; id: string };

export default function App() {
  const [project, setProject] = useState<ProjectView | null>(null);
  const [mode, setMode] = useState<Mode>({ mode: "zones" });
  const [history, setHistory] = useState<string[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [focus, setFocus] = useState<{ file: string; from: number; to: number } | null>(null);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [flash, setFlash] = useState<string | null>(null);
  const ix = useMemo(() => (project ? buildIndex(project) : null), [project]);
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

  // 面板
  const [leftOpen, setLeftOpen] = useState(true);
  const [leftTab, setLeftTab] = useState<"fns" | "git">("fns");
  const [rightOpen, setRightOpen] = useState(true);
  const [rightTab, setRightTab] = useState<"info" | "diff">("info");

  // git 审阅
  const [git, setGit] = useState<GitInfo | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [changes, setChanges] = useState<Changes | null>(null);
  const [gitLoading, setGitLoading] = useState(false);
  const [reviewed, setReviewed] = useState<Record<string, string>>({});
  const [picked, setPicked] = useState<ChangedFn | null>(null);
  const refreshGit = useCallback(async (t: string | null) => {
    try {
      setGit(await api.gitInfo());
      if (t) {
        setGitLoading(true);
        const c = await api.gitChanges(t);
        setChanges(c);
        // 选中的改动函数跟着刷新
        setPicked((p) => (p ? c.functions.find((x) => x.id === p.id) ?? null : null));
      } else setChanges(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setGitLoading(false);
    }
  }, []);
  const chooseTarget = (t: string | null) => {
    setTarget(t);
    setPicked(null);
    if (t) setChanges(null);
    refreshGit(t);
  };
  const review = (c: ChangedFn, ok: boolean) => {
    const n = { ...reviewed };
    if (ok) n[c.id] = c.hash;
    else delete n[c.id];
    setReviewed(n);
    api.saveReviewed(n).catch((e) => setError(String(e)));
  };

  const openPath = useCallback(async (path: string) => {
    setBusy(true);
    setError(null);
    try {
      const p = await api.open(path);
      setProject(p);
      setNotes(p.layout.notes ?? {});
      setStickies(p.layout.stickies ?? []);
      setReviewed(p.layout.reviewed ?? {});
      refreshGit(null);
      setHistory([]);
      // 深链接：#fn=<函数 ID 或限定名> 直接打开积木视图
      const want = decodeURIComponent(location.hash.match(/^#fn=(.+)$/)?.[1] ?? "");
      const hit = want ? p.functions.find((f) => f.id === want || f.qual === want) : undefined;
      setMode(hit ? { mode: "blocks", id: hit.id } : { mode: "zones" });
      setSelected(hit?.id ?? null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    if (ROOT) openPath(ROOT);
  }, [openPath]);

  // 文件变化 → 防抖重新解析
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
          // 源码变了：未提交 / 本分支的审阅范围也要重算
          const t = targetRef.current;
          if (t === "worktree" || t === "branch") refreshGit(t);
        } catch (e) {
          setError(String(e));
        }
      }, 400);
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  // 函数被删了就退回画布
  useEffect(() => {
    if (!ix) return;
    if (mode.mode === "blocks" && !ix.byId.has(mode.id)) setMode({ mode: "zones" });
  }, [ix, mode]);

  const pick = () => (inTauri ? launcher.show().catch((e) => setError(String(e))) : openPath("web"));
  const [copied, setCopied] = useState(false);
  const copyPrompt = () => {
    if (!project) return;
    navigator.clipboard.writeText(harnessPrompt(project.root));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 2000);
  };

  const openBlocks = (id: string) => {
    if (mode.mode === "blocks") setHistory((h) => [...h, mode.id]);
    else setHistory([]);
    setMode({ mode: "blocks", id });
    setSelected(id);
    setFocus(null);
  };
  const back = () => {
    const prev = history[history.length - 1];
    if (prev) {
      setHistory((h) => h.slice(0, -1));
      setMode({ mode: "blocks", id: prev });
      setSelected(prev);
    } else {
      setMode({ mode: "zones" });
    }
    setFocus(null);
  };

  // 当前审阅范围（给文件监听、窗口聚焦回调用）
  const targetRef = useRef<string | null>(null);
  targetRef.current = target;
  useEffect(() => {
    if (!project) return;
    // harness 在外面提交了：回到窗口时刷新分支和提交列表
    const onFocus = () => {
      const t = targetRef.current;
      if (t === "worktree" || t === "branch") refreshGit(t);
      else api.gitInfo().then(setGit, () => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [project, refreshGit]);

  // 审阅中：改动的函数 → 画布高亮
  const lanes = useMemo(() => (project && ix ? buildLanes(project, ix, new Set(), new Set()) : null), [project, ix]);
  const changedMap = useMemo(() => {
    if (!changes || !target) return undefined;
    const m = new Map<string, { kind: ChangedFn["kind"]; reviewed: boolean }>();
    for (const c of changes.functions) if (ix?.byId.has(c.id)) m.set(c.id, { kind: c.kind, reviewed: reviewed[c.id] === c.hash });
    return m;
  }, [changes, target, reviewed, ix]);
  const groupOf = (c: ChangedFn) => {
    const li = lanes?.laneOf.get(c.id);
    if (li !== undefined && lanes) return lanes.lanes[li].root === lanes.boot ? "主线程" : lanes.lanes[li].title;
    return c.kind === "deleted" ? "已删除" : "不属于任何线程";
  };
  const pickChange = (c: ChangedFn) => {
    setPicked(c);
    if (ix?.byId.has(c.id)) setSelected(c.id);
    setRightTab("diff");
    setRightOpen(true);
  };

  const s = project?.stats;
  const cur = mode.mode === "blocks" && ix ? ix.byId.get(mode.id) : undefined;
  const sel = selected && ix ? ix.byId.get(selected) : undefined;
  const selVar = selected && project && !sel ? selected : null;
  // 右栏的“改动”页：当前函数在审阅范围里有改动
  const focusId = cur?.id ?? sel?.id ?? null;
  const diffFn = picked && (!focusId || picked.id === focusId) ? picked : focusId ? changes?.functions.find((c) => c.id === focusId) ?? null : null;
  const hasRight = mode.mode === "blocks" ? !!cur : !!(sel || selVar || diffFn);
  const showRight = hasRight && rightOpen;
  const tab = rightTab === "diff" && diffFn ? "diff" : "info";
  const done = changes ? changes.functions.filter((c) => reviewed[c.id] === c.hash).length : 0;
  const name = project?.root.split(/[\\/]/).pop();

  const rightPane = () => {
    if (tab === "diff" && diffFn) return <DiffView key={diffFn.id + diffFn.hash} c={diffFn} />;
    if (mode.mode === "blocks" && cur)
      return (
        <div className="inspector">
          <div className="code-h">
            <span className="mono">
              {focus?.file ?? cur.file}
              {focus ? ` : ${focus.from}–${focus.to}` : ` : ${cur.line}–${cur.endLine}`}
            </span>
          </div>
          {focus && focus.file !== cur.file ? (
            <CodePane file={focus.file} from={focus.from} to={focus.to} focus={focus} version={version} />
          ) : (
            <CodePane file={cur.file} from={cur.line} to={cur.endLine} focus={focus} version={version} />
          )}
        </div>
      );
    if (sel && ix) return <Inspector key={sel.id} onClose={() => setSelected(null)} fn={sel} ix={ix} version={version} note={notes[sel.id] ?? ""} onNote={(t) => setNote(sel.id, t)} onSelect={setSelected} onFocus={openBlocks} />;
    if (selVar && project && ix) return <VarInspector project={project} ix={ix} varKey={selVar} version={version} onClose={() => setSelected(null)} onSelect={setSelected} />;
    return null;
  };

  return (
    <div className="app">
      <TitleBar
        right={
          <div className="tb-r">
            <button className="icon-btn" title="回到启动器（切换工程）" onClick={pick}>
              {Icon.home}
            </button>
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
          <span className="crumb-p" title={project?.root}>
            {name ?? "vibec"}
          </span>
          {project && (
            <>
              <span className="sep">›</span>
              <button className={`crumb ${mode.mode === "zones" ? "on" : ""}`} onClick={() => (setMode({ mode: "zones" }), setHistory([]))}>
                线程画布
              </button>
            </>
          )}
          {cur && ix && (
            <>
              <span className="sep">›</span>
              {history.length > 0 && (
                <button className="crumb back" onClick={back} title="返回上一个函数">
                  {Icon.back}
                  {shortName(ix.byId.get(history[history.length - 1])!)}
                </button>
              )}
              <button className="crumb on">{shortName(cur)}</button>
            </>
          )}
          {target && changes && (
            <span className="crumb-review" onClick={() => (setLeftOpen(true), setLeftTab("git"))}>
              审阅中 · {done}/{changes.functions.length}
            </span>
          )}
        </div>
      </TitleBar>

      {error && (
        <div className="error" onClick={() => setError(null)}>
          {error}
        </div>
      )}
      {project && project.stats.fresh + project.stats.stale === 0 && (
        <div className="banner">
          <b>这个工程还没有白话说明。</b>卡片上暂时只有函数名。把提示词发给 harness（Claude Code 等），AI 会按 vibec skill 补说明，写完这里会自动刷新。
          <button onClick={copyPrompt}>{copied ? "已复制 ✓" : "复制提示词"}</button>
        </div>
      )}

      {project && ix ? (
        <div className={`body ${leftOpen ? "l-on" : "l-off"} ${showRight ? "r-on" : "r-off"}`}>
          <section className="pane-left">
            <div className="ptabs">
              <button className={leftTab === "fns" ? "on" : ""} onClick={() => setLeftTab("fns")}>
                函数
              </button>
              <button className={leftTab === "git" ? "on" : ""} onClick={() => (setLeftTab("git"), refreshGit(target))}>
                改动
                {git?.isRepo && git.dirty > 0 && <i className="ptab-dot" />}
              </button>
            </div>
            {leftTab === "fns" ? (
              <Sidebar project={project} current={mode.mode === "blocks" ? mode.id : null} selected={selected} onFn={openBlocks} />
            ) : (
              <GitPanel
                info={git}
                target={target}
                changes={changes}
                loading={gitLoading}
                reviewed={reviewed}
                picked={diffFn?.id ?? null}
                groupOf={groupOf}
                onTarget={chooseTarget}
                onPick={pickChange}
                onReview={review}
                onRefresh={() => refreshGit(target)}
              />
            )}
          </section>
          <section className="center">
            {mode.mode === "zones" ? (
              <LaneCanvas
                project={project}
                ix={ix}
                selected={selected}
                notes={notes}
                stickies={stickies}
                changed={changedMap}
                onStickies={(st) => saveNotes(notes, st)}
                onSelect={(id) => (setSelected(id), setPicked(null), id && setRightOpen(true))}
                onOpen={openBlocks}
              />
            ) : (
              cur && <BlockView key={cur.id} fn={cur} ix={ix} version={version} note={notes[cur.id] ?? ""} onNote={(t) => setNote(cur.id, t)} onOpen={openBlocks} onHover={setFocus} />
            )}
          </section>
          <section className="pane-right">
            {hasRight && (
              <>
                {(diffFn || mode.mode === "blocks") && (
                  <div className="ptabs">
                    <button className={tab === "info" ? "on" : ""} onClick={() => setRightTab("info")}>
                      {mode.mode === "blocks" ? "源码" : "详情"}
                    </button>
                    {diffFn && (
                      <button className={tab === "diff" ? "on" : ""} onClick={() => setRightTab("diff")}>
                        改动
                      </button>
                    )}
                    {diffFn && (
                      <label className="ptab-ok">
                        <input type="checkbox" checked={reviewed[diffFn.id] === diffFn.hash} onChange={(e) => review(diffFn, e.target.checked)} /> 已审
                      </label>
                    )}
                  </div>
                )}
                <div className="pane-right-in" key={tab + (diffFn?.id ?? focusId ?? selVar ?? "")}>
                  {rightPane()}
                </div>
              </>
            )}
          </section>
        </div>
      ) : (
        <div className="welcome">
          <div className="big">vibec</div>
          <p>{busy ? "正在解析工程…" : "线程画布 ⇄ 函数逻辑 ⇄ 源码。"}</p>
          {!busy && <button onClick={pick}>打开工程</button>}
        </div>
      )}

      {project && s && (
        <footer className="statusbar">
          {git?.isRepo && (
            <span className="sb-i link" onClick={() => (setLeftOpen(true), setLeftTab("git"))} title="打开改动面板">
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
          {flash && <span className="sb-i flash">{flash}</span>}
          <span className="sb-hint">{mode.mode === "zones" ? "单击看详情 · 双击看逻辑 · 拖动会记住位置" : "悬停看对应代码 · 点 ▸ 就地展开 · 双击函数名进入"}</span>
        </footer>
      )}
    </div>
  );
}
