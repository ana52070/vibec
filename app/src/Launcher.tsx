// 启动器：最近工程 / 打开或初始化工程 / 安装 CLI 和 skill（类似 JetBrains、Obsidian 的欢迎窗口）
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import TitleBar, { Icon } from "./TitleBar";
import { api } from './api';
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
      <button className="lr-x" aria-label={`移除 ${r.name}`} title="从列表移除（不会删除文件）" onClick={(e) => (e.stopPropagation(), onRemove())}>
        ×
      </button>
    </div>
  );
}

/** 初始化：勾选要扫描的子目录 */
function InitPanel({ scan, onCancel, onDone }: { scan: ScanResult; onCancel: () => void; onDone: () => void }) {
  const [on, setOn] = useState<Set<string>>(() => new Set(scan.dirs.filter((d) => !d.excluded).map((d) => d.name)));
  const [libraries, setLibraries] = useState(() => new Set(scan.dirs.filter(d => d.library).map(d => d.name)));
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
    // 默认扫描目录（包括库）都选上时存成全部扫描，以后新增目录也自动包含
    const defaults = scan.dirs.filter((d) => !d.excluded).map((d) => d.name);
    const all = defaults.every((n) => on.has(n)) && scan.dirs.filter((d) => d.excluded).every((d) => !on.has(d.name));
    await launcher.init(scan.path, all ? [] : [...on].filter(n => n !== "."), [...libraries], scan.dirs.filter(d => d.library && !libraries.has(d.name)).map(d => d.name));
    onDone();
  };
  return (
    <div className="lp">
      <div className="lp-h">初始化工程</div>
      <div className="lp-p">{scan.path}</div>
      <p className="lp-t">vibec 会在这个文件夹里建一个 <code>.vibec/</code>，用来放配置、AI 写的白话说明、你的备注和画布布局；给 AI 的规则（SKILL.md）会放在 Git 公共目录的 <code>vibec/</code> 下（非 Git 工程放在 <code>.vibec/</code>）。不会改动源码。选择要扫描的目录，库代码保留解析与跳转：</p>
      <div className="lp-dirs">
        {scan.dirs.length === 0 && <div className="dim">这个文件夹里没有找到 C/C++ 源码</div>}
        {scan.dirs.map((d) => (
          <div key={d.name} className={"sc-init-row " + (d.excluded ? "ex" : "")}>
            <input type="checkbox" aria-label={`扫描 ${d.name}`} checked={on.has(d.name)} onChange={() => toggle(d.name)} />
            <span className="mono">{d.name === "." ? "（根目录下的文件）" : d.name + "/"}</span>
            <em>{d.files} 个文件</em>
            {d.excluded && <em>构建输出，默认不扫描</em>}
            {d.name !== "." && <button type="button" className={libraries.has(d.name) ? "sc-badge" : "sc-toggle"} aria-pressed={libraries.has(d.name)} onClick={() => setLibraries(old => { const next = new Set(old); if (next.has(d.name)) next.delete(d.name); else next.add(d.name); return next; })}>{libraries.has(d.name) ? "库" : "工程代码"}</button>}
            {d.library && <em>{d.reason}，默认不分析</em>}
          </div>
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
      <div className="lt-m">skill 会自动写入 Git 公共目录的 vibec/SKILL.md（非 Git 工程在 .vibec/SKILL.md），不弄脏工作区，不用单独安装。</div>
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
    <TitleBar noMax right={<button className="icon-btn" aria-label="设置（Ctrl+,）" title="设置（Ctrl+,）" onClick={() => void api.openSettings()}>{Icon.settings}</button>} />
    <div className="launcher">
      <aside className="la">
        <h1 className="la-brand">vibec</h1>
        <div className="la-sub">画布 ⇄ 代码，读懂 AI 写的工程</div>
        <button className="btn-primary" onClick={pick}>
          打开工程文件夹…
        </button>
        <div className="la-hint">打开 harness 正在写的那个文件夹。第一次打开会先初始化。</div>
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
            {list.length === 0 && <div className="lm-empty">还没有打开过工程。点击“打开工程文件夹…”开始。</div>}
            <div className="lm-list">
              {list.map((r) => (
                <RecentRow key={r.path} r={r} onOpen={() => (r.initialized ? launcher.openWindow(r.path).catch((e) => setErr(String(e))) : openPath(r.path))} onRemove={() => launcher.remove(r.path).then(load)} />
              ))}
            </div>
          </>
        )}
      </main>
      <footer className="launcher-footer"><ToolsBox /></footer>
    </div>
    </div>
  );
}
