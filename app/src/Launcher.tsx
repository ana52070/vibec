// 启动器：Obsidian 风格双栏布局（左侧最近工程列表 / 右侧品牌与操作卡片 / 极简右上角窗口控制）
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { Icon } from "./TitleBar";
import { api, inTauri, launcher, type Brief, type RecentItem, type ScanResult, type Tools } from "./api";
import ContextMenu, { type MenuState } from "./ContextMenu";
import { MI } from "./menuIcons";
import vibecIcon from "../src-tauri/icons/128x128.png";

function ago(sec: number): string {
  const d = Date.now() / 1000 - sec;
  if (d < 3600) return "刚刚";
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  if (d < 86400 * 30) return `${Math.floor(d / 86400)} 天前`;
  return new Date(sec * 1000).toLocaleDateString();
}

function RecentRow({
  r,
  onOpen,
  onReveal,
  onRemove,
  onMenu,
}: {
  r: RecentItem;
  onOpen: () => void;
  onReveal: () => void;
  onRemove: () => void;
  onMenu: (menu: MenuState) => void;
}) {
  const [b, setB] = useState<Brief | null>(null);
  const [bad, setBad] = useState(false);
  useEffect(() => {
    setB(null);
    setBad(false);
    if (r.exists && r.initialized) launcher.brief(r.path).then(setB, () => setBad(true));
  }, [r]);
  const cov = b && b.total ? Math.round((100 * b.fresh) / b.total) : 0;

  const openMenu = (x: number, y: number) => {
    onMenu({
      x,
      y,
      items: [
        { label: "打开工程", icon: MI.open, disabled: !r.exists, onClick: onOpen },
        { label: "在文件资源管理器中显示", icon: MI.reveal, disabled: !r.exists, onClick: onReveal },
        "-",
        { label: "从最近列表移除", icon: MI.trash, danger: true, onClick: onRemove },
      ],
    });
  };

  return (
    <div
      role="button"
      tabIndex={r.exists ? 0 : -1}
      className={`ob-item ${r.exists ? "" : "gone"}`}
      title={r.path}
      onClick={() => r.exists && onOpen()}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && r.exists) {
          e.preventDefault();
          onOpen();
        }
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        openMenu(e.clientX, e.clientY);
      }}
    >
      <div className="ob-item-main">
        <div className="ob-item-top">
          <strong className="ob-item-name">{r.name}</strong>
          <span className="ob-item-time">{ago(r.opened)}</span>
        </div>
        <div className="ob-item-path">{r.path}</div>
        <div className={`ob-item-meta ${!r.exists ? "ob-meta-warn" : ""}`}>
          {!r.exists ? (
            "文件夹不存在"
          ) : !r.initialized ? (
            "待初始化"
          ) : b ? (
            <>
              <span>{b.threads} 线程 · {b.total} 函数 · {cov}%</span>
              {b.stale > 0 && <span className="ob-meta-warn">· {b.stale} 待重读</span>}
            </>
          ) : bad ? (
            "解析失败"
          ) : (
            "解析中…"
          )}
        </div>
      </div>
      <button
        type="button"
        className="ob-item-more"
        aria-label={`${r.name} 更多操作`}
        title="更多操作"
        onClick={(e) => {
          e.stopPropagation();
          const rect = e.currentTarget.getBoundingClientRect();
          openMenu(rect.right - 4, rect.bottom + 4);
        }}
      >
        ⋮
      </button>
    </div>
  );
}

