import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, shortName, type Fn, type PrCanvasSide, type PrCanvasSnapshot, type ProjectView, type SmallPr } from '../api';
import Framework from '../canvas/Framework';
import type { ReconcileColor } from '../canvas/draftModel';
import { pageForFunction, programPages, type PageState } from '../canvas/programPages';

import ReviewLayoutEditor from './ReviewLayoutEditor';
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
  baseline: ProjectView | null;
  editable: boolean;
  active?: boolean;
  pr: SmallPr;
  highlightedIds: ReadonlySet<string>;
  colors: Record<string, ReconcileColor>;
}

export default function PrCanvasPreview({ pr, highlightedIds, colors, baseline, editable, active = true }: Props) {
  const [enlarged, setEnlarged] = useState(false);
  const [draftVersion, setDraftVersion] = useState(0);
  const [side, setSide] = useState<PrCanvasSide>('after');
  const [snapshots, setSnapshots] = useState<Partial<Record<PrCanvasSide, PrCanvasSnapshot>>>({});
  const [failure, setFailure] = useState<{ side: PrCanvasSide; message: string } | null>(null);
  const [retry, setRetry] = useState(0);
  // undefined 表示尚未手动切换入口，默认优先定位到本次 PR 改动的程序入口页。
  const [pageKey, setPageKey] = useState<string | null | undefined>(undefined);
  const commit = side === 'before' ? pr.baseCommit : pr.head;
  const snapshot = snapshots[side];
  const baselineProject = baseline ?? snapshot?.project;
  const canEdit = editable && side === 'after';

  const patchRef = useRef<ReviewLayoutPatch>({});
  const [hiddenIds, setHiddenIds] = useState<Set<string>>(() => new Set());
  const [editCount, setEditCount] = useState(0);

  const inlineProject = useMemo(() => {
    if (!snapshot) return undefined;
    if (!baselineProject || side !== 'after') return snapshot.project;
    const savedPatch = readReviewLayout(baselineProject.root, pr.id, pr.head);
    patchRef.current = savedPatch;
    return projectWithReviewLayout(snapshot.project, baselineProject, savedPatch);
  }, [snapshot, baselineProject, side, pr.id, pr.head, draftVersion]);

  useEffect(() => {
    if (!snapshot || !baselineProject || side !== 'after') {
      patchRef.current = {};
      setHiddenIds(new Set());
      setEditCount(0);
      return;
    }
    const savedPatch = readReviewLayout(baselineProject.root, pr.id, pr.head);
    patchRef.current = savedPatch;
    setHiddenIds(reviewHidden(baselineProject, savedPatch));
    setEditCount(countReviewLayoutEdits(savedPatch));
  }, [snapshot, baselineProject, side, pr.id, pr.head, draftVersion]);

  useEffect(() => {
    const refreshApplied = () => setDraftVersion(v => v + 1);
    window.addEventListener('vibec:review-layout-applied', refreshApplied);
    return () => window.removeEventListener('vibec:review-layout-applied', refreshApplied);
  }, []);

  useEffect(() => {
    if (!active || snapshot) return;
    let current = true;
    api.loopCanvas(pr.id, side).then(result => {
      if (!current) return;
      if (result.commit !== commit) {
        setFailure({ side, message: 'PR 已更新，请刷新审查页。' });
        return;
      }
      setSnapshots(previous => ({ ...previous, [side]: result }));
    }, error => {
      if (current) setFailure({ side, message: String(error) });
    });
    return () => { current = false; };
  }, [active, pr.id, side, commit, snapshot, retry]);

  const pages = useMemo(() => snapshot ? programPages(snapshot.project) : [], [snapshot]);
  const hasOverview = pages.length > 1 || !!snapshot?.project.functions.some(
    fn => !fn.library && !pages[0]?.ids.has(fn.id),
  );
  const touchedPage = useMemo(
    () => [...highlightedIds].map(id => pageForFunction(pages, id)).find(Boolean) ?? pages[0] ?? null,
    [highlightedIds, pages],
  );
  const activePage = pageKey === undefined
    ? (touchedPage ?? (hasOverview ? null : pages[0] ?? null))
    : pageKey === null
      ? (hasOverview ? null : pages[0] ?? null)
      : (pages.find(page => page.key === pageKey) ?? (hasOverview ? null : pages[0] ?? null));

  const saveInlinePatch = useCallback((next: ReviewLayoutPatch) => {
    if (!baselineProject || next === patchRef.current) return;
    try {
      writeReviewLayout(baselineProject.root, pr.id, pr.head, next);
      patchRef.current = next;
      setEditCount(countReviewLayoutEdits(next));
    } catch {
      /* 忽略本地存储写入异常 */
    }
  }, [baselineProject, pr.id, pr.head]);

  const onInlinePageChange = useCallback((key: string, before: PageState, next: PageState) => {
    saveInlinePatch(updateReviewPage(patchRef.current, key, before, next));
  }, [saveInlinePatch]);

  const onInlineEdgeSidesChange = useCallback((before: Record<string, [number, number]>, next: Record<string, [number, number]>) => {
    saveInlinePatch(updateReviewEdgeSides(patchRef.current, before, next));
  }, [saveInlinePatch]);

  const changeInlineHidden = useCallback((ids: string[], hide: boolean) => {
    if (!baselineProject || !ids.length) return;
    const nextHidden = { ...patchRef.current.hidden };
    for (const id of ids) nextHidden[id] = hide;
    const next = { ...patchRef.current, hidden: nextHidden };
    saveInlinePatch(next);
    setHiddenIds(reviewHidden(baselineProject, next));
  }, [baselineProject, saveInlinePatch]);

  const hiddenFns = useMemo(
    () => (inlineProject?.functions ?? []).filter(fn => hiddenIds.has(fn.id)),
    [inlineProject, hiddenIds],
  );

  const loadSnapshotBlocks = useCallback(
    (fn: Fn) => api.loopCanvasBlocks(pr.id, side, fn.id, commit),
    [pr.id, side, commit],
  );
  const selectSide = (next: PrCanvasSide) => {
    if (next === side) return;
    setFailure(null);
    setSide(next);
  };

  return (
    <section className="lp-impact-card" aria-label="PR 画布">
      <div className="lp-section-head">
        <h2>PR 画布</h2>
        <div className="lp-canvas-options">
          <div role="group" aria-label="画布版本">
            <button type="button" aria-pressed={side === 'before'} onClick={() => selectSide('before')}>变更前</button>
            <button type="button" aria-pressed={side === 'after'} onClick={() => selectSide('after')}>变更后</button>
          </div>
          {hasOverview && (
            <select aria-label="画布入口" value={activePage?.key ?? ''} onChange={e => setPageKey(e.target.value || null)}>
              <option value="">整个工程</option>
              {pages.map(page => <option key={page.key} value={page.key}>{page.label}</option>)}
            </select>
          )}
          {canEdit && hiddenFns.length > 0 && (
            <details className="lp-review-layout-hidden">
              <summary>已隐藏 {hiddenFns.length}</summary>
              <div className="lp-review-hidden-menu">
                {hiddenFns.length > 1 && (
                  <button type="button" onClick={() => changeInlineHidden(hiddenFns.map(fn => fn.id), false)}>
                    全部恢复
                  </button>
                )}
                {hiddenFns.map(fn => (
                  <button key={fn.id} type="button" onClick={() => changeInlineHidden([fn.id], false)}>
                    恢复 {shortName(fn)}
                  </button>
                ))}
              </div>
            </details>
          )}
          {canEdit && editCount > 0 && (
            <span className="lp-canvas-edited" title="合并 PR 时将自动写入最新工程画布">
              已整理 {editCount} 处 · 合并后写入
            </span>
          )}
          {snapshot && (
            <button type="button" onClick={() => setEnlarged(true)}>
              {canEdit ? '放大整理' : '放大画布'}
            </button>
          )}
          <code title={commit}>{commit.slice(0, 8)}</code>
        </div>
      </div>
      {!active ? (
        <div aria-hidden="true" style={{ height: 'max(520px, calc(100dvh - 290px))' }} />
      ) : snapshot && !enlarged ? (
        <Framework
          key={`${commit}:${activePage?.key ?? 'all'}:${draftVersion}`}
          project={inlineProject ?? snapshot.project}
          hiddenIds={side === 'after' ? hiddenIds : undefined}
          readOnly={!canEdit}
          highlightedIds={highlightedIds}
          colors={side === 'after' ? colors : undefined}
          loadSnapshotBlocks={loadSnapshotBlocks}
          showAllFunctions={hasOverview && !activePage}
          pageKey={activePage?.key}
          onPageChange={key => setPageKey(key)}
          onHideFunction={canEdit ? id => changeInlineHidden([id], true) : undefined}
          onReviewPageChange={canEdit ? onInlinePageChange : undefined}
          onReviewEdgeSidesChange={canEdit ? onInlineEdgeSidesChange : undefined}
          height="max(520px, calc(100dvh - 290px))"
        />
      ) : snapshot ? (
        <div aria-hidden="true" style={{ height: 'max(520px, calc(100dvh - 290px))' }} />
      ) : failure?.side === side ? (
        <div className="lp-muted" role="alert">
          读取画布失败。{failure.message}
          <button type="button" onClick={() => { setFailure(null); setRetry(n => n + 1); }}>重试</button>
        </div>
      ) : <p className="lp-muted" role="status">正在读取提交画布…</p>}
      {snapshot && enlarged && (
        <ReviewLayoutEditor
          snapshot={snapshot.project}
          baseline={baseline ?? snapshot.project}
          pr={pr}
          preferredPage={activePage?.key}
          highlightedIds={highlightedIds}
          colors={side === 'after' ? colors : undefined}
          loadBlocks={loadSnapshotBlocks}
          editable={canEdit}
          onClose={closedPageKey => {
            if (closedPageKey && pages.some(page => page.key === closedPageKey)) {
              setPageKey(closedPageKey);
            }
            if (canEdit) setDraftVersion(v => v + 1);
            setEnlarged(false);
          }}
        />
      )}
    </section>
  );
}
