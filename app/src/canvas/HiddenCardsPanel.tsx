import { shortName } from '../api';
import type { HiddenFunctionItem } from './hiddenCards';

interface Props {
  items: HiddenFunctionItem[];
  onRestore: (fnId: string) => void;
  onRestoreAll?: () => void;
}

export default function HiddenCardsPanel({ items, onRestore, onRestoreAll }: Props) {
  return (
    <section className="fw-hidden-panel" aria-label="已隐藏卡片">
      <div className="fw-hidden-head">
        <span>已隐藏卡片</span>
        <span className="fw-ins-badge">{items.length}</span>
        {items.length > 1 && onRestoreAll && (
          <button type="button" className="fw-hidden-all" onClick={onRestoreAll}>
            全部恢复
          </button>
        )}
      </div>
      {items.length ? (
        <ul className="fw-hidden-list">
          {items.map(({ fn, inCurrentPage }) => (
            <li key={fn.id} className="fw-hidden-item">
              <div className="fw-hidden-meta" title={`${fn.name} · ${fn.file}`}>
                <strong>{shortName(fn)}</strong>
                <small>
                  {fn.file}
                  {!inCurrentPage && ' · 其他入口页'}
                </small>
              </div>
              <button
                type="button"
                className="fw-hidden-restore"
                aria-label={`恢复 ${fn.name}`}
                onClick={() => onRestore(fn.id)}
              >
                恢复
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="fw-hidden-empty">暂无已隐藏卡片（右键画布函数卡可隐藏）</p>
      )}
    </section>
  );
}
