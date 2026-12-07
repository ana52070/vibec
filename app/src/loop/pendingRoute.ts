// 循环页可能尚未挂载（例如当前在画布上）：外部想打开某个 PR 时先记下，LoopHome 挂载后取走。
import type { LoopRoute } from './route';
let pending: LoopRoute | null = null;
export const setPendingRoute = (r: LoopRoute) => { pending = r; window.dispatchEvent(new Event('vibec:loop-route')); };
export const takePendingRoute = (): LoopRoute | null => { const r = pending; pending = null; return r; };
