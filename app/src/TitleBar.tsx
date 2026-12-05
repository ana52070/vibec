// 自绘标题栏（窗口无边框）：可拖动区域 + 最小化 / 最大化 / 关闭
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ReactNode } from "react";
import { inTauri } from "./api";

/** 线条图标，风格接近 lucide */
export const Icon = {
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
