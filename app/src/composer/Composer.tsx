import { useEffect, useRef, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { api, type Draft, type LoopState, type ProjectView } from '../api';
import { useSettings } from '../settings';
import { defaultPromptIssues } from '../loop/pageModel';
import Counter from '../ui/Counter';
import Icon from '../ui/Icon';
import { useComposer } from './ComposerContext';
import { promptOptions } from './model';
import './composer.css';

const DRAFT_KIND_LABEL: Record<Draft['kind'], string> = {
  modify: '修改步骤',
  add: '新增步骤',
  delete: '删除步骤',
  move: '调整顺序',
  new_fn: '新增函数',
  new_thread: '新增线程',
  new_var: '新增变量',
  del_var: '删除变量',
  add_call: '新增调用',
  free_card: '自由卡片',
  free_link: '自由连线',
};

function draftDetail(d: Draft): string {
  if (d.text) return d.text;
  if (d.before && d.after) return `${d.before} → ${d.after}`;
  if (d.after) return d.after;
  if (d.before) return d.before;
  if (d.from && d.to) return `${d.from} → ${d.to}`;
  return '';
}

export default function Composer({ state, project, active = true }: { state: LoopState | null; project?: ProjectView; active?: boolean }) {
  const c = useComposer();
  const settings = useSettings();
  const drafts = state?.drafts ?? [];
  const stickies = project?.layout.stickies ?? [];
  const draftCount = drafts.length;

  const [extra, setExtra] = useState('');
  const [includeDrafts, setIncludeDrafts] = useState(draftCount > 0);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [preview, setPreview] = useState<string | null>(null);
  const [view, setView] = useState<'visual' | 'raw'>('visual');
  const dialog = useRef<HTMLDialogElement>(null);
  const pending = useRef(false);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const prevDraftCount = useRef(draftCount);

  useEffect(() => {
    if (prevDraftCount.current === 0 && draftCount > 0) setIncludeDrafts(true);
    else if (draftCount === 0) setIncludeDrafts(false);
    prevDraftCount.current = draftCount;
  }, [draftCount]);

  useEffect(() => {
    const el = textarea.current;
    if (el) {
      el.style.height = 'auto';
      el.style.height = `${Math.min(180, Math.max(88, el.scrollHeight))}px`;
    }
  }, [extra, c.expanded]);

  useEffect(() => {
    const append = (e: Event) => {
      setExtra(old => [old, String((e as CustomEvent).detail)].filter(Boolean).join('\n\n'));
      c.setExpanded(true);
    };
    window.addEventListener('vibec:composer-extra', append);
    return () => window.removeEventListener('vibec:composer-extra', append);
  }, [c.setExpanded]);

  const ready = !!state?.isRepo && !!state.mainHead;
  const disabledReason = !state
    ? '正在读取 Git 状态…'
    : !state.isRepo
      ? '初始化 Git 后即可生成提示词'
      : !state.mainHead
        ? '创建初始提交后即可生成提示词'
        : '';

  const suggestions = state
    ? defaultPromptIssues(state.issues, state.uats).filter(id => !c.items.some(i => i.kind === 'issue' && i.id === id))
    : [];
  const withDrafts = draftCount > 0 && includeDrafts;
  const options = promptOptions(c.items, extra, settings['prompt.extra'], withDrafts);
  const contextCount = c.items.length + (withDrafts ? draftCount : 0);

  async function generate(copy: boolean) {
    if (!ready || pending.current) return;
    pending.current = true;
    setBusy(true);
    setMessage('');
    try {
      const text = await api.loopPrompt(options);
      c.record(project?.root ?? '', text, contextCount);
      if (copy) {
        await navigator.clipboard.writeText(text);
        setMessage('提示词已生成并复制到剪贴板');
      } else {
        setPreview(text);
      }
    } catch (e) {
      setMessage(`生成或复制失败：${String(e)}`);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  const action = useRef(generate);
  action.current = generate;

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (active && (e.ctrlKey || e.metaKey) && e.key === 'Enter' && !e.isComposing && !document.querySelector('dialog[open]')) {
        e.preventDefault();
        void action.current(true);
      }
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [active]);

  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(''), 5000);
    return () => clearTimeout(timer);
  }, [message]);

  useEffect(() => {
    if (preview !== null) dialog.current?.showModal();
  }, [preview]);

  const close = () => {
    dialog.current?.close();
    setPreview(null);
  };

  useEffect(() => {
    const show = (e: Event) => setPreview(String((e as CustomEvent).detail));
    window.addEventListener('vibec:composer-preview', show);
    return () => window.removeEventListener('vibec:composer-preview', show);
  }, []);

  const missingCount = project?.stats.missing ?? 0;
  const staleCount = project?.stats.stale ?? 0;

  return (
    <div className="ai-task-page">
      {message && (
        <div className="composer-toast" role="status">
          {message}
        </div>
      )}

      <div className="ai-task-content" aria-label="AI 任务">
        <header className="ai-page-head">
          <h1>AI 任务</h1>
          <p>整理本轮任务上下文、未提交画布草稿与补充说明，一键生成发给 AI 的提示词。</p>
        </header>

        <section className="ai-section" aria-label="本轮上下文">
          <div className="ai-section-head">
            <div className="ai-section-title">
              <h2>本轮上下文</h2>
              <Counter value={c.items.length} />
            </div>
            {c.items.length > 0 && (
              <button type="button" className="btn-ghost ai-clear-btn" onClick={c.clearItems}>
                清空
              </button>
            )}
          </div>
          {c.items.length > 0 ? (
            <div className="ai-context-list">
              {c.items.map(i => (
                <div className="ai-context-item" key={`${i.kind}:${i.id}`} title={i.label}>
                  <Icon name={i.kind === 'issue' ? 'loop' : i.kind === 'comment' ? 'prompt' : i.kind === 'function' ? 'canvas' : 'file'} />
                  <span className="ai-context-label">{i.label}</span>
                  <button
                    type="button"
                    className="btn-ghost ai-context-remove"
                    aria-label={`移除 ${i.label}`}
                    title={`移除 ${i.label}`}
                    onClick={() => c.remove(i.kind, i.id)}
                  >
                    ×
                  </button>
                </div>
              ))}
            </div>
          ) : (
            <p className="ai-empty-hint">还没有手动加入的上下文；可从下方快捷建议或代码编辑器右键加入。</p>
          )}
        </section>

        <section className="ai-section" aria-label="快捷建议">
          <div className="ai-section-head">
            <div className="ai-section-title">
              <h2>快捷建议</h2>
            </div>
            {ready && suggestions.length > 1 && (
              <button
                type="button"
                className="btn-ghost ai-clear-btn"
                onClick={() =>
                  suggestions.forEach(id => {
                    const issue = state!.issues.find(i => i.id === id);
                    if (issue) c.add({ kind: 'issue', id, label: `#${id} ${issue.title}`, payload: {} });
                  })
                }
              >
                全部加入 ({suggestions.length})
              </button>
            )}
          </div>
          <div className="ai-suggest-rows">
            {ready && suggestions.length > 0 && (
              <div className="ai-suggest-group">
                <span className="ai-suggest-label">待处理 issue</span>
                <div className="ai-suggest-chips">
                  {suggestions.map(id => {
                    const issue = state!.issues.find(i => i.id === id);
                    if (!issue) return null;
                    return (
                      <button
                        type="button"
                        key={id}
                        className="ai-suggest-chip"
                        onClick={() => c.add({ kind: 'issue', id, label: `#${id} ${issue.title}`, payload: {} })}
                      >
                        <Icon name="add" />
                        <span>
                          #{id} {issue.title}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            )}
            <div className="ai-suggest-group">
              <span className="ai-suggest-label">补写白话说明</span>
              <div className="ai-suggest-chips">
                <button
                  type="button"
                  className="ai-suggest-chip"
                  onClick={() => c.add({ kind: 'annot', id: 'all-missing', label: '整个工程缺说明的函数', payload: { allMissing: true } })}
                >
                  <Icon name="add" />
                  <span>缺说明函数{missingCount > 0 ? ` (${missingCount})` : ''}</span>
                </button>
                <button
                  type="button"
                  className="ai-suggest-chip"
                  onClick={() => c.add({ kind: 'annot', id: 'stale', label: '过期的函数', payload: { stale: true } })}
                >
                  <Icon name="add" />
                  <span>过期函数{staleCount > 0 ? ` (${staleCount})` : ''}</span>
                </button>
              </div>
            </div>
          </div>
        </section>

        <section className="ai-section" aria-label="未提交的画布草稿与自由卡片">
          <div className="ai-section-head">
            <div className="ai-section-title">
              <h2>未提交的画布草稿与自由卡片</h2>
              {draftCount > 0 && <Counter value={draftCount} />}
            </div>
          </div>
          {draftCount > 0 && (
            <label className="ai-draft-toggle">
              <input type="checkbox" checked={includeDrafts} onChange={e => setIncludeDrafts(e.target.checked)} />
              <span>将以上 {draftCount} 项未提交画布草稿并入提示词</span>
            </label>
          )}
          {draftCount > 0 ? (
            <ul className="ai-draft-list">
              {drafts.map(d => {
                const detail = draftDetail(d);
                return (
                  <li key={d.id} className="ai-draft-row">
                    <span className="ai-draft-kind">{DRAFT_KIND_LABEL[d.kind]}</span>
                    <strong className="ai-draft-target">{d.name || d.fnId?.split('#').pop() || '画布元素'}</strong>
                    <span className="ai-draft-detail">{detail || '未填写详情'}</span>
                  </li>
                );
              })}
            </ul>
          ) : (
            <p className="ai-empty-hint">当前没有未提交的画布草稿。</p>
          )}
          {stickies.length > 0 && (
            <div className="ai-stickies">
              <div className="ai-stickies-head">画布自由便签 · {stickies.length}</div>
              <ul>
                {stickies.map(s => (
                  <li key={s.id}>{s.text || '（空白便签）'}</li>
                ))}
              </ul>
            </div>
          )}
        </section>

        <section className="ai-section ai-extra-card" aria-label="附加要求">
          <label className="ai-extra-label">
            <span>附加要求</span>
            <textarea
              ref={textarea}
              rows={3}
              value={extra}
              disabled={!ready}
              placeholder="这轮希望 AI 注意什么？（例如架构约束、边界条件或输出格式）"
              onChange={e => setExtra(e.target.value)}
            />
          </label>
        </section>

        <footer className="ai-action-bar">
          <div className="ai-action-meta">
            <span className="ai-action-hint">{disabledReason || '快捷键 Ctrl+Enter 生成并复制'}</span>
            {!ready && state && (
              <button type="button" className="btn-ghost" onClick={() => window.dispatchEvent(new Event('vibec:open-loop'))}>
                前往 Git 初始化
              </button>
            )}
          </div>
          <div className="ai-action-btns">
            <button type="button" disabled={!ready || busy} onClick={() => void generate(false)}>
              预览
            </button>
            <button type="button" className="btn-primary" disabled={!ready || busy} onClick={() => void generate(true)}>
              {busy ? '正在生成…' : '生成并复制'}
            </button>
          </div>
        </footer>
      </div>

      {preview !== null && (
        <dialog
          ref={dialog}
          className="composer-preview"
          aria-labelledby="composer-preview-title"
          onCancel={e => {
            e.preventDefault();
            close();
          }}
          onClick={e => {
            if (e.target === e.currentTarget) close();
          }}
        >
          <header>
            <div>
              <h2 id="composer-preview-title">提示词预览</h2>
              <span className="composer-hint">{contextCount} 项上下文 · 完整生成结果</span>
            </div>
            <button type="button" className="btn-ghost" onClick={close}>
              关闭
            </button>
          </header>
          <div className="composer-preview-tabs" role="tablist" aria-label="预览格式">
            {(['visual', 'raw'] as const).map(v => (
              <button
                type="button"
                key={v}
                role="tab"
                aria-selected={view === v}
                className={view === v ? 'btn-secondary' : 'btn-ghost'}
                onClick={() => setView(v)}
              >
                {v === 'visual' ? '可视化' : '原文'}
              </button>
            ))}
          </div>
          <div className="composer-preview-content" role="tabpanel">
            {view === 'raw' ? <pre>{preview}</pre> : <ReactMarkdown remarkPlugins={[remarkGfm]}>{preview}</ReactMarkdown>}
          </div>
          <footer>
            <button
              type="button"
              className="btn-primary"
              onClick={() =>
                void navigator.clipboard
                  .writeText(preview)
                  .then(() => setMessage('提示词已复制'), e => setMessage(`复制失败：${String(e)}`))
              }
            >
              复制提示词
            </button>
          </footer>
        </dialog>
      )}
    </div>
  );
}
