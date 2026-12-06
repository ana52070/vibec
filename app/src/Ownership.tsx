import { useEffect, useState } from "react";
import type { Fn, OwnershipEntry, OwnershipLevel, SetOwnershipInput } from "./api";
import {
  OWNERSHIP_DESC,
  OWNERSHIP_LABELS,
  OWNERSHIP_LEVELS,
  formatOwnershipTime,
  ownershipState,
} from "./ownershipModel";

/** 右侧栏「负责」图标：盾牌 + 对勾 */
export const OwnerRailIcon = (
  <svg viewBox="0 0 24 24">
    <path d="M12 3l7 3v6c0 4.5-3 7.8-7 9-4-1.2-7-4.5-7-9V6l7-3Z" />
    <path d="m9 12 2 2 4-4" />
  </svg>
);

export function OwnershipBadge({ fn, entry }: { fn: Pick<Fn, "hash">; entry?: OwnershipEntry }) {
  const { effective, recorded, stale, at } = ownershipState(fn, entry);
  const title = stale
    ? `已失效（原：${OWNERSHIP_LABELS[recorded]}，代码在 ${formatOwnershipTime(at ?? 0)} 之后改过）`
    : `负责状态：${OWNERSHIP_LABELS[effective]}（${OWNERSHIP_DESC[effective]}）`;
  const kind = stale ? "stale" : String(effective);

  return (
    <span className={`own-badge own-lv-${kind}`} title={title} aria-label={title} data-ownership={kind}>
      <svg viewBox="0 0 14 14" width="13" height="13" aria-hidden="true">
        {stale ? (
          <circle cx="7" cy="7" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.6" strokeDasharray="2.8 2" />
        ) : effective === 0 ? (
          <circle cx="7" cy="7" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.5" />
        ) : effective === 1 ? (
          <>
            <circle cx="7" cy="7" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.5" />
            <path d="M7 1.8 A5.2 5.2 0 0 0 7 12.2 Z" fill="currentColor" />
          </>
        ) : effective === 2 ? (
          <circle cx="7" cy="7" r="5.4" fill="currentColor" />
        ) : (
          <>
            <circle cx="7" cy="7" r="5.8" fill="currentColor" />
            <path className="own-check" d="M4.3 7.1 6.2 9l3.6-3.7" fill="none" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
          </>
        )}
      </svg>
    </span>
  );
}

interface SectionProps {
  fn: Fn;
  entry?: OwnershipEntry;
  onSave: (input: SetOwnershipInput) => Promise<void>;
}

