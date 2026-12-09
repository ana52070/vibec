import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import {
  addContextItem,
  HISTORY_STORAGE_KEY,
  MAX_HISTORY,
  parseHistory,
  type ComposerHistoryEntry,
  type ContextItem,
} from './model';

export type { ComposerHistoryEntry, ContextItem } from './model';

const Context = createContext<{
  history: ComposerHistoryEntry[];
  record: (root: string, text: string, count?: number) => void;
  clearHistory: (root?: string) => void;
  items: ContextItem[];
  expanded: boolean;
  lastAddedAt: number | null;
  add: (item: ContextItem, activate?: boolean) => void;
  remove: (kind: ContextItem['kind'], id: ContextItem['id']) => void;
  clearItems: () => void;
  setExpanded: (expanded: boolean) => void;
} | null>(null);

function loadStoredHistory(): ComposerHistoryEntry[] {
  try {
    return parseHistory(localStorage.getItem(HISTORY_STORAGE_KEY));
  } catch {
    return [];
  }
}

export function ComposerProvider({ children }: { children: ReactNode }) {
  const [history, setHistory] = useState<ComposerHistoryEntry[]>(loadStoredHistory);
  const [items, setItems] = useState<ContextItem[]>([]);
  const [expanded, setExpanded] = useState(false);
  const [lastAddedAt, setLastAddedAt] = useState<number | null>(null);
  const itemsRef = useRef(items);
  itemsRef.current = items;

  useEffect(() => {
    try {
      localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(history.slice(0, MAX_HISTORY)));
    } catch {
      /* 存储不可用时保留会话内历史 */
    }
  }, [history]);

  const add = useCallback((item: ContextItem, activate = true) => {
    setItems(old => addContextItem(old, item));
    if (activate) setExpanded(true);
    if (activate) setLastAddedAt(Date.now());
  }, []);

  const remove = useCallback((kind: ContextItem['kind'], id: ContextItem['id']) => {
    setItems(old => old.filter(i => i.kind !== kind || i.id !== id));
  }, []);

  const clearItems = useCallback(() => setItems([]), []);

  const record = useCallback((root: string, text: string, count?: number) => {
    setHistory(old => [
      { id: crypto.randomUUID(), root, at: Date.now(), text, count: count ?? itemsRef.current.length },
      ...old,
    ].slice(0, MAX_HISTORY));
  }, []);

  const clearHistory = useCallback((root?: string) => {
    setHistory(old => (root === undefined ? [] : old.filter(h => h.root !== root)));
  }, []);

  return (
    <Context.Provider value={{ items, expanded, lastAddedAt, add, remove, clearItems, setExpanded, history, record, clearHistory }}>
      {children}
    </Context.Provider>
  );
}

export function useComposer() {
  const context = useContext(Context);
  if (!context) throw new Error('提示词托盘需要 ComposerProvider');
  return context;
}
