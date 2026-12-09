import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, type Fn, type PrCanvasSide, type PrCanvasSnapshot, type SmallPr } from '../api';
import Framework from '../canvas/Framework';
import type { ReconcileColor } from '../canvas/draftModel';
import { programPages } from '../canvas/programPages';

interface Props {
  pr: SmallPr;
  highlightedIds: ReadonlySet<string>;
  colors: Record<string, ReconcileColor>;
}

export default function PrCanvasPreview({ pr, highlightedIds, colors }: Props) {
  const [side, setSide] = useState<PrCanvasSide>('after');
  const [snapshots, setSnapshots] = useState<Partial<Record<PrCanvasSide, PrCanvasSnapshot>>>({});
  const [failure, setFailure] = useState<{ side: PrCanvasSide; message: string } | null>(null);
  const [retry, setRetry] = useState(0);
  const [pageKey, setPageKey] = useState<string | null>(null);
  const commit = side === 'before' ? pr.baseCommit : pr.head;
  const snapshot = snapshots[side];
  useEffect(() => {
    if (snapshot) return;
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
  }, [pr.id, side, commit, snapshot, retry]);
  const pages = useMemo(() => snapshot ? programPages(snapshot.project) : [], [snapshot]);
  const hasOverview = pages.length > 1 || !!snapshot?.project.functions.some(
    fn => !fn.library && !pages[0]?.ids.has(fn.id),
  );
  const activePage = pages.find(page => page.key === pageKey) ?? (hasOverview ? null : pages[0]);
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
          <code title={commit}>{commit.slice(0, 8)}</code>
        </div>
      </div>
      {snapshot ? (
        <Framework key={`${commit}:${activePage?.key ?? 'all'}`} project={snapshot.project} readOnly highlightedIds={highlightedIds}
          colors={side === 'after' ? colors : undefined} loadSnapshotBlocks={loadSnapshotBlocks}
          showAllFunctions={hasOverview && !activePage} pageKey={activePage?.key} onPageChange={setPageKey} height="max(520px, calc(100dvh - 290px))" />
      ) : failure?.side === side ? (
        <div className="lp-muted" role="alert">
          读取画布失败。{failure.message}
          <button type="button" onClick={() => { setFailure(null); setRetry(n => n + 1); }}>重试</button>
        </div>
      ) : <p className="lp-muted" role="status">正在读取提交画布…</p>}
    </section>
  );
}
