// 自绘标题栏（窗口无边框）：可拖动区域 + 最小化 / 最大化 / 关闭
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { inTauri } from "./api";

/** 线条图标，风格接近 lucide */
export const Icon = {
  palette: <svg viewBox="0 0 24 24"><path d="M12 3a9 9 0 1 0 0 18h1a2 2 0 0 0 1-3.7c-1.2-.7-.6-2.3.7-2.3H17a4 4 0 0 0 4-4c0-4.4-4-8-9-8Z"/><path d="M7 10h.01M10 6.5h.01M15 7h.01M18 10.5h.01"/></svg>,
  code: <svg viewBox="0 0 24 24"><path d="m8 6-6 6 6 6m8-12 6 6-6 6m-3-15-2 18"/></svg>,
  folder: <svg viewBox="0 0 24 24"><path d="M3 7V5h7l2 3h9v11H3V7Z"/></svg>,
  grid: <svg viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>,
  chat: <svg viewBox="0 0 24 24"><path d="M21 15a3 3 0 0 1-3 3H8l-5 3V6a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3Z"/><path d="M7 8h10M7 12h7"/></svg>,
  sliders: <svg viewBox="0 0 24 24"><path d="M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10"/><circle cx="9" cy="6" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="9" cy="18" r="2"/></svg>,
  info: <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 11v6m0-10h.01"/></svg>,
  sun: <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/></svg>,
  zoom: <svg viewBox="0 0 24 24"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6M7 10h6m-3-3v6"/></svg>,
  textSize: <svg viewBox="0 0 24 24"><path d="M2 5h12M8 5v15m9-10h6m-3 0v10"/></svg>,
  codeSize: <svg viewBox="0 0 24 24"><path d="M3 4h10M8 4v16m8-11-3 3 3 3m3-6 3 3-3 3"/></svg>,
  font: <svg viewBox="0 0 24 24"><path d="m2 20 6-16 6 16M4 15h8m10 5v-9m0 4a4 4 0 1 0 0 1"/></svg>,
  indent: <svg viewBox="0 0 24 24"><path d="M3 4h18M10 9h11M10 15h11M3 20h18m0-12 4 4-4 4"/></svg>,
  wrap: <svg viewBox="0 0 24 24"><path d="M3 5h18M3 10h14a4 4 0 0 1 0 8h-5m3-3-3 3 3 3M3 16h4"/></svg>,
  annotation: <svg viewBox="0 0 24 24"><path d="M4 3h16v14H9l-5 4V3Zm4 5h8m-8 4h5"/></svg>,
  activeLine: <svg viewBox="0 0 24 24"><path d="M4 5h16M4 19h16"/><rect x="3" y="9" width="18" height="6" rx="1"/></svg>,
  save: <svg viewBox="0 0 24 24"><path d="M4 3h13l4 4v14H3V3Zm3 0v6h9V3M7 21v-8h10v8"/></svg>,
  encoding: <svg viewBox="0 0 24 24"><path d="M14 3H4v18h16V9l-6-6v6h6M7 13h10m-10 4h7"/></svg>,
  exclude: <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="m6 6 12 12"/></svg>,
  columns: <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16m6-16v16"/></svg>,
  rows: <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 15h18"/></svg>,
  detail: <svg viewBox="0 0 24 24"><rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 7h8m-8 5h8m-8 5h4"/></svg>,
  review: <svg viewBox="0 0 24 24"><path d="M9 6h11M9 12h11M9 18h11M3 6l1.5 1.5L7 5M3 12l1.5 1.5L7 11M3 18l1.5 1.5L7 17"/></svg>,
  checks: <svg viewBox="0 0 24 24"><path d="M12 3 4 6v6c0 5 3.4 8.7 8 10 4.6-1.3 8-5 8-10V6l-8-3Z"/><path d="M12 8v5m0 3h.01"/></svg>,
  request: <svg viewBox="0 0 24 24"><path d="M14 3H6v18h12V7l-4-4Z"/><path d="M14 3v4h4M12 11v6M9 14h6"/></svg>,
  pen: <svg viewBox="0 0 24 24"><path d="m15 4 5 5M3 21l2-7L17 2l5 5L10 19l-7 2Z"/></svg>,
  link: <svg viewBox="0 0 24 24"><path d="m10 14 4-4m-6 6-2 2a4 4 0 0 1-6-6l4-4a4 4 0 0 1 6 0m4 0 2-2a4 4 0 0 1 6 6l-4 4a4 4 0 0 1-6 0" transform="translate(1 0)"/></svg>,
  window: <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M6 6.5h.01m3 0h.01"/></svg>,
  tabs: <svg viewBox="0 0 24 24"><path d="M3 8h7l2 3h9v10H3V8Zm2-4h14v4"/></svg>,
  terminal: <svg viewBox="0 0 24 24"><rect x="2" y="3" width="20" height="18" rx="2"/><path d="m6 8 4 4-4 4m7 0h5"/></svg>,
  settings: (
    <svg viewBox="0 0 24 24"><path d="m9 3-.7 2.2-2 .9-2.1-.5-2 3.4 1.5 1.7v2.6L2.2 15l2 3.4 2.1-.5 2 .9L9 21h4l.7-2.2 2-.9 2.1.5 2-3.4-1.5-1.7v-2.6L19.8 9l-2-3.4-2.1.5-2-.9L13 3z"/><circle cx="11" cy="12" r="3"/></svg>
  ),
  left: (
    <svg viewBox="0 0 24 24">
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M9 4v16" />
    </svg>
  ),
  right: (
    <svg viewBox="0 0 24 24">
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M15 4v16" />
    </svg>
  ),
  branch: (
    <svg viewBox="0 0 24 24">
      <circle cx="6" cy="6" r="2.2" />
      <circle cx="6" cy="18" r="2.2" />
      <circle cx="18" cy="8" r="2.2" />
      <path d="M6 8.2v7.6M18 10.2c0 4-6 3-11 6" />
    </svg>
  ),
  home: (
    <svg viewBox="0 0 24 24">
      <path d="M4 11l8-6 8 6v8a1 1 0 0 1-1 1h-4v-5h-6v5H5a1 1 0 0 1-1-1z" />
    </svg>
  ),
  refresh: (
    <svg viewBox="0 0 24 24">
      <path d="M20 11a8 8 0 1 0-2.3 5.7M20 5v6h-6" />
    </svg>
  ),
  doc: (
    <svg viewBox="0 0 24 24">
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5M9 13h6M9 17h6" />
    </svg>
  ),
  commit: (
    <svg viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="3.2" />
      <path d="M3 12h5.8M15.2 12H21" />
    </svg>
  ),
  diff: (
    <svg viewBox="0 0 24 24">
      <path d="M12 4v8M8 8h8M8 19h8" />
    </svg>
  ),
  back: (
    <svg viewBox="0 0 24 24">
      <path d="M15 6l-6 6 6 6" />
    </svg>
  ),
};

function WinControls({ noMax }: { noMax?: boolean }) {
  if (!inTauri) return null;
  const w = getCurrentWindow();
  return (
    <div className="winctl">
      <button title="最小化" onClick={() => w.minimize()}>
        <svg viewBox="0 0 12 12">
          <path d="M2 6h8" />
        </svg>
      </button>
      {!noMax && (
        <button title="最大化 / 还原" onClick={() => w.toggleMaximize()}>
          <svg viewBox="0 0 12 12">
            <rect x="2.5" y="2.5" width="7" height="7" />
          </svg>
        </button>
      )}
      <button title="关闭" className="close" onClick={() => w.close()}>
        <svg viewBox="0 0 12 12">
          <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
        </svg>
      </button>
    </div>
  );
}

export default function TitleBar({ children, right, noMax }: { children?: ReactNode; right?: ReactNode; noMax?: boolean }) {
  return (
    <header className={`titlebar ${noMax ? "nomax" : ""}`} data-tauri-drag-region>
      {children}
      <div className="tb-drag" data-tauri-drag-region />
      {right}
      <WinControls noMax={noMax} />
    </header>
  );
}
