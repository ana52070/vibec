import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, inTauri, shortName, type ProjectView, type Sticky } from "./api";
import BlockView from "./BlockView";
import CodePane from "./CodePane";
import Inspector, { VarInspector } from "./Inspector";
import Sidebar from "./Sidebar";
import LaneCanvas from "./LaneCanvas";
import { buildIndex } from "./graph";

const LAST = "vibec.lastProject";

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

  const openPath = useCallback(async (path: string) => {
    setBusy(true);
    setError(null);
    try {
      const p = await api.open(path);
      setProject(p);
      setNotes(p.layout.notes ?? {});
      setStickies(p.layout.stickies ?? []);
      setHistory([]);
      // 深链接：#fn=<函数 ID 或限定名> 直接打开积木视图
      const want = decodeURIComponent(location.hash.match(/^#fn=(.+)$/)?.[1] ?? "");
      const hit = want ? p.functions.find((f) => f.id === want || f.qual === want) : undefined;
      setMode(hit ? { mode: "blocks", id: hit.id } : { mode: "zones" });
      setSelected(hit?.id ?? null);
      if (inTauri) localStorage.setItem(LAST, path);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    const last = inTauri ? localStorage.getItem(LAST) : "web";
    if (last) openPath(last);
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

  const pick = async () => {
    if (!inTauri) return openPath("web");
    const dir = await open({ directory: true, multiple: false, title: "选择工程目录" });
    if (typeof dir === "string") openPath(dir);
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

  const s = project?.stats;
  const cur = mode.mode === "blocks" && ix ? ix.byId.get(mode.id) : undefined;
  const sel = selected && ix ? ix.byId.get(selected) : undefined;
  const selVar = selected && project && !sel ? selected : null;
  const showRight = mode.mode === "blocks" ? !!cur : !!(sel || selVar);

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">vibec</div>
        <div className="root" title={project?.root}>
          {project ? project.root : "未打开工程"}
        </div>
        <button onClick={pick} disabled={busy}>
          {busy ? "解析中…" : "打开工程"}
        </button>
        {s && (
          <div className="stats">
            <div>
              <b>{s.files}</b>文件
            </div>
            <div>
              <b>{s.total}</b>函数
            </div>
            <div>
              <b>{s.fresh}</b>已说明
            </div>
            <div className={s.stale ? "hot" : ""}>
              <b>{s.stale}</b>待重读
            </div>
            <div className="cov" title="说明覆盖率">
              <i style={{ width: `${(100 * s.fresh) / Math.max(1, s.total)}%` }} />
              <i className="cov-stale" style={{ width: `${(100 * s.stale) / Math.max(1, s.total)}%` }} />
            </div>
          </div>
        )}
      </header>

      {error && (
        <div className="error" onClick={() => setError(null)}>
          {error}
        </div>
      )}

      {project && ix ? (
        <div className={`main ${showRight ? "has-sel" : "no-sel"}`}>
          <Sidebar project={project} current={mode.mode === "blocks" ? mode.id : null} selected={selected} onFn={openBlocks} />
          <section className="center">
            <div className="tabs">
              <button className={mode.mode === "zones" ? "on" : ""} onClick={() => (setMode({ mode: "zones" }), setHistory([]))}>
                线程画布
              </button>
              {cur && (
                <>
                  <span className="crumb-sep">›</span>
                  {history.length > 0 && (
                    <button className="crumb-back" onClick={back} title="返回上一个函数">
                      ← {shortName(ix.byId.get(history[history.length - 1])!)}
                    </button>
                  )}
                  <button className="on">逻辑 · {shortName(cur)}</button>
                </>
              )}
              <div className="hint">{mode.mode === "zones" ? "单击看说明 · 双击看逻辑 · 拖动会记住位置" : "悬停看对应代码 · 点 ▸ 就地展开 · 双击函数名进入"}</div>
              {flash && <div className="flash">{flash}</div>}
            </div>
            <div className="canvas">
              {mode.mode === "zones" ? (
                <LaneCanvas project={project} ix={ix} selected={selected} notes={notes} stickies={stickies} onStickies={(st) => saveNotes(notes, st)} onSelect={setSelected} onOpen={openBlocks} />
              ) : (
                cur && <BlockView key={cur.id} fn={cur} ix={ix} version={version} note={notes[cur.id] ?? ""} onNote={(t) => setNote(cur.id, t)} onOpen={openBlocks} onHover={setFocus} />
              )}
            </div>
          </section>
          <section className="pane-right">
            {mode.mode === "blocks" && cur ? (
              <div className="inspector">
                <div className="code-h">
                  <span className="mono">
                    {(focus?.file ?? cur.file)}
                    {focus ? ` : ${focus.from}–${focus.to}` : ` : ${cur.line}–${cur.endLine}`}
                  </span>
                </div>
                {focus && focus.file !== cur.file ? (
                  <CodePane file={focus.file} from={focus.from} to={focus.to} focus={focus} version={version} />
                ) : (
                  <CodePane file={cur.file} from={cur.line} to={cur.endLine} focus={focus} version={version} />
                )}
              </div>
            ) : sel ? (
              <Inspector key={sel.id} onClose={() => setSelected(null)} fn={sel} ix={ix} version={version} note={notes[sel.id] ?? ""} onNote={(t) => setNote(sel.id, t)} onSelect={setSelected} onFocus={openBlocks} />
            ) : selVar ? (
              <VarInspector project={project} ix={ix} varKey={selVar} version={version} onClose={() => setSelected(null)} onSelect={setSelected} />
            ) : null}
          </section>
        </div>
      ) : (
        <div className="welcome">
          <div className="big">vibec</div>
          <p>线程画布 ⇄ 函数逻辑 ⇄ 源码。打开 harness 正在写的同一个工程目录。</p>
          <button onClick={pick}>打开工程</button>
        </div>
      )}
    </div>
  );
}