/** 初始化：勾选要扫描的子目录 */
function InitPanel({ scan, onCancel, onDone }: { scan: ScanResult; onCancel: () => void; onDone: () => void }) {
  const [on, setOn] = useState<Set<string>>(() => new Set(scan.dirs.filter((d) => !d.excluded).map((d) => d.name)));
  const [libraries, setLibraries] = useState(() => new Set(scan.dirs.filter((d) => d.library).map((d) => d.name)));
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
    try {
      const defaults = scan.dirs.filter((d) => !d.excluded).map((d) => d.name);
      const all = defaults.every((n) => on.has(n)) && scan.dirs.filter((d) => d.excluded).every((d) => !on.has(d.name));
      await launcher.init(
        scan.path,
        all ? [] : [...on].filter((n) => n !== "."),
        [...libraries],
        scan.dirs.filter((d) => d.library && !libraries.has(d.name)).map((d) => d.name),
      );
      onDone();
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="lp ob-init">
      <div className="lp-h">初始化工程</div>
      <div className="lp-p">{scan.path}</div>
      <p className="lp-t">
        vibec 会在这个文件夹里建一个 <code>.vibec/</code>，用来放配置、AI 写的白话说明、你的备注和画布布局；给 AI 的规则（SKILL.md）会放在 Git 公共目录的 <code>vibec/</code> 下（非 Git 工程放在 <code>.vibec/</code>）。不会改动源码。选择要扫描的目录，库代码保留解析与跳转：
      </p>
      <div className="lp-dirs">
        {scan.dirs.length === 0 && <div className="dim">这个文件夹里没有找到 C/C++ 源码</div>}
        {scan.dirs.map((d) => (
          <div key={d.name} className={"sc-init-row " + (d.excluded ? "ex" : "")}>
            <input type="checkbox" aria-label={`扫描 ${d.name}`} checked={on.has(d.name)} onChange={() => toggle(d.name)} />
            <span className="mono">{d.name === "." ? "（根目录下的文件）" : d.name + "/"}</span>
            <em>{d.files} 个文件</em>
            {d.excluded && <em>构建输出，默认不扫描</em>}
            {d.name !== "." && (
              <button
                type="button"
                className={libraries.has(d.name) ? "sc-badge" : "sc-toggle"}
                aria-pressed={libraries.has(d.name)}
                onClick={() =>
                  setLibraries((old) => {
                    const next = new Set(old);
                    if (next.has(d.name)) next.delete(d.name);
                    else next.add(d.name);
                    return next;
                  })
                }
              >
                {libraries.has(d.name) ? "库" : "工程代码"}
              </button>
            )}
            {d.library && <em>{d.reason}，默认不分析</em>}
          </div>
        ))}
      </div>
      <div className="lp-f">
        <span className="dim">共 {total} 个文件</span>
        <button type="button" onClick={onCancel}>
          取消
        </button>
        <button type="button" className="btn-primary" disabled={busy || total === 0} onClick={go}>
          {busy ? "正在初始化…" : "初始化并打开"}
        </button>
      </div>
    </div>
  );
}

