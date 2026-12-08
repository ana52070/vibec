export interface CanvasCommand { undo: () => void; redo: () => void }
export type CanvasHistory = ReturnType<typeof createCanvasHistory>;
/** 草稿与布局共用一个命令栈；批量移动只占一个撤销步骤。 */
export function createCanvasHistory() {
 const past: CanvasCommand[] = [], future: CanvasCommand[] = [], listeners = new Set<() => void>();
 let group: CanvasCommand[] | null = null;
 const emit = () => listeners.forEach(fn => fn());
 const push = (command: CanvasCommand) => { if (group) { group.push(command); return; } past.push(command); if (past.length > 100) past.shift(); future.length = 0; emit(); };
 return { push, begin: () => { group = []; }, end: () => { const commands = group; group = null; if (commands?.length) push({undo: () => [...commands].reverse().forEach(c => c.undo()), redo: () => commands.forEach(c => c.redo())}); },
  undo: () => { const c = past.pop(); if (c) { c.undo(); future.push(c); emit(); } }, redo: () => { const c = future.pop(); if (c) { c.redo(); past.push(c); emit(); } },
  canUndo: () => !!past.length, canRedo: () => !!future.length, clear: () => { past.length = 0; future.length = 0; emit(); },
  subscribe: (fn: () => void) => { listeners.add(fn); return () => { listeners.delete(fn); }; } };
}
