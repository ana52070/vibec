import type { Fn } from "./api";

/** 画布卡片上的弱过期与间接调用提示标 */
export function CardStaleHints({ fn }: { fn: Fn }) {
  const suspect = fn.suspect ?? [];
  const indirect = fn.indirect ?? [];
  if (!suspect.length && !indirect.length) return null;
  const suspectTip = `依赖已变化，说明可能不再准确：\n${suspect.map((r) => `· ${r}`).join("\n")}`;
  const indirectTip = `这些调用目标无法静态确定，图上没有画出，请看代码：\n${indirect.map((c) => `L${c.line}: ${c.text}`).join("\n")}`;
  return (
    <div className="sh-card-row">
      {suspect.length > 0 && (
        <span className="sh-pill sh-suspect" title={suspectTip}>
          可能过期
        </span>
      )}
      {indirect.length > 0 && (
        <span className="sh-pill sh-indirect" title={indirectTip}>
          ⤳ {indirect.length} 处间接调用
        </span>
      )}
    </div>
  );
}

/** 详情与逻辑视图：依赖变化导致的“可能过期”原因列表 */
export function SuspectSection({ fn }: { fn: Fn }) {
  const suspect = fn.suspect ?? [];
  if (!suspect.length) return null;
  return (
    <div className="sh-suspect-box">
      <div className="sh-suspect-h">可能过期 · 以下依赖在写说明后有变化</div>
      <ul className="sh-suspect-list">
        {suspect.map((reason, i) => (
          <li key={i}>{reason}</li>
        ))}
      </ul>
    </div>
  );
}

/** 详情与逻辑视图：未解析的间接调用列表（点击跳到行） */
export function IndirectSection({
  fn,
  onJump,
  onHover,
}: {
  fn: Fn;
  onJump?: (line: number) => void;
  onHover?: (line: number | null) => void;
}) {
  const indirect = fn.indirect ?? [];
  if (!indirect.length) return null;
  return (
    <div className="sh-indirect-box">
      <div className="sh-indirect-h">
        <span>间接调用 {indirect.length}</span>
        <span className="sh-indirect-note">目标无法静态确定，图上未画出</span>
      </div>
      <div className="sh-indirect-list">
        {indirect.map((c, i) => (
          <button
            key={`${c.line}:${i}`}
            type="button"
            className="sh-indirect-item"
            title={`这些调用目标无法静态确定，图上没有画出，请看代码（点击跳到第 ${c.line} 行）`}
            onClick={() => onJump?.(c.line)}
            onMouseEnter={() => onHover?.(c.line)}
            onMouseLeave={() => onHover?.(null)}
          >
            <span className="sh-indirect-ic">⤳</span>
            <code className="sh-indirect-code">{c.text}</code>
            <span className="sh-indirect-ln">L{c.line}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