export default function Launcher() {
  const [list, setList] = useState<RecentItem[]>([]);
  const [scan, setScan] = useState<ScanResult | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [tools, setTools] = useState<Tools | null>(null);
  const [cliMsg, setCliMsg] = useState<string | null>(null);
  const [installingCli, setInstallingCli] = useState(false);

  const load = () => launcher.recent().then(setList, (e) => setErr(String(e)));
  const refreshTools = () => launcher.tools().then(setTools, () => {});
  useEffect(() => {
    void load();
    void refreshTools();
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
    if (typeof dir === "string") void openPath(dir);
  };

  const installCli = async () => {
    setInstallingCli(true);
    setCliMsg(null);
    try {
      await launcher.installCli();
      setCliMsg("已加入用户 PATH，重新打开终端 / harness 后生效");
      void refreshTools();
    } catch (e) {
      setCliMsg(String(e));
    } finally {
      setInstallingCli(false);
    }
  };

  const win = inTauri ? getCurrentWindow() : null;

  return (
    <div className="ob-launcher">
      <div className="ob-drag" data-tauri-drag-region />
      <div className="ob-winctl">
        <button type="button" className="ob-win-btn" aria-label="设置（Ctrl+,）" title="偏好设置（Ctrl+,）" onClick={() => void api.openSettings()}>
          {Icon.settings}
        </button>
        {win && (
          <>
            <button type="button" className="ob-win-btn" aria-label="最小化" title="最小化" onClick={() => void win.minimize()}>
              <svg viewBox="0 0 12 12">
                <path d="M2 6h8" />
              </svg>
            </button>
            <button type="button" className="ob-win-btn close" aria-label="关闭" title="关闭" onClick={() => void win.close()}>
              <svg viewBox="0 0 12 12">
                <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
              </svg>
            </button>
          </>
        )}
      </div>

      <aside className="ob-side">
        <div className="ob-side-head" data-tauri-drag-region>
          <span>最近的工程</span>
          {list.length > 0 && <small>{list.length}</small>}
        </div>
        <div className="ob-recents">
          {list.length === 0 ? (
            <div className="ob-empty">还没有打开过工程。点击右侧“打开”开始。</div>
          ) : (
            list.map((r) => (
              <RecentRow
                key={r.path}
                r={r}
                onOpen={() => {
                  if (r.initialized) void launcher.openWindow(r.path).catch((e) => setErr(String(e)));
                  else void openPath(r.path);
                }}
                onReveal={() => void launcher.reveal(r.path).catch((e) => setErr(String(e)))}
                onRemove={() => void launcher.remove(r.path).then(load, (e) => setErr(String(e)))}
                onMenu={setMenu}
              />
            ))
          )}
        </div>
      </aside>

      <main className="ob-main">
        {err && (
          <div className="error ob-err" role="alert" onClick={() => setErr(null)}>
            {err}
          </div>
        )}
        {scan ? (
          <div className="ob-init-wrap">
            <InitPanel scan={scan} onCancel={() => setScan(null)} onDone={() => void launcher.openWindow(scan.path).catch((e) => setErr(String(e)))} />
          </div>
        ) : (
          <div className="ob-home">
            <div className="ob-brand">
              <img className="ob-logo" src={vibecIcon} alt="vibec" />
              <div className="ob-title-row">
                <h1>vibec</h1>
                <span className="ob-ver">v0.2.0</span>
              </div>
              <p className="ob-sub">画布 ⇄ 代码，读懂并协作演进 AI 写的工程</p>
            </div>

            <div className="ob-card">
              <div className="ob-action">
                <div className="ob-action-info">
                  <strong>打开本地工程</strong>
                  <span>打开本地代码目录或 harness 正在开发的工程</span>
                </div>
                <button type="button" className="btn-primary" onClick={pick}>
                  打开
                </button>
              </div>

              <div className="ob-action">
                <div className="ob-action-info">
                  <strong>接入 AI 命令行</strong>
                  <span>把 vibec 加入用户 PATH 供外部 harness 调用</span>
                  {cliMsg && <p className="ob-cli-msg">{cliMsg}</p>}
                </div>
                {!tools ? (
                  <button type="button" disabled>
                    检测中…
                  </button>
                ) : tools.cliOnPath ? (
                  <button type="button" className="ob-ready" disabled>
                    已就绪
                  </button>
                ) : tools.cliDir ? (
                  <button type="button" disabled={installingCli} title={`把 ${tools.cliDir} 加入当前用户的 PATH`} onClick={() => void installCli()}>
                    {installingCli ? "加入中…" : "加入 PATH"}
                  </button>
                ) : (
                  <button type="button" disabled>
                    开发模式
                  </button>
                )}
              </div>

              <div className="ob-action">
                <div className="ob-action-info">
                  <strong>偏好设置</strong>
                  <span>外观主题、编辑器、AI 模型与提示词配置</span>
                </div>
                <button type="button" onClick={() => void api.openSettings()}>
                  设置
                </button>
              </div>
            </div>
          </div>
        )}
      </main>

      {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />}
    </div>
  );
}
