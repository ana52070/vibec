import { useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Terminal as XTerm } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { inTauri, terminalApi } from './api';
import { useResolvedTheme } from './settings';
import { Resizer } from './Resizer';

type Handle = { selection: () => string };
function Session({ active, onReady, onError }: { active: boolean; onReady: (value: Handle | null) => void; onError: (value: string) => void }) {
  const host = useRef<HTMLDivElement>(null), term = useRef<XTerm | null>(null), fit = useRef<FitAddon | null>(null);
  const callbacks = useRef({ onReady, onError }); callbacks.current = { onReady, onError };
  const theme = useResolvedTheme();
  const [exit, setExit] = useState<string | null>(null);
  useEffect(() => {
    if (!host.current) return;
    let disposed = false, id: string | undefined, ended = false;
    let stops: (() => void)[] = [];
    const pending: ({ kind: 'data'; id: string; data: number[] } | { kind: 'exit'; id: string; code?: number; error?: string })[] = [];
    const x = new XTerm({ cursorBlink: true, fontSize: 13, fontFamily: 'Consolas, "Cascadia Mono", monospace', scrollback: 5000 });
    const addon = new FitAddon(); x.loadAddon(addon); x.open(host.current); term.current = x; fit.current = addon;
    callbacks.current.onReady({ selection: () => x.getSelection() });
    // 交给全局快捷键捕获处理，避免将 Ctrl+反引号发送进 shell。
    x.attachCustomKeyEventHandler(e => !(e.ctrlKey && e.code === 'Backquote'));
    const report = (e: unknown) => { if (!disposed) callbacks.current.onError(String(e)); };
    let writes = Promise.resolve();
    const data = x.onData(value => { if (id && !ended) { const session = id; writes = writes.then(() => terminalApi.write(session, value)).catch(report); } });
    const resize = x.onResize(value => { if (id && !ended) void terminalApi.resize(id, value.cols, value.rows).catch(report); });
    const consume = (event: typeof pending[number]) => {
      if (!id) { pending.push(event); return; }
      if (event.id !== id || disposed) return;
      if (event.kind === 'data') x.write(new Uint8Array(event.data));
      else { ended = true; setExit(event.error ? `终端退出：${event.error}` : `进程已退出（${event.code ?? '未知'}）`); }
    };
    const observer = new ResizeObserver(() => { if (host.current?.clientWidth && host.current.clientHeight) addon.fit(); });
    observer.observe(host.current);
    void (async () => {
      const registered: (() => void)[] = [];
      try {
        registered.push(await getCurrentWindow().listen<{ id: string; data: number[] }>('term-data', e => consume({ kind: 'data', ...e.payload })));
        registered.push(await getCurrentWindow().listen<{ id: string; code?: number; error?: string }>('term-exit', e => consume({ kind: 'exit', ...e.payload })));
        if (disposed) { registered.forEach(stop => stop()); return; }
        stops = registered;
        if (host.current?.clientWidth) addon.fit();
        const spawned = await terminalApi.spawn(Math.max(2, x.cols), Math.max(1, x.rows));
        id = spawned;
        if (disposed) { await terminalApi.kill(id); return; }
        pending.splice(0).forEach(consume);
        if (host.current?.clientWidth && host.current.clientHeight) { addon.fit(); x.focus(); }
      } catch (e) { registered.forEach(stop => stop()); report(e); }
    })();
    return () => {
      disposed = true; observer.disconnect(); stops.forEach(stop => stop()); data.dispose(); resize.dispose();
      callbacks.current.onReady(null); term.current = null; fit.current = null; x.dispose();
      if (id) void terminalApi.kill(id).catch(() => {});
    };
  }, []);
  useEffect(() => {
    if (!term.current) return;
    const style = getComputedStyle(document.documentElement);
    const token = (name: string) => style.getPropertyValue(`--${name}`).trim();
    term.current.options.theme = {
      background: token(theme === 'dark' ? 'side' : 'surface'), foreground: token('ink'),
      cursor: token('accent'), cursorAccent: token('surface'), selectionBackground: token('accent-soft'),
      black: token('ink-2'), red: token('red'), green: token('green'), yellow: token('amber'),
      blue: token('ai'), magenta: token('purple'), cyan: token('ai'), white: token('mute'),
      brightBlack: token('faint'), brightRed: token('red'), brightGreen: token('green'),
      brightYellow: token('amber'), brightBlue: token('ai'), brightMagenta: token('purple'),
      brightCyan: token('ai'), brightWhite: token('ink'),
    };
  }, [theme]);
  useEffect(() => {
    if (!active) return;
    const frame = requestAnimationFrame(() => { if (host.current?.clientWidth) { fit.current?.fit(); term.current?.focus(); } });
    return () => cancelAnimationFrame(frame);
  }, [active]);
  return <div className="term-session" style={{ display: active ? 'flex' : 'none' }}><div className="term-host" ref={host} />{exit && <div role="status" className="term-exit">{exit}</div>}</div>;
}
const clamp = (value: number) => Math.min(700, Math.max(120, Number.isFinite(value) ? value : 240));
export default function TerminalPanel({ open, onClose, onAddToNotes }: { open: boolean; onClose: () => void; onAddToNotes: (text: string) => void }) {
  const [height, setHeight] = useState(() => clamp(Number(localStorage.getItem('vibec.terminal.height') ?? 240)));
  const [tabs, setTabs] = useState<number[]>([]), [active, setActive] = useState<number | null>(null);
  const [error, setError] = useState('');
  const next = useRef(1), handles = useRef(new Map<number, Handle>()), drag = useRef<{ y: number; height: number } | null>(null);
  const [dragging, setDragging] = useState(false);
  const add = () => { const id = next.current++; setTabs(t => [...t, id]); setActive(id); setError(''); };
  useEffect(() => { localStorage.setItem('vibec.terminal.height', String(height)); }, [height]);
  useEffect(() => { if (open && inTauri && next.current === 1) add(); }, [open]);
  const close = (id: number) => {
    const remaining = tabs.filter(t => t !== id); setTabs(remaining); handles.current.delete(id);
    if (active === id) setActive(remaining.at(-1) ?? null);
  };
  return <section className="term-panel" aria-label="终端面板" style={{ display: open ? 'flex' : 'none', height, maxHeight: '70%', flex: 'none' }}>
    <Resizer side="bottom" width={height} active={dragging}
      onPointerDown={e => { if (e.button !== 0) return; e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); drag.current = { y: e.clientY, height: e.currentTarget.parentElement?.getBoundingClientRect().height ?? height }; setDragging(true); }}
      onPointerMove={e => { if (drag.current) setHeight(clamp(drag.current.height + drag.current.y - e.clientY)); }}
      onPointerUp={() => { drag.current = null; setDragging(false); }} onPointerCancel={() => { drag.current = null; setDragging(false); }} onLostPointerCapture={() => { drag.current = null; setDragging(false); }}
      onDoubleClick={() => setHeight(240)} onKeyDown={e => { if (e.key === 'Home') setHeight(240); if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); setHeight(clamp(height + (e.key === 'ArrowUp' ? 10 : -10))); } }} />
    <header className="term-toolbar"><strong>终端</strong><div className="term-tabs" role="tablist" aria-label="终端标签">{tabs.map(id => <div key={id} className={active === id ? 'term-tab on' : 'term-tab'}><button role="tab" aria-selected={active === id} onClick={() => setActive(id)}>终端 {id}</button><button aria-label={`关闭终端 ${id}`} onClick={() => close(id)}>×</button></div>)}</div>
      <button disabled={!inTauri} aria-label="新建终端" onClick={add}>+</button>
      <button disabled={!inTauri || active === null} onClick={() => {
        const selection = active === null ? '' : handles.current.get(active)?.selection();
        if (!selection) { setError('请先在终端中选择文本'); return; }
        const fence = '`'.repeat(Math.max(3, ...Array.from(selection.matchAll(/`+/g), m => m[0].length + 1)));
        onAddToNotes(`终端记录\n\n${fence}text\n${selection}\n${fence}`); setError('');
      }}>把选中内容加入笔记</button><button aria-label="收起终端" onClick={onClose}>收起</button></header>
    {!inTauri ? <div className="term-fallback">终端仅桌面版可用</div> : tabs.length ? tabs.map(id => <Session key={id} active={open && id === active} onReady={value => { if (value) handles.current.set(id, value); else handles.current.delete(id); }} onError={setError} />) : <div className="term-fallback">点击 + 新建终端</div>}
    {error && <div className="term-error" role="alert">{error}</div>}
  </section>;
}
