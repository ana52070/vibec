import { useEffect, useMemo, useRef, useState } from 'react';
import { api, type Answer, type Block, type Draft, type Fn, type LoopState, type ProjectView } from '../api';
import { cppLanguage } from '@codemirror/lang-cpp';
import { highlightTree, classHighlighter } from '@lezer/highlight';
import { signatureFacts } from './inspectorFacts';
import RecentChanges from './RecentChanges';
import { Markdown } from '../loop/Markdown';
import {
  blockSteps,
  flattenSteps,
  isInterrupt,
  orderedCallIds,
  variableAccess,
  variableAccessSteps,
  type Step,
} from './frameworkModel';
import { loadFunctionBlocks, type FrameworkSelection } from './Framework';
import { applyStepDrafts, draftLabels, type DraftStep } from './draftModel';
import { scrollSourceContainerToHighlight } from './sourceScroll';

const THREAD_DOT_COLORS = [
  '#4f83c7',
  '#4ea15c',
  '#c49a2b',
  '#8968be',
  '#d67247',
  '#479c95',
  '#c26693',
  '#768aa1',
] as const;

const NORMAL_COLOR_SLOTS = [0, 1, 2, 3, 5, 6, 7] as const;

const STATUS_LABELS = {
  fresh: '说明最新',
  stale: '说明过期',
  missing: '说明缺失',
} as const;

function Source({
  file,
  from,
  to,
  hiFrom,
  hiTo,
  version,
  open,
}: {
  file: string;
  from: number;
  to: number;
  hiFrom?: number;
  hiTo?: number;
  version: number;
  open: boolean;
}) {
  const [source, setSource] = useState<string | null>(null);
  const [error, setError] = useState('');
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let live = true;
    setSource(null);
    setError('');
    if (from > 0 && file) {
      api.readFile(file).then(
        s => {
          if (live) setSource(s);
        },
        e => {
          if (live) setError(String(e));
        },
      );
    }
    return () => {
      live = false;
    };
  }, [file, from, version]);

  const parsed = useMemo(() => {
    if (source === null || from <= 0) return null;
    const allLines = source.split(/\r?\n/);
    const start = Math.max(1, from);
    const end = Math.min(allLines.length, to);
    if (end < start) {
      return { start, slice: [] as string[], tokens: [] as { from: number; to: number; classes: string }[] };
    }
    const slice = allLines.slice(start - 1, end);
    const code = slice.join('\n');
    const tokens: { from: number; to: number; classes: string }[] = [];
    highlightTree(cppLanguage.parser.parse(code), classHighlighter, (tFrom, tTo, classes) => {
      tokens.push({ from: tFrom, to: tTo, classes });
    });
    return { start, slice, tokens };
  }, [source, from, to]);

  useEffect(() => {
    if (!open || !parsed || !hiFrom || hiFrom <= 0) return;
    const reduce = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    const container = boxRef.current;
    const hiEl = container?.querySelector('.hi');
    scrollSourceContainerToHighlight(container, hiEl, { open, reduceMotion: !!reduce });
  }, [open, parsed, hiFrom, hiTo]);

  if (from <= 0) return <p className="fw-ins-muted">草稿函数，尚未写入源码</p>;
  if (error) return <p className="fw-ins-error" role="alert">读取失败：{error}</p>;
  if (!parsed) return <p className="fw-ins-muted">读取源码…</p>;

  const hStart = hiFrom && hiFrom > 0 ? hiFrom : -1;
  const hEnd = hiTo && hiTo > 0 ? hiTo : hStart;
  let offset = 0;

  return (
    <div ref={boxRef} className="fw-source" aria-label="对应源代码">
      {parsed.slice.map((text, i) => {
        const ln = parsed.start + i;
        const lineStart = offset;
        offset += text.length + 1;
        const lineEnd = lineStart + text.length;
        const spans = [];
        let cursor = lineStart;
        for (const t of parsed.tokens) {
          if (t.to <= lineStart || t.from >= lineEnd) continue;
          const a = Math.max(t.from, lineStart);
          const b = Math.min(t.to, lineEnd);
          if (a > cursor) spans.push(text.slice(cursor - lineStart, a - lineStart));
          spans.push(
            <span key={a} className={t.classes}>
              {text.slice(a - lineStart, b - lineStart)}
            </span>,
          );
          cursor = b;
        }
        if (cursor < lineEnd) spans.push(text.slice(cursor - lineStart));
        const highlighted = ln >= hStart && ln <= hEnd;
        return (
          <div key={ln} className={highlighted ? 'hi' : ''}>
            <b>{ln}</b>
            <code>{spans.length ? spans : ' '}</code>
          </div>
        );
      })}
    </div>
  );
}

