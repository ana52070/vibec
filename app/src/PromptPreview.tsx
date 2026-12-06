import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { buildLoopPrompt } from './loopPrompt';

export default function PromptPreview({ result, copied, busy, onClose, onCopy }: { result: ReturnType<typeof buildLoopPrompt>; copied: boolean; busy: boolean; onClose: () => void; onCopy: () => void }) {
  const [raw, setRaw] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    host.current?.querySelector<HTMLButtonElement>('button')?.focus();
    return () => { if (previous?.isConnected) previous.focus(); };
  }, []);
  return createPortal(<div className="request-modal-backdrop loop-preview-backdrop" onMouseDown={e => { if (e.target === e.currentTarget) onClose(); }} onKeyDown={e => {
    if (e.key === 'Escape') onClose();
    if (e.key === 'Tab') {
      const buttons = [...host.current!.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
      const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
      e.preventDefault(); buttons[(index + (e.shiftKey ? buttons.length - 1 : 1)) % buttons.length]?.focus();
    }
  }}><div ref={host} className="loop-preview" role="dialog" aria-modal="true" aria-label="提示词预览">
    <header><h3>提示词预览</h3><div><button aria-pressed={!raw} onClick={() => setRaw(false)}>可视化</button><button aria-pressed={raw} onClick={() => setRaw(true)}>原文</button><button disabled={busy || !result.items.length || copied} onClick={onCopy}>{copied ? '已复制 ✓' : '复制'}</button><button onClick={onClose}>关闭</button></div></header>
    <p>{result.summary}</p>
    <div className="loop-preview-content">{raw ? <pre>{result.text}</pre> : result.groups.map(group => <section key={group.title}><h4>{group.title} · {group.items.length}</h4>{group.items.map(item => <div className="loop-preview-row" key={item.id}>{item.name && <code>{item.name}</code>}<span>{item.summary}</span></div>)}</section>)}</div>
  </div></div>, document.body);
}
