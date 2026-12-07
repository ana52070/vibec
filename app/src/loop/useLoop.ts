import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type LoopAction, type LoopState } from '../api';

export function useLoop(): { state: LoopState | null; error: string | null; refresh: () => Promise<void>; act: (a: LoopAction) => Promise<LoopState | null> } {
  const [state, setState] = useState<LoopState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const mounted = useRef(false), revision = useRef(0), busy = useRef(0);
  const reading = useRef<{ request: number; promise: Promise<void> } | null>(null);
  const actions = useRef<Promise<unknown>>(Promise.resolve());
  const refresh = useCallback(async (): Promise<void> => {
    if (busy.current) return;
    if (reading.current) {
      const previous = reading.current;
      await previous.promise;
      // 动作使旧读取失效时，等它结束后再读取一次；普通轮询共用在途请求。
      if (mounted.current && previous.request !== revision.current && !busy.current) await refresh();
      return;
    }
    const request = ++revision.current;
    const promise = (async () => {
      try { const next = await api.loopState(); if (mounted.current && request === revision.current) { setState(next); setError(null); } }
      catch (e) { if (mounted.current && request === revision.current) setError(String(e)); }
    })();
    reading.current = { request, promise };
    try { await promise; } finally { if (reading.current?.promise === promise) reading.current = null; }
  }, []);
  const act = useCallback((action: LoopAction): Promise<LoopState | null> => {
    const task = actions.current.then(async () => {
    ++busy.current; const request = ++revision.current; setActionError(null);
    try {
      const next = await api.loopAct(action);
      if (mounted.current && request === revision.current) {
        setState(next); setError(null);
        if (next.warnings.length) window.dispatchEvent(new CustomEvent('vibec:loop-notice', { detail: next.warnings.join(' · ') }));
      }
      return next;
    } catch (e) { if (mounted.current) setActionError(String(e)); return null; }
    finally { --busy.current; if (mounted.current) void refresh(); }
    });
    actions.current = task;
    return task;
  }, [refresh]);
  useEffect(() => {
    mounted.current = true; void refresh();
    const visibleRefresh = () => { if (document.visibilityState === 'visible') void refresh(); };
    const timer = window.setInterval(visibleRefresh, 12000);
    window.addEventListener('focus', visibleRefresh); document.addEventListener('visibilitychange', visibleRefresh);
    return () => { mounted.current = false; ++revision.current; clearInterval(timer); window.removeEventListener('focus', visibleRefresh); document.removeEventListener('visibilitychange', visibleRefresh); };
  }, [refresh]);
  return { state, error: actionError ?? error, refresh, act };
}
