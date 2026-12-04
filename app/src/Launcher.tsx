// 启动器：最近工程 / 打开或初始化工程 / 安装 CLI 和 skill（类似 JetBrains、Obsidian 的欢迎窗口）
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import TitleBar from "./TitleBar";
import { inTauri, launcher, type Brief, type RecentItem, type ScanResult, type Tools } from "./api";

function ago(sec: number): string {
  const d = Date.now() / 1000 - sec;
  if (d < 3600) return "刚刚";
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  if (d < 86400 * 30) return `${Math.floor(d / 86400)} 天前`;
  return new Date(sec * 1000).toLocaleDateString();
}

function RecentRow({ r, onOpen, onRemove }: { r: RecentItem; onOpen: () => void; onRemove: () => void }) {
  const [b, setB] = useState<Brief | null>(null);
  const [bad, setBad] = useState(false);
  useEffect(() => {
    if (r.exists && r.initialized) launcher.brief(r.path).then(setB, () => setBad(true));
  }, [r]);
  const cov = b && b.total ? Math.round((100 * b.fresh) / b.total) : 0;
  return (
    <div className={`lr ${r.exists ? "" : "gone"}`} onClick={() => r.exists && onOpen()} title={r.path}>
      <div className="lr-ic">{r.name.slice(0, 1).toUpperCase()}</div>
      <div className="lr-m">
        <div className="lr-n">
          {r.name}
          <span>{ago(r.opened)}</span>
        </div>
        <div className="lr-p">{r.path}</div>
        <div className="lr-b">
          {!r.exists ? (
            "文件夹不存在了"
          ) : !r.initialized ? (
            "还没初始化"
          ) : b ? (
            <>
              <span>{b.threads} 个线程</span>
              <span>{b.total} 个函数</span>
              <span className="lr-cov">
                <i style={{ width: `${cov}%` }} />
              </span>
              <span>已说明 {b.fresh}</span>
              {b.stale > 0 && <span className="red">待重读 {b.stale}</span>}
            </>
          ) : bad ? (
            "解析失败"
          ) : (
            "解析中…"
          )}
        </div>
      </div>
      <button className="lr-x" title="从列表移除（不会删除文件）" onClick={(e) => (e.stopPropagation(), onRemove())}>
        ×
      </button>
    </div>
  );
}

/** 初始化：勾选要扫描的子目录 */
function InitPanel({ scan, onCancel, onDone }: { scan: ScanResult; onCancel: () => void; onDone: () => void }) {
  const [on, setOn] = useState<Set<string>>(() => new Set(scan.dirs.filter((d) => !d.excluded).map((d) => d.name)));
  const [busy, setBusy] = useState(false);
  const total = scan.dirs.filter((d) => on.has(d.name)).reduce((s, d) => s + d.files, 0);
  const toggle = (n: string) =>
    setOn((s) => {
      const x = new Set(s);
      if (x.has(n)) x.delete(n);
      else x.add(n);
      return x;
    });
  const go = async () => {
    setBusy(true);
    // 默认勾选（全部非第三方目录 + 根目录文件）都选上 → 存成“全部扫描”，以后新加的目录也会自动包含
    const defaults = scan.dirs.filter((d) => !d.excluded).map((d) => d.name);
    const all = defaults.every((n) => on.has(n)) && scan.dirs.filter((d) => d.excluded).every((d) => !on.has(d.name));
    await launcher.init(scan.path, all ? [] : [...on].filter((n) => n !== "."));
    onDone();
  };
  return (
    <div className="lp">
      <div className="lp-h">初始化工程</div>
      <div className="lp-p">{scan.path}</div>
      <p className="lp-t">vibec 会在这个文件夹里建一个 <code>.vibec/</code>，用来放 AI 写的白话说明、你的备注和画布布局。不会改动源码。选择要分析的目录：</p>
      <div className="lp-dirs">
        {scan.dirs.length === 0 && <div className="dim">这个文件夹里没有找到 C/C++ 源码</div>}
        {scan.dirs.map((d) => (
          <label key={d.name} className={d.excluded ? "ex" : ""}>
            <input type="checkbox" checked={on.has(d.name)} onChange={() => toggle(d.name)} />
            <span className="mono">{d.name === "." ? "（根目录下的文件）" : d.name + "/"}</span>
            <em>{d.files} 个文件</em>
            {d.excluded && <em>第三方 / 构建输出，默认不分析</em>}
          </label>
        ))}
      </div>
      <div className="lp-f">
        <span className="dim">共 {total} 个文件</span>
        <button onClick={onCancel}>取消</button>
        <button className="pri" disabled={busy || total === 0} onClick={go}>
          {busy ? "正在初始化…" : "初始化并打开"}
        </button>
      </div>
    </div>
  );
}

