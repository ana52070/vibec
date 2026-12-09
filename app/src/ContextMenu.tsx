// 共用右键菜单（仿 VS Code）：资源管理器、标签页、画布卡片都用它
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

export type MenuItem =
  | { label: string; onClick: () => void; hint?: string; disabled?: boolean; danger?: boolean; /** 左侧图标，用 menuIcons.tsx 的 MI.xxx */ icon?: ReactNode; /** 有子菜单时显示 › */ submenu?: boolean }
  | "-";

export interface MenuState {
  x: number;
  y: number;
  items: MenuItem[];
}

/** 用法：const [menu, setMenu] = useState<MenuState | null>(null); … {menu && <ContextMenu {...menu} onClose={() => setMenu(null)} />} */
export default function ContextMenu({ x, y, items, onClose, portalRoot = document.body }: MenuState & { onClose: () => void; portalRoot?: HTMLElement }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });
  // 贴边时往回收，保证菜单完整显示
  useLayoutEffect(() => {
    const r = ref.current?.getBoundingClientRect();
    if (!r) return;
    setPos({ x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)) });
  }, [x, y]);
  useEffect(() => {
    const down = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("mousedown", down, true);
    window.addEventListener("keydown", key, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [onClose]);
  // 挂到 body 上，避免被所在容器的布局（如 .center > * 的 flex）影响
  return createPortal(
    <div ref={ref} className="ctxm" style={{ left: pos.x, top: pos.y }} role="menu" onContextMenu={(e) => e.preventDefault()}>
      {items.map((it, i) =>
        it === "-" ? (
          <div key={i} className="ctxm-sep" />
        ) : (
          <button
            key={i}
            role="menuitem"
            className={`ctxm-item ${it.danger ? "ctxm-danger" : ""}`}
            disabled={it.disabled}
            onClick={() => { onClose(); it.onClick(); }}
          >
            <span className="ctxm-ic">{it.icon}</span>
            <span className="ctxm-l">{it.label}</span>
            {it.hint && <kbd>{it.hint}</kbd>}
            {it.submenu && <span className="ctxm-sub">›</span>}
          </button>
        ),
      )}
    </div>,
    portalRoot,
  );
}
