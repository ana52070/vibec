import { useEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";

type Side = "left" | "right";
const limits = { left: { min: 180, max: 560, initial: 264 }, right: { min: 300, max: 900, initial: 460 } };
const key = (side: Side) => `vibec.${side}W`;

export function sidebarWidth(side: Side, value: unknown): number {
  const { min, max, initial } = limits[side];
  if (value === null || value === undefined || value === "") return initial;
  const n = Number(value);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : initial;
}

function loadWidth(side: Side) {
  try { return sidebarWidth(side, localStorage.getItem(key(side))); }
  catch { return limits[side].initial; }
}

export function useSidebarResize() {
  const [widths, setWidths] = useState(() => ({ left: loadWidth("left"), right: loadWidth("right") }));
  const [dragging, setDragging] = useState<Side | null>(null);
  const drag = useRef<{ side: Side; x: number; width: number } | null>(null);
  const setWidth = (side: Side, value: number) => {
    const width = sidebarWidth(side, value);
    setWidths((old) => ({ ...old, [side]: width }));
  };
  useEffect(() => {
    for (const side of ["left", "right"] as const) {
      try { localStorage.setItem(key(side), String(widths[side])); } catch { /* 存储不可用时仍可拖动 */ }
    }
  }, [widths]);
  useEffect(() => {
    if (!dragging) return;
    const cursor = document.body.style.cursor;
    const userSelect = document.body.style.userSelect;
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    return () => { document.body.style.cursor = cursor; document.body.style.userSelect = userSelect; };
  }, [dragging]);
  const finish = () => { drag.current = null; setDragging(null); };
  return {
    style: { "--lw": `${widths.left}px`, "--rw": `${widths.right}px` } as CSSProperties,
    className: dragging ? "rz-dragging" : "",
    props: (side: Side) => ({
      side,
      width: widths[side],
      active: dragging === side,
      onPointerDown: (e: ReactPointerEvent<HTMLDivElement>) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        const actual = e.currentTarget.parentElement?.querySelector(`.pane-${side}`)?.getBoundingClientRect().width;
        drag.current = { side, x: e.clientX, width: actual ?? widths[side] };
        setDragging(side);
      },
      onPointerMove: (e: ReactPointerEvent<HTMLDivElement>) => {
        const start = drag.current;
        if (start?.side === side) setWidth(side, start.width + (e.clientX - start.x) * (side === "left" ? 1 : -1));
      },
      onPointerUp: finish,
      onPointerCancel: finish,
      onLostPointerCapture: finish,
      onDoubleClick: () => setWidth(side, limits[side].initial),
      onKeyDown: (e: React.KeyboardEvent<HTMLDivElement>) => {
        if (e.key === "Home") { e.preventDefault(); setWidth(side, limits[side].initial); }
        if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
          e.preventDefault();
          setWidth(side, widths[side] + (e.key === "ArrowRight" ? 10 : -10) * (side === "left" ? 1 : -1));
        }
      },
    }),
  };
}

type ResizerProps = ReturnType<ReturnType<typeof useSidebarResize>["props"]>;
export function Resizer({ side, width, active, ...events }: ResizerProps | (Omit<ResizerProps, "side"> & { side: "bottom" })) {
  return <div {...events} role="separator" tabIndex={0} aria-label={side === "bottom" ? "调整终端高度" : side === "left" ? "调整左侧栏宽度" : "调整右侧栏宽度"}
    aria-orientation={side === "bottom" ? "horizontal" : "vertical"} aria-valuemin={side === "bottom" ? 120 : limits[side].min} aria-valuemax={side === "bottom" ? 700 : limits[side].max} aria-valuenow={width}
    className={`rz-handle rz-${side}${active ? " rz-active" : ""}`} title={side === "bottom" ? "拖动调整高度，双击恢复默认" : "拖动调宽，双击恢复默认"} />;
}