interface Props {
  project: ProjectView;
  selection: FrameworkSelection;
  version: number;
  loopState?: LoopState | null;
  drafts?: Draft[];
  draftIssueIds?: Record<string, number>;
  editing?: boolean;
  expandedTools?: string[];
  onDraft?: (d: Draft) => void;
  onNewFunction?: (fn: Fn, step: Step) => void;
  onToggleTool?: (id: string) => void;
  note: string;
  onNote: (text: string) => void;
  answer?: Answer;
  onAnswer: (a: Answer | null) => void;
  onClose: () => void;
  onOpen: (file: string, line: number) => void;
  onSelect: (s: FrameworkSelection) => void;
  onAnnotate: (id: string) => void;
}

export default function FrameworkInspector(p: Props) {
  const { project, selection, version, onOpen, onSelect } = p;
  const isVariable = selection.kind === 'variable';
  const fn = isVariable ? undefined : project.functions.find(f => f.id === selection.fnId);
  const step = selection.kind === 'step' ? selection.step : undefined;
  const variable = isVariable ? project.globals.find(v => v.name === selection.name) : undefined;
  const name = fn?.name ?? (isVariable ? selection.name : '新函数');
  const file = fn?.file ?? variable?.file ?? '';
  const line = fn?.line ?? variable?.line ?? 0;

  const [note, setNote] = useState(p.note);
  useEffect(() => {
    setNote(p.note);
  }, [name, p.note]);

  const fnKey = fn ? `${fn.id}:${fn.hash}` : '';
  const [blocksMap, setBlocksMap] = useState<Record<string, Block[]>>({});
  const [blockError, setBlockError] = useState('');
  const [hoveredStep, setHoveredStep] = useState<Step | null>(null);
  const [sourceOpen, setSourceOpen] = useState(true);
  const [editor, setEditor] = useState<{ step?: Step; add: boolean; text: string } | null>(null);

  const loadFnBlocks = (targetFn: Fn) => {
    const key = `${targetFn.id}:${targetFn.hash}`;
    if (targetFn.hash === 'draft') {
      setBlocksMap(old => ({ ...old, [key]: [] }));
      return;
    }
    setBlockError('');
    loadFunctionBlocks(project.root, targetFn).then(
      bs => setBlocksMap(old => ({ ...old, [key]: bs })),
      e => setBlockError(String(e)),
    );
  };

  useEffect(() => {
    if (!fn) return;
    setBlockError('');
    if (blocksMap[fnKey]) return;
    loadFnBlocks(fn);
  }, [fnKey, project.root, version]);

  useEffect(() => {
    setEditor(null);
    setHoveredStep(null);
  }, [fnKey]);

  const blocks = fn ? blocksMap[fnKey] : undefined;
  const rawSteps = useMemo(() => (fn && blocks ? blockSteps(fn, blocks) : []), [fn, blocks]);
  const reads = useMemo(
    () => fn?.globals.filter(gName => variableAccessSteps(rawSteps, gName).some(access => access.read)) ?? [],
    [fn, rawSteps],
  );
  const fnDrafts = useMemo(() => (fn ? (p.drafts ?? []).filter(d => d.fnId === fn.id) : []), [fn, p.drafts]);
  const steps = useMemo(() => {
    if (!fn) return [];
    const link = (ss: Step[]): Step[] =>
      ss.map(s => ({
        ...s,
        children: link(s.children),
        calls: [
          ...s.calls,
          ...fnDrafts.filter(d => d.kind === 'new_fn' && d.stepKey === s.id).map(d => String(d.meta?.targetId)),
        ],
      }));
    return link(applyStepDrafts(rawSteps, fnDrafts));
  }, [fn, rawSteps, fnDrafts]);

  const flatSteps = useMemo(() => flattenSteps(steps), [steps]);
  const activeStep = hoveredStep ?? step;
  const hiFrom = activeStep && activeStep.block.line > 0 ? activeStep.block.line : undefined;
  const hiTo = activeStep && activeStep.block.endLine > 0 ? activeStep.block.endLine : hiFrom;

  const threadColors = useMemo(() => {
    const map = new Map<string, string>();
    const byId = new Map(project.functions.filter(f => !f.library).map(f => [f.id, f]));
    let normalColor = 0;
    for (const rootId of project.threadMap.roots) {
      const rootFn = byId.get(rootId);
      if (!rootFn) continue;
      map.set(
        rootId,
        isInterrupt(rootFn)
          ? THREAD_DOT_COLORS[4]
          : THREAD_DOT_COLORS[NORMAL_COLOR_SLOTS[normalColor++ % NORMAL_COLOR_SLOTS.length]],
      );
    }
    return map;
  }, [project.functions, project.threadMap.roots]);

  const emit = (kind: Draft['kind'], targetStep?: Step, after?: string, index?: number) => {
    if (!fn) return;
    p.onDraft?.({
      id: crypto.randomUUID(),
      kind,
      fnId: fn.id,
      stepKey: targetStep?.id,
      before: targetStep?.text,
      after,
      index,
    });
  };

  const saveEditor = () => {
    if (!editor) return;
    const t = editor.text.trim();
    if (t && (editor.add || t !== editor.step?.text)) {
      emit(
        editor.add ? 'add' : 'modify',
        editor.step,
        t,
        editor.step ? Math.max(0, flatSteps.findIndex(s => s.id === editor.step!.id)) : undefined,
      );
    }
    setEditor(null);
  };

  const inlineInput = () => (
    <input
      autoFocus
      className="fw-inline"
      aria-label={editor?.add ? '新增步骤白话' : '改写步骤白话'}
      placeholder="写下这一步要做什么"
      value={editor?.text ?? ''}
      onChange={e => setEditor(v => (v ? { ...v, text: e.target.value } : v))}
      onClick={e => e.stopPropagation()}
      onBlur={saveEditor}
      onKeyDown={e => {
        e.stopPropagation();
        if (e.key === 'Enter') saveEditor();
        if (e.key === 'Escape') setEditor(null);
      }}
    />
  );

  const renderSteps = (list: Step[], depth = 0) =>
    list.map((raw, index) => {
      const s = raw as DraftStep;
      const active = step?.id === s.id;
      const hovered = hoveredStep?.id === s.id;
      const lockedIssueId = s.draftId ? p.draftIssueIds?.[s.draftId] : undefined;
      const isLockedDraft = lockedIssueId !== undefined;
      const showMeta = s.block.line > 0 || s.calls.length > 0 || !!(!isLockedDraft && p.editing && p.onDraft && fn);
      const isEditingThis = !isLockedDraft && editor?.step?.id === s.id && !editor.add;
      const stepButtons = [
        ['✎', '改写这一步'],
        ['↑', '上移'],
        ['↓', '下移'],
        ['＋', '在下面加一步'],
        ...(p.onNewFunction ? ([['↗', '从这一步调用新函数']] as const) : []),
        ['✕', '删掉这一步'],
      ] as const;

      return (
        <div key={s.id} className="fw-ins-step-node">
          <div
            className={`fw-ins-step ${s.block.kind === 'if' || s.block.kind === 'switch' ? 'decision' : ''} ${s.missing ? 'missing' : ''} ${active ? 'selected' : ''} ${hovered ? 'is-hovered' : ''} ${s.draftKind ? 'draft-' + s.draftKind : ''} ${isLockedDraft ? 'is-locked' : ''}`}
            style={{ marginLeft: depth * 12 }}
            role="button"
            tabIndex={0}
            aria-label={`${s.text}${s.block.line > 0 ? ` · 第 ${s.block.line} 行` : ''}`}
            onMouseEnter={() => setHoveredStep(s)}
            onMouseLeave={() => setHoveredStep(curr => (curr?.id === s.id ? null : curr))}
            onFocus={() => setHoveredStep(s)}
            onBlur={() => setHoveredStep(curr => (curr?.id === s.id ? null : curr))}
            onKeyDown={e => {
              if ((e.key === 'Enter' || e.key === ' ') && fn) {
                e.preventDefault();
                onSelect({ kind: 'step', fnId: fn.id, step: s });
              }
            }}
            onClick={() => {
              if (fn) onSelect({ kind: 'step', fnId: fn.id, step: s });
            }}
          >
            {s.draftKind && <small className="fw-draft-label"><span>{draftLabels[s.draftKind]}</span>{isLockedDraft && <span className="fw-draft-lock">#{lockedIssueId} · 待 PR</span>}</small>}
            {s.before && s.before !== s.text && <del className="fw-before">{s.before}</del>}
            {isEditingThis ? (
              inlineInput()
            ) : (
              <div className="fw-ins-step-text">
                {s.block.kind === 'loop' && <span className="fw-loop">↻ </span>}
                {s.branch && <small className="fw-ins-branch">{s.branch} → </small>}
                <span>{s.text}</span>
              </div>
            )}
            {showMeta && (
              <div className="fw-ins-step-meta">
                <div className="fw-ins-step-meta-l">
                  {s.block.line > 0 && <span className="fw-ins-step-line">L{s.block.line}</span>}
                  {!!s.calls.length && (
                    <span className="fw-ins-step-call" title={s.calls.join('、')}>
                      ↗ {s.calls.join(' · ')}
                    </span>
                  )}
                </div>
                {!isLockedDraft && p.editing && p.onDraft && fn && (
                  <div
                    className="fw-ins-step-actions"
                    onClick={e => e.stopPropagation()}
                    onKeyDown={e => e.stopPropagation()}
                  >
                    {stepButtons.map(([symbol, label]) => (
                      <button
                        key={label}
                        type="button"
                        title={label}
                        aria-label={label}
                        onClick={() => {
                          if (symbol === '✎') setEditor({ step: s, add: false, text: s.text });
                          else if (symbol === '＋') setEditor({ step: s, add: true, text: '' });
                          else if (symbol === '↗') p.onNewFunction?.(fn, s);
                          else if (symbol === '✕') emit('delete', s);
                          else {
                            emit(
                              'move',
                              s,
                              undefined,
                              Math.max(0, Math.min(list.length - 1, index + (symbol === '↑' ? -1 : 1))),
                            );
                          }
                        }}
                      >
                        {symbol}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
          {editor?.step?.id === s.id && editor.add && (
            <div className="fw-ins-step draft-add" style={{ marginLeft: depth * 12 }}>
              {inlineInput()}
            </div>
          )}
          {renderSteps(s.children, depth + 1)}
        </div>
      );
    });

  const roots = fn
    ? project.threadMap.roots.filter(r => r === fn.id || project.threadMap.groups[r]?.includes(fn.id))
    : [];
  const draftCalls = useMemo(
    () =>
      fn
        ? (p.drafts ?? [])
            .filter(d => d.kind === 'add_call' && d.fnId === fn.id && d.after)
            .map(d => ({ from: fn.id, to: d.after!, kind: 'call' as const, inferred: false }))
        : [],
    [fn, p.drafts],
  );
  const orderedOutIds = useMemo(() => {
    if (!fn) return [];
    const proj = draftCalls.length
      ? { functions: project.functions, edges: [...project.edges, ...draftCalls] }
      : project;
    return orderedCallIds(fn.id, rawSteps, proj);
  }, [fn, rawSteps, project, draftCalls]);
  const relatedInIds = fn
    ? [...new Set(project.edges.filter(e => e.kind === 'call' && e.to === fn.id).map(e => e.from))]
    : [];

  const renderFnChips = (ids: string[]) =>
    [...new Set(ids)].map(id => {
      const f = project.functions.find(x => x.id === id);
      return f ? (
        <button key={id} type="button" onClick={() => onSelect({ kind: 'function', fnId: id })}>
          {f.name}
        </button>
      ) : null;
    });

  const callListItems = orderedOutIds
    .map((id, idx) => {
      const f = project.functions.find(x => x.id === id);
      if (!f || f.library) return null;
      return (
        <li key={id} className="fw-rel-item">
          <span className="fw-rel-idx">{idx + 1}.</span>
          <button
            type="button"
            className="fw-rel-fn"
            title={f.annotation?.summary || '缺说明'}
            onClick={() => onSelect({ kind: 'function', fnId: id })}
          >
            {f.name}
          </button>
        </li>
      );
    })
    .filter(Boolean);

  const renderVarChips = (names: string[]) =>
    [...new Set(names)].map(vname => (
      <button key={vname} type="button" onClick={() => onSelect({ kind: 'variable', name: vname })}>
        {vname}
      </button>
    ));

  const findings =
    project.findings?.filter(f =>
      fn
        ? f.function === fn.id || (!f.function && f.file === fn.file && f.line >= fn.line && f.line <= fn.endLine)
        : f.related?.includes(`g:${name}`),
    ) ?? [];
  const readers = project.functions.filter(f => f.globals.includes(name));
  const writers = project.functions.filter(f => f.writes.includes(name));
  const facts = fn ? signatureFacts(fn.signature, fn.name) : { parameters: [] };
  const jumpLine = hiFrom || line;

  return (
    <aside className="fw-inspector" aria-label="画布检查器">
      <header className="fw-ins-top">
        <div className="fw-ins-title">
          <strong>{name}</strong>
          <button type="button" aria-label="关闭检查器" onClick={p.onClose}>
            ×
          </button>
        </div>
        {file && (
          <button
            type="button"
            className="fw-ins-location"
            title={file}
            onClick={() => onOpen(file, jumpLine)}
          >
            {file}:{jumpLine}
          </button>
        )}
        <div className="fw-ins-tags">
          {fn && <span className={`fw-ins-tag is-${fn.status}`}>{STATUS_LABELS[fn.status]}</span>}
          {roots.map(id => {
            const rootFn = project.functions.find(f => f.id === id);
            if (!rootFn) return null;
            return (
              <span key={id} className="fw-ins-tag is-thread">
                <i
                  className="fw-ins-thread-dot"
                  style={{ background: threadColors.get(id) ?? THREAD_DOT_COLORS[7] }}
                  aria-hidden="true"
                />
                {rootFn.name}
              </span>
            );
          })}
          {variable && <span className="fw-ins-tag">{variable.ty}</span>}
          {variable?.isConst && <span className="fw-ins-tag">const</span>}
        </div>
        {(fn || file) && (
          <div className="fw-ins-actions">
            {fn && (
              <button type="button" onClick={() => p.onAnnotate(fn.id)}>
                补写说明
              </button>
            )}
            {file && (
              <button type="button" onClick={() => onOpen(file, jumpLine)}>
                在编辑器打开
              </button>
            )}
          </div>
        )}
      </header>

      <section className="fw-ins-summary-sec">
        <h3>主要介绍</h3>
        {fn ? (
          <>
            <Markdown
              text={fn.annotation?.summary}
              empty="尚无白话说明，可点击上方「补写说明」生成。"
              compact
              className="fw-ins-md"
            />
            {fn.annotation?.note?.trim() && (
              <div className="fw-ins-note-card">
                <span className="fw-ins-note-label">提醒</span>
                <Markdown text={fn.annotation.note} compact className="fw-ins-md" />
              </div>
            )}
          </>
        ) : (
          <div className="fw-ins-var-summary">
            <p>
              类型：<code>{variable?.ty ?? '未知类型'}</code>
            </p>
            <p className="fw-ins-muted">
              共 {readers.length} 处读取 · {writers.length} 处写入
            </p>
          </div>
        )}
      </section>

      {fn && (
        <section className="fw-ins-steps-sec">
          <h3>
            <span>白话步骤</span>
            <small className="fw-ins-badge">{flatSteps.length}</small>
            {hiFrom && (
              <span className="fw-ins-step-hint">
                L{hiFrom}
                {hiTo && hiTo > hiFrom ? `–L${hiTo}` : ''}
              </span>
            )}
          </h3>
          {blocks ? (
            <div className="fw-ins-steps">
              {steps.length ? renderSteps(steps) : <p className="fw-ins-muted">没有可展示的逻辑块</p>}
            </div>
          ) : blockError ? (
            <button type="button" className="fw-ins-retry" onClick={() => loadFnBlocks(fn)}>
              加载失败 · 重试
            </button>
          ) : (
            <p className="fw-ins-muted">正在读取逻辑块…</p>
          )}
          {p.editing &&
            p.onDraft &&
            (editor?.add && !editor.step ? (
              <div className="fw-ins-step draft-add">{inlineInput()}</div>
            ) : (
              <button
                type="button"
                className="fw-ins-add-step"
                onClick={() => setEditor({ add: true, text: '' })}
              >
                ＋ 加一步
              </button>
            ))}
        </section>
      )}

      {fn && (
        <section className="fw-ins-source-sec">
          <details
            className="fw-ins-source-details"
            open={sourceOpen}
            onToggle={e => setSourceOpen(e.currentTarget.open)}
          >
            <summary className="fw-ins-source-summary">
              <span className="fw-ins-chevron" aria-hidden="true" />
              <span>源代码</span>
              {line > 0 && fn.endLine >= line && (
                <span className="fw-ins-source-range">
                  L{line}–L{fn.endLine}
                </span>
              )}
              {hiFrom && (
                <span className="fw-ins-source-hi">
                  高亮 L{hiFrom}
                  {hiTo && hiTo > hiFrom ? `–L${hiTo}` : ''}
                </span>
              )}
            </summary>
            <div className="fw-ins-source-body">
              {file ? (
                <Source file={file} from={line} to={fn.endLine} hiFrom={hiFrom} hiTo={hiTo} version={version} open={sourceOpen} />
              ) : (
                <p className="fw-ins-muted">草稿函数，尚未写入源码</p>
              )}
            </div>
          </details>
        </section>
      )}

      {fn && (facts.parameters.length || facts.returns || reads.length || fn.writes.length) ? (
        <section>
          <h3>输入与输出</h3>
          <dl className="fw-io">
            {!!facts.parameters.length && (
              <div>
                <dt>参数</dt>
                <dd>
                  {facts.parameters.map((x, i) => (
                    <div key={i}>
                      <code>{x}</code>
                    </div>
                  ))}
                </dd>
              </div>
            )}
            {facts.returns && (
              <div>
                <dt>返回值</dt>
                <dd>
                  <code>{facts.returns}</code>
                </dd>
              </div>
            )}
            {!!reads.length && (
              <div>
                <dt>读取</dt>
                <dd>
                  {reads.map(n => {
                    const v = project.globals.find(x => x.name === n);
                    return (
                      <div key={n} className="fw-io-var">
                        {renderVarChips([n])}
                        {v && <code> : {v.ty}</code>}
                      </div>
                    );
                  })}
                </dd>
              </div>
            )}
            {!!fn.writes.length && (
              <div>
                <dt>写入</dt>
                <dd>
                  {fn.writes.map(n => {
                    const v = project.globals.find(x => x.name === n);
                    return (
                      <div key={n} className="fw-io-var">
                        {renderVarChips([n])}
                        {v && <code> : {v.ty}</code>}
                      </div>
                    );
                  })}
                </dd>
              </div>
            )}
          </dl>
        </section>
      ) : null}

      <section>
        <h3>上下游</h3>
        {fn ? (
          relatedInIds.length || callListItems.length ? (
            <dl className="fw-relations">
              {!!relatedInIds.length && (
                <div>
                  <dt>被谁调用</dt>
                  <dd>{renderFnChips(relatedInIds)}</dd>
                </div>
              )}
              {!!callListItems.length && (
                <div>
                  <dt>调用了谁</dt>
                  <dd>
                    <ol className="fw-rel-ordered">{callListItems}</ol>
                  </dd>
                </div>
              )}
            </dl>
          ) : (
            <p className="fw-ins-muted">暂无直接调用关系</p>
          )
        ) : (
          <dl className="fw-relations">
            <div>
              <dt>读取</dt>
              <dd>{readers.length ? renderFnChips(readers.map(f => f.id)) : <span className="fw-ins-muted">无</span>}</dd>
            </div>
            <div>
              <dt>写入</dt>
              <dd>{writers.length ? renderFnChips(writers.map(f => f.id)) : <span className="fw-ins-muted">无</span>}</dd>
            </div>
          </dl>
        )}
      </section>

      {isVariable && <VariableSteps project={project} name={name} onSelect={onSelect} />}

      {fn && (
        <section>
          <h3>最近改动</h3>
          <RecentChanges fn={fn} root={project.root} version={version} state={p.loopState} onOpen={onOpen} />
        </section>
      )}

      {!!findings.length && (
        <section>
          <h3>
            <span>代码检查</span>
            <small className="fw-ins-badge is-warn">{findings.length}</small>
          </h3>
          {findings.map((f, i) => (
            <button
              key={i}
              type="button"
              className={`fw-ins-finding is-${f.severity}`}
              onClick={() => onOpen(f.file, f.line)}
            >
              <span>
                {f.rule} · L{f.line}
              </span>
              {f.message}
            </button>
          ))}
        </section>
      )}

      <section>
        <h3>笔记</h3>
        <textarea
          aria-label="画布笔记"
          placeholder="写下笔记…"
          value={note}
          onChange={e => setNote(e.target.value)}
          onBlur={() => {
            if (note !== p.note) p.onNote(note);
          }}
        />
      </section>
    </aside>
  );
}

export function VariableSteps({
  project,
  name,
  onSelect,
}: {
  project: ProjectView;
  name: string;
  onSelect: (s: FrameworkSelection) => void;
}) {
  const [entries, setEntries] = useState<{ fn: Fn; step: Step; read: boolean; write: boolean }[]>([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let disposed = false;
    setEntries([]);
    setError('');
    setLoading(true);
    const users = project.functions.filter(f => !f.library && (f.globals.includes(name) || f.writes.includes(name)));
    let index = 0;
    const worker = async () => {
      while (index < users.length && !disposed) {
        const fn = users[index++];
        try {
          const steps = flattenSteps(blockSteps(fn, await loadFunctionBlocks(project.root, fn)));
          if (!disposed) {
            setEntries(old => [
              ...old,
              ...steps
                .filter(s => !s.children.length)
                .flatMap(step => {
                  const a = variableAccess(step.block.code, name);
                  return a.read || a.write ? [{ fn, step, ...a }] : [];
                }),
            ]);
          }
        } catch (e) {
          if (!disposed) setError(String(e));
        }
      }
    };
    void Promise.all(Array.from({ length: Math.min(4, users.length) }, worker)).then(() => {
      if (!disposed) setLoading(false);
    });
    return () => {
      disposed = true;
    };
  }, [project, name]);

  return (
    <section className="fw-variable-steps">
      <h3>相关步骤</h3>
      {entries.map(e => {
        const accessLabel = [e.write && '写', e.read && '读'].filter(Boolean).join(' / ');
        return (
          <button
            key={e.step.id}
            type="button"
            onClick={() => onSelect({ kind: 'step', fnId: e.fn.id, step: e.step })}
          >
            <strong>
              {accessLabel} · {e.fn.name}:{e.step.block.line}
            </strong>
            <span>{e.step.text}</span>
          </button>
        );
      })}
      {loading && <p className="fw-ins-muted">读取相关函数…</p>}
      {!loading && !entries.length && <p className="fw-ins-muted">没有可定位的直接读写步骤</p>}
      {error && (
        <p className="fw-ins-error" role="alert">
          部分函数读取失败：{error}
        </p>
      )}
    </section>
  );
}
