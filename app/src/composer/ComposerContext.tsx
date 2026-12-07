import { createContext, useCallback, useContext, useState, type ReactNode } from 'react';
import { addContextItem, type ContextItem } from './model';
export type { ContextItem } from './model';
const Context = createContext<{
  items: ContextItem[]; expanded: boolean; lastAddedAt: number | null;
  add: (item: ContextItem) => void; remove: (kind: ContextItem['kind'], id: ContextItem['id']) => void;
  setExpanded: (expanded: boolean) => void;
} | null>(null);
export function ComposerProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ContextItem[]>([]), [expanded, setExpanded] = useState(false);
  const [lastAddedAt, setLastAddedAt] = useState<number | null>(null);
  const add = useCallback((item: ContextItem) => { setItems(old => addContextItem(old, item)); setExpanded(true); setLastAddedAt(Date.now()); }, []);
  const remove = useCallback((kind: ContextItem['kind'], id: ContextItem['id']) => setItems(old => old.filter(i => i.kind !== kind || i.id !== id)), []);
  return <Context.Provider value={{ items, expanded, lastAddedAt, add, remove, setExpanded }}>{children}</Context.Provider>;
}
export function useComposer() {
  const context = useContext(Context);
  if (!context) throw new Error('提示词托盘需要 ComposerProvider');
  return context;
}
