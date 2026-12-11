import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { shortName, type Block, type Fn, type ProjectView, type SmallPr } from '../api';
import type { ReconcileColor } from '../canvas/draftModel';
import Framework from '../canvas/Framework';
import { pageForFunction, programPages, type PageState } from '../canvas/programPages';
import {
  countReviewLayoutEdits,
  projectWithReviewLayout,
  readReviewLayout,
  reviewHidden,
  updateReviewEdgeSides,
  updateReviewPage,
  writeReviewLayout,
  type ReviewLayoutPatch,
} from './reviewLayout';

interface Props {
  snapshot: ProjectView;
  baseline: ProjectView;
  pr: SmallPr;
  preferredPage?: string | null;
  highlightedIds: ReadonlySet<string>;
  colors?: Record<string, ReconcileColor>;
  loadBlocks: (fn: Fn) => Promise<Block[]>;
  editable: boolean;
  onClose: (pageKey?: string) => void;
}

export default function ReviewLayoutEditor({
  snapshot,
  baseline,
  pr,
  preferredPage,
  highlightedIds,
  colors,
  loadBlocks,
  editable,
  onClose,
}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [initial] = useState(() => (editable ? readReviewLayout(baseline.root, pr.id, pr.head) : {}));
  const patch = useRef(initial);
  const [project] = useState(() => (editable ? projectWithReviewLayout(snapshot, baseline, initial) : snapshot));
  const pages = useMemo(() => programPages(project), [project]);
  const [pageKey, setPageKey] = useState<string | undefined>(() =>
    (preferredPage && pages.some(page => page.key === preferredPage) ? preferredPage : undefined)
    ?? [...highlightedIds].map(id => pageForFunction(pages, id)).find(Boolean)?.key
    ?? pages[0]?.key,
  );
  const [hidden, setHidden] = useState(() => (editable ? reviewHidden(baseline, initial) : new Set<string>()));
  const [editCount, setEditCount] = useState(() => countReviewLayoutEdits(initial));
  const [saved, setSaved] = useState('');

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  const save = useCallback((next: ReviewLayoutPatch) => {
    if (next === patch.current) return;
    try {
      writeReviewLayout(baseline.root, pr.id, pr.head, next);
      patch.current = next;
      setEditCount(countReviewLayoutEdits(next));
      setSaved('审查布局已暂存，合并 PR 后写入工程');
    } catch {
      setSaved('无法保存审查布局，请检查本地存储。');
    }
  }, [baseline.root, pr.id, pr.head]);

  const onPageChange = useCallback((key: string, before: PageState, next: PageState) => {
    save(updateReviewPage(patch.current, key, before, next));
  }, [save]);

  const onEdgeSidesChange = useCallback((before: Record<string, [number, number]>, next: Record<string, [number, number]>) => {
    save(updateReviewEdgeSides(patch.current, before, next));
  }, [save]);

  const changeHidden = (ids: string[], hide: boolean) => {
    if (!ids.length) return;
    const nextHidden = { ...patch.current.hidden };
    for (const id of ids) nextHidden[id] = hide;
    save({ ...patch.current, hidden: nextHidden });
    setHidden(reviewHidden(baseline, patch.current));
  };

  const hiddenFns = useMemo(() => project.functions.filter(fn => hidden.has(fn.id)), [project.functions, hidden]);

  return (
    <dialog
      className="lp-review-layout"
      ref={dialog}
      aria-labelledby="lp-review-layout-title"
      onClose={() => onClose(pageKey)}
    >
      <header className="lp-review-layout-head">
        <h2 id="lp-review-layout-title">{editable ? '整理 PR 画布' : '查看 PR 画布'}</h2>
        {pages.length > 1 && (
          <select aria-label="整理画布入口" value={pageKey ?? ''} onChange={e => setPageKey(e.target.value)}>
            {pages.map(page => <option key={page.key} value={page.key}>{page.label}</option>)}
          </select>
        )}
        {editable && hiddenFns.length > 0 && (
          <details className="lp-review-layout-hidden">
            <summary>已隐藏 {hiddenFns.length}</summary>
            <div className="lp-review-hidden-menu">
              {hiddenFns.length > 1 && (
                <button type="button" onClick={() => changeHidden(hiddenFns.map(fn => fn.id), false)}>
                  全部恢复
                </button>
              )}
              {hiddenFns.map(fn => (
                <button key={fn.id} type="button" onClick={() => changeHidden([fn.id], false)}>
                  恢复 {shortName(fn)}
                </button>
              ))}
            </div>
          </details>
        )}
        {editable && (
          <span className="lp-muted" role="status">
            {saved || (editCount > 0 ? `已调整 ${editCount} 处 · 合并后写入工程` : '可拖动 / 展开收起 / 右键隐藏 / 重连端点，合并后同步到工程')}
          </span>
        )}
        <button className="lp-review-layout-done" type="button" onClick={() => dialog.current?.close()}>
          完成并返回
        </button>
      </header>
      <div className="lp-review-layout-main">
        <Framework
          key={pageKey ?? 'all'}
          project={project}
          pageKey={pageKey}
          showAllFunctions={pages.length === 0}
          readOnly={!editable}
          colors={colors}
          highlightedIds={highlightedIds}
          loadSnapshotBlocks={loadBlocks}
          height="100%"
          hiddenIds={hidden}
          onHideFunction={editable ? id => changeHidden([id], true) : undefined}
          onReviewPageChange={editable ? onPageChange : undefined}
          onReviewEdgeSidesChange={editable ? onEdgeSidesChange : undefined}
        />
      </div>
    </dialog>
  );
}