export function OwnershipSection({ fn, entry, onSave }: SectionProps) {
  const { effective, recorded, stale, at } = ownershipState(fn, entry);
  const [editingVerify, setEditingVerify] = useState(false);
  const [note, setNote] = useState(entry?.note ?? "");
  const [command, setCommand] = useState(entry?.command ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setEditingVerify(false);
    setNote(entry?.note ?? "");
    setCommand(entry?.command ?? "");
    setError(null);
  }, [fn.id, fn.hash, entry?.at, entry?.level, entry?.note, entry?.command]);

  const submit = async (level: OwnershipLevel, nextNote = "", nextCommand: string | null = null) => {
    setBusy(true);
    setError(null);
    try {
      await onSave({ fnId: fn.id, level, hash: fn.hash, note: nextNote, command: nextCommand });
      setEditingVerify(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSelectLevel = (lv: OwnershipLevel) => {
    setError(null);
    if (lv === 3) {
      setNote(entry?.note ?? "");
      setCommand(entry?.command ?? "");
      setEditingVerify(true);
      return;
    }
    setEditingVerify(false);
    void submit(lv, "", null);
  };

  const handleReconfirm = () => {
    if (!entry) return;
    if (entry.level === 3 && !entry.note?.trim()) {
      setNote("");
      setCommand(entry.command ?? "");
      setEditingVerify(true);
      return;
    }
    void submit(entry.level, entry.note ?? "", entry.command ?? null);
  };

  const submitVerify = (e: React.FormEvent) => {
    e.preventDefault();
    if (!note.trim()) {
      setError("实机验证必须填写验证记录（怎么测的、实测结果）");
      return;
    }
    void submit(3, note.trim(), command.trim() || null);
  };

  const timeText = at ? formatOwnershipTime(at) : "";
  const history = entry?.history ?? [];

  return (
    <section className="own-sec" aria-label="我的确认">
      <div className="own-sec-h">
        <span className="ins-h">我的确认</span>
        <OwnershipBadge fn={fn} entry={entry} />
        <strong className={`own-status-text ${stale ? "stale" : `lv-${effective}`}`}>
          {stale ? `已失效（原：${OWNERSHIP_LABELS[recorded]}）` : OWNERSHIP_LABELS[effective]}
        </strong>
        {timeText && <span className="dim small own-time">{timeText}</span>}
      </div>

      {stale && entry && (
        <div className="own-stale-box" role="status">
          <div className="own-stale-msg">
            已失效（代码在 {timeText || "上次确认"} 之后改过）· 代码已改，需重新确认
          </div>
          {entry.note && <div className="own-stale-old">原记录：{entry.note}</div>}
          {entry.command && <div className="own-stale-old mono">原命令：{entry.command}</div>}
          <button type="button" className="own-reconfirm" disabled={busy} onClick={handleReconfirm}>
            重新确认（{OWNERSHIP_LABELS[entry.level]}）
          </button>
        </div>
      )}

      <div className="own-segments" role="radiogroup" aria-label="设置负责等级">
        {OWNERSHIP_LEVELS.map((lv) => {
          const active = editingVerify ? lv === 3 : !stale && effective === lv;
          return (
            <button
              key={lv}
              type="button"
              role="radio"
              aria-checked={active}
              className={active ? "on" : ""}
              disabled={busy}
              title={OWNERSHIP_DESC[lv]}
              onClick={() => handleSelectLevel(lv)}
            >
              {OWNERSHIP_LABELS[lv]}
            </button>
          );
        })}
      </div>

      {!editingVerify && !stale && effective === 3 && entry && (
        <div className="own-verified-box">
          <div className="own-verified-note">{entry.note}</div>
          {entry.command && <div className="own-verified-cmd mono">$ {entry.command}</div>}
          <button type="button" className="own-edit-btn" disabled={busy} onClick={() => setEditingVerify(true)}>
            编辑验证记录
          </button>
        </div>
      )}

      {editingVerify && (
        <form className="own-verify-form" onSubmit={submitVerify}>
          <label>
            <span>验证记录（必填）</span>
            <textarea
              autoFocus
              placeholder="写明怎么测的、输入条件与实测现象…"
              value={note}
              disabled={busy}
              onChange={(e) => {
                setNote(e.target.value);
                if (error && e.target.value.trim()) setError(null);
              }}
            />
          </label>
          <label>
            <span>关联命令（可选）</span>
            <input
              type="text"
              placeholder="如：ctest -R uart 或终端执行的命令"
              value={command}
              disabled={busy}
              onChange={(e) => setCommand(e.target.value)}
            />
          </label>
          <div className="own-form-actions">
            <button type="submit" className="pri" disabled={busy}>
              {busy ? "保存中…" : "保存实机验证"}
            </button>
            <button type="button" disabled={busy} onClick={() => { setEditingVerify(false); setError(null); }}>
              取消
            </button>
          </div>
        </form>
      )}

      {error && <div className="own-error" role="alert">{error}</div>}

      {history.length > 0 && (
        <details className="own-history">
          <summary>历史记录（{history.length}）</summary>
          <ul>
            {[...history].reverse().map((h, i) => (
              <li key={i}>
                <span>{OWNERSHIP_LABELS[h.level]}</span>
                <span className="dim">{formatOwnershipTime(h.at)}</span>
                {h.note && <span className="own-h-note">{h.note}</span>}
                {h.command && <code className="own-h-cmd">{h.command}</code>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}