function ToolsBox() {
  const [t, setT] = useState<Tools | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const refresh = () => launcher.tools().then(setT);
  useEffect(() => {
    refresh();
  }, []);
  if (!t) return null;
  const run = async (f: () => Promise<string>, ok: string) => {
    try {
      await f();
      setMsg(ok);
      refresh();
    } catch (e) {
      setMsg(String(e));
    }
  };
  return (
    <div className="lt">
      <div className="lt-h">接入 AI（harness）</div>
      <div className="lt-r">
        <i className={t.skillCurrent ? "ok" : t.skillInstalled ? "warn" : ""} />
        <span>Claude Code skill</span>
        <button onClick={() => run(launcher.installSkill, "skill 已写入 " + t.skillPath)} title={t.skillPath}>
          {t.skillCurrent ? "重新安装" : t.skillInstalled ? "更新" : "安装"}
        </button>
      </div>
      <div className="lt-r">
        <i className={t.cliOnPath ? "ok" : ""} />
        <span>vibec 命令行</span>
        {t.cliOnPath ? (
          <span className="dim">已可用</span>
        ) : t.cliDir ? (
          <button onClick={() => run(launcher.installCli, "已加入用户 PATH，重新打开终端 / harness 后生效")} title={`把 ${t.cliDir} 加入当前用户的 PATH`}>
            加入 PATH
          </button>
        ) : (
          <span className="dim">开发模式</span>
        )}
      </div>
      {msg && <div className="lt-m">{msg}</div>}
    </div>
  );
}

export default function Launcher() {
  const [list, setList] = useState<RecentItem[]>([]);
  const [scan, setScan] = useState<ScanResult | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () => launcher.recent().then(setList);
  useEffect(() => {
    load();
  }, []);

  const openPath = async (path: string) => {
    setErr(null);
    try {
      const s = await launcher.scan(path);
      if (s.initialized) await launcher.openWindow(s.path);
      else setScan(s);
    } catch (e) {
      setErr(String(e));
    }
  };
  const pick = async () => {
    const dir = inTauri ? await open({ directory: true, multiple: false, title: "选择工程文件夹" }) : "D:/work/new_project";
    if (typeof dir === "string") openPath(dir);
  };

  return (
    <div className="launcher-wrap">
    <TitleBar noMax />
    <div className="launcher">
      <aside className="la">
        <div className="la-brand">vibec</div>
        <div className="la-sub">画布 ⇄ 代码，读懂 AI 写的工程</div>
        <button className="pri" onClick={pick}>
          打开工程文件夹…
        </button>
        <div className="la-hint">打开 harness 正在写的那个文件夹。第一次打开会先初始化。</div>
        <ToolsBox />
      </aside>
      <main className="lm">
        {err && (
          <div className="error" onClick={() => setErr(null)}>
            {err}
          </div>
        )}
        {scan ? (
          <InitPanel scan={scan} onCancel={() => setScan(null)} onDone={() => launcher.openWindow(scan.path).catch((e) => setErr(String(e)))} />
        ) : (
          <>
            <div className="lm-h">最近的工程</div>
            {list.length === 0 && <div className="lm-empty">还没有打开过工程。点左边“打开工程文件夹…”开始。</div>}
            <div className="lm-list">
              {list.map((r) => (
                <RecentRow key={r.path} r={r} onOpen={() => (r.initialized ? launcher.openWindow(r.path).catch((e) => setErr(String(e))) : openPath(r.path))} onRemove={() => launcher.remove(r.path).then(load)} />
              ))}
            </div>
          </>
        )}
      </main>
    </div>
    </div>
  );
}
