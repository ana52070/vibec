import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, inTauri, shortName, type ProjectView } from "./api";
import Canvas from "./Canvas";
import Inspector from "./Inspector";
import Sidebar from "./Sidebar";
import { buildIndex, type ViewSpec } from "./views";

const LAST = "vibec.lastProject";

export default function App() {
  const [project, setProject] = useState<ProjectView | null>(null);
  const [spec, setSpec] = useState<ViewSpec>({ mode: "threads" });
  const [selected, setSelected] = useState<string | null>(null);
  const [depth, setDepth] = useState(2);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [flash, setFlash] = useState<string | null>(null);
  const ix = useMemo(() => (project ? buildIndex(project) : null), [project]);

  const openPath = useCallback(async (path: string) => {
    setBusy(true);
    setError(null);
    try {
      const p = await api.open(path);
      setProject(p);
      // 深链接：#fn=<函数 ID 或限定名>
      const want = decodeURIComponent(location.hash.match(/^#fn=(.+)$/)?.[1] ?? "");
      const hit = want ? p.functions.find((f) => f.id === want || f.qual === want) : undefined;
      if (hit) {
        setSpec({ mode: "call", focus: hit.id, depth: 2 });
        setSelected(hit.id);
      } else {
        setSpec({ mode: "threads" });
        setSelected(null);
      }
      localStorage.setItem(LAST, path);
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

  // 当前视图里的函数被删了就退回线程地图
  useEffect(() => {
    if (!ix) return;
    if (spec.mode === "call" && !ix.byId.has(spec.focus)) setSpec({ mode: "threads" });
    if (selected && !ix.byId.has(selected)) setSelected(null);
  }, [ix, spec, selected]);

  const pick = async () => {
    if (!inTauri) return openPath("web");
    const dir = await open({ directory: true, multiple: false, title: "选择工程目录" });
    if (typeof dir === "string") openPath(dir);
  };

  const focus = (id: string) => {
    setSelected(id);
    setSpec({ mode: "call", focus: id, depth });
  };

  const sel = selected && ix ? ix.byId.get(selected) : undefined;
  const focusFn = spec.mode === "call" && ix ? ix.byId.get(spec.focus) : undefined;
  const s = project?.stats;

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
            <div>
              <b>{s.missing}</b>缺说明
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
        <div className={`main ${sel ? "has-sel" : "no-sel"}`}>
          <Sidebar
            project={project}
            spec={spec}
            selected={selected}
            onFile={(file) => setSpec({ mode: "file", file })}
            onFn={(id) => focus(id)}
          />
          <section className="center">
            <div className="tabs">
              <button className={spec.mode === "threads" ? "on" : ""} onClick={() => setSpec({ mode: "threads" })}>
                <span className="tab-n">L0</span>线程地图
              </button>
              <button className={spec.mode === "call" ? "on" : ""} disabled={!selected && spec.mode !== "call"} onClick={() => selected && focus(selected)}>
                <span className="tab-n">L1</span>调用视图{focusFn ? ` · ${shortName(focusFn)}` : ""}
              </button>
              <button className={spec.mode === "file" ? "on" : ""} disabled={spec.mode !== "file"}>
                <span className="tab-n">F</span>文件视图{spec.mode === "file" ? ` · ${spec.file.split("/").pop()}` : ""}
              </button>
              {spec.mode === "call" && (
                <div className="depth">
                  展开深度
                  {[1, 2, 3].map((d) => (
                    <button
                      key={d}
                      className={depth === d ? "on" : ""}
                      onClick={() => {
                        setDepth(d);
                        setSpec({ ...spec, depth: d });
                      }}
                    >
                      {d}
                    </button>
                  ))}
                </div>
              )}
              <div className="hint">单击看代码 · 双击展开 · 拖动会记住位置</div>
              {flash && <div className="flash">{flash}</div>}
            </div>
            <div className="canvas">
              <Canvas project={project} ix={ix} spec={spec} selected={selected} onSelect={setSelected} onFocus={focus} />
            </div>
          </section>
          <section className="pane-right">
            {sel ? (
              <Inspector onClose={() => setSelected(null)} fn={sel} ix={ix} version={version} onSelect={setSelected} onFocus={focus} />
            ) : (
              <div className="empty-right">
                <div className="big">代码视角</div>
                <p>点击画布上的任意卡片，这里显示它的白话说明、调用关系和源码。</p>
              </div>
            )}
          </section>
        </div>
      ) : (
        <div className="welcome">
          <div className="big">vibec</div>
          <p>画布视角 ⇄ 代码视角。打开 harness 正在写的同一个工程目录。</p>
          <button onClick={pick}>打开工程</button>
        </div>
      )}
    </div>
  );
}
