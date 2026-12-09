import { useCallback, useEffect, useRef, useState } from 'react';
import type { Fn, ProjectView, SmallPr, Block } from '../api';
import Framework from '../canvas/Framework';
import { shortName } from '../api';
import { pageForFunction, programPages, type PageState } from '../canvas/programPages';
import { projectWithReviewLayout, readReviewLayout, reviewHidden, updateReviewPage, writeReviewLayout, type ReviewLayoutPatch } from './reviewLayout';

interface Props {
  snapshot: ProjectView;
  baseline: ProjectView;
  pr: SmallPr;
  preferredPage?: string;
  highlightedIds: ReadonlySet<string>;
  loadBlocks: (fn: Fn) => Promise<Block[]>;
  editable: boolean;
  onClose: () => void;
}

export default function ReviewLayoutEditor({ snapshot, baseline, pr, preferredPage, highlightedIds, loadBlocks, editable, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [initial] = useState(() => editable ? readReviewLayout(baseline.root, pr.id, pr.head) : {});
  const patch = useRef(initial);
  const [project] = useState(() => editable ? projectWithReviewLayout(snapshot, baseline, initial) : snapshot);
  const [pages] = useState(() => programPages(project));
  const [pageKey, setPageKey] = useState(() => preferredPage
    ?? [...highlightedIds].map(id => pageForFunction(pages, id)).find(Boolean)?.key ?? pages[0]?.key);
  const [hidden, setHidden] = useState(() => editable ? reviewHidden(baseline, initial) : new Set<string>());
  const [saved, setSaved] = useState('');
  useEffect(() => { dialog.current?.showModal(); }, []);
  const save = useCallback((next: ReviewLayoutPatch) => {
    if (next === patch.current) return;
    try {
      writeReviewLayout(baseline.root, pr.id, pr.head, next);
      patch.current = next;
      setSaved('审查布局已保存');
    } catch {
      setSaved('无法保存审查布局，请检查本地存储。');
    }
  }, [baseline.root, pr.id, pr.head]);
  const onPageChange = useCallback((key: string, before: PageState, next: PageState) => {
    save(updateReviewPage(patch.current, key, before, next));
  }, [save]);
  const changeHidden = (id: string, hide: boolean) => {
    save({ ...patch.current, hidden: { ...patch.current.hidden, [id]: hide } });
    setHidden(reviewHidden(baseline, patch.current));
  };
  const hiddenFns = project.functions.filter(fn => hidden.has(fn.id));
  return (
    <dialog className="lp-review-layout" ref={dialog} aria-labelledby="lp-review-layout-title" onClose={onClose}>
      <header className="lp-review-layout-head">
        <h2 id="lp-review-layout-title">{editable ? '整理 PR 画布' : '查看 PR 画布'}</h2>
        {pages.length > 1 && <select aria-label="整理画布入口" value={pageKey} onChange={e => setPageKey(e.target.value)}>
          {pages.map(page => <option key={page.key} value={page.key}>{page.label}</option>)}
        </select>}
        {editable && hiddenFns.length > 0 && (
          <details className="lp-review-layout-hidden">
            <summary>已隐藏 {hiddenFns.length}</summary>
            {hiddenFns.map(fn => <button key={fn.id} type="button" onClick={() => changeHidden(fn.id, false)}>
              恢复 {shortName(fn)}
            </button>)}
          </details>
        )}
        {editable && <span className="lp-muted" role="status">{saved || '合并成功后同步到工程画布'}</span>}
        <button className="lp-review-layout-done" type="button" onClick={() => dialog.current?.close()}>返回审查</button>
      </header>
      <div className="lp-review-layout-main">
        <Framework key={pageKey} project={project} pageKey={pageKey} readOnly={!editable}
          highlightedIds={highlightedIds} loadSnapshotBlocks={loadBlocks} height="100%"
          hiddenIds={hidden} onHideFunction={editable ? id => changeHidden(id, true) : undefined}
          onReviewPageChange={editable ? onPageChange : undefined} />
      </div>
    </dialog>
  );
}
