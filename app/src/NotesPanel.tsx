import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from './api';

export function useProjectNotes(root: string | undefined) {
  const [text, setText] = useState('');
  const [status, setStatus] = useState('正在读取…');
  const [ready, setReady] = useState(false);
  const [retry, setRetry] = useState(0);
  const current = useRef(''), saved = useRef(''), submitted = useRef(''), loaded = useRef(false);
  const queue = useRef(Promise.resolve()), pendingAppend = useRef<string[]>([]);
  const generation = useRef(0);
  const save = useCallback((content: string) => {
    const stamp = generation.current;
    submitted.current = content;
    setStatus('正在保存…');
    const task = queue.current.then(() => api.writeProjectNotes(content));
    queue.current = task.catch(() => {});
    void task.then(() => {
      if (generation.current !== stamp) return;
      saved.current = content;
      if (current.current === content) setStatus('已保存');
    }, e => { if (generation.current === stamp) setStatus(`保存失败：${String(e)}`); });
  }, []);
  useEffect(() => {
    const stamp = ++generation.current;
    loaded.current = false; setReady(false); setStatus('正在读取…');
    if (!root) return;
    void api.readProjectNotes().then(value => {
      if (generation.current !== stamp) return;
      saved.current = value; submitted.current = value;
      const additions = pendingAppend.current.splice(0);
      current.current = value + additions.map(part => `\n\n${part}\n`).join('');
      loaded.current = true; setText(current.current); setReady(true);
      setStatus(current.current === value ? '已保存' : '待保存…');
    }, e => { if (generation.current === stamp) setStatus(`读取失败：${String(e)}`); });
    return () => { ++generation.current; };
  }, [root, retry]);
  useEffect(() => {
    if (!ready || text === submitted.current) return;
    const timer = window.setTimeout(() => save(text), 500);
    return () => clearTimeout(timer);
  }, [text, ready, save]);
  const change = (value: string) => { current.current = value; setText(value); setStatus('待保存…'); };
  const append = (value: string) => {
    if (!loaded.current) { pendingAppend.current.push(value); return; }
    change(`${current.current.trimEnd()}\n\n${value}\n`.trimStart());
  };
  return { text, status, ready, change, append, retry: () => loaded.current ? save(current.current) : setRetry(n => n + 1) };
}
export type ProjectNotes = ReturnType<typeof useProjectNotes>;
export default function NotesPanel({ notes, attach, onAttach }: { notes: ProjectNotes; attach: boolean; onAttach: (value: boolean) => void }) {
  return <div className="pn-panel">
    <header><strong>笔记</strong><span role="status">{notes.status}</span></header>
    <label><input type="checkbox" checked={attach} onChange={e => onAttach(e.target.checked)} />附加到提示词</label>
    <textarea aria-label="工程笔记" disabled={!notes.ready} value={notes.text} onChange={e => notes.change(e.target.value)} placeholder="记录测试步骤、问题和待办事项，支持 Markdown 与 - [ ] 待办。" spellCheck={false} />
    {notes.status.includes('失败') && <button onClick={notes.retry}>重试</button>}
    <small>.vibec/notes.md · 输入后自动保存</small>
  </div>;
}
