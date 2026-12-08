import { useEffect, useMemo, useRef, useState } from 'react';
import { api, type Answer, type Block, type Draft, type Fn, type LoopState, type ProjectView } from '../api';
import {cppLanguage} from '@codemirror/lang-cpp';
import {highlightTree, classHighlighter} from '@lezer/highlight';
import {signatureFacts} from './inspectorFacts';
import RecentChanges from './RecentChanges';
import { blockSteps, flattenSteps, orderedCallIds, variableAccess, variableAccessSteps, type Step } from './frameworkModel';
import { loadFunctionBlocks, type FrameworkSelection } from './Framework';
import { applyStepDrafts, draftLabels, type DraftStep } from './draftModel';

function Source({ file, from, to, hiFrom, hiTo, version }: { file: string; from: number; to: number; hiFrom?: number; hiTo?: number; version: number }) {
  const [source, setSource] = useState<string | null>(null);
  const [error, setError] = useState('');
  const boxRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let live = true;
    setSource(null);
    setError('');
    if (from > 0 && file) {
      api.readFile(file).then(s => { if (live) setSource(s); }, e => { if (live) setError(String(e)); });
    }
    return () => { live = false; };
  }, [file, from, version]);
  useEffect(() => {
    if (!source || !hiFrom) return;
    boxRef.current?.querySelector('.hi')?.scrollIntoView({ block: 'nearest' });
  }, [source, hiFrom, hiTo]);
  if (from <= 0) return <p className="fw-ins-muted">草稿步骤</p>;
  const lines = source?.split(/\r?\n/);
  const start = Math.max(1, from);
  const end = Math.min(lines?.length ?? 0, to);
  const hStart = hiFrom && hiFrom > 0 ? hiFrom : -1;
  const hEnd = hiTo && hiTo > 0 ? hiTo : hStart;
  const code=lines?.slice(start-1,end).join('\n')??'';
  const tokens:{from:number;to:number;classes:string}[]=[];
  highlightTree(cppLanguage.parser.parse(code),classHighlighter,(from,to,classes)=>tokens.push({from,to,classes}));
  let offset=0;
  return error ? <p role="alert">读取失败：{error}</p>
    : lines ? (
      <div ref={boxRef} className="fw-source" aria-label="对应源代码">
        {lines.slice(start - 1, end).map((text, i) => {
          const ln = start + i;
          const from=offset;offset+=text.length+1;const spans=[];let cursor=from;
          for(const t of tokens.filter(t=>t.to>from&&t.from<from+text.length)){const a=Math.max(t.from,from),b=Math.min(t.to,from+text.length);if(a>cursor)spans.push(text.slice(cursor-from,a-from));spans.push(<span key={a} className={t.classes}>{text.slice(a-from,b-from)}</span>);cursor=b;}
          if(cursor<from+text.length)spans.push(text.slice(cursor-from));
          return <div key={ln} className={ln >= hStart && ln <= hEnd ? 'hi' : ''}><b>{ln}</b><code>{spans.length?spans:' '}</code></div>;
        })}
      </div>
    )
      : <p className="fw-ins-muted">读取源码…</p>;
}

interface Props {
  project: ProjectView;
  selection: FrameworkSelection;
  version: number;
  loopState?: LoopState | null;
  drafts?: Draft[];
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
  const fn = selection.kind === 'variable' ? undefined : project.functions.find(f => f.id === selection.fnId);
  const step = selection.kind === 'step' ? selection.step : undefined;
  const variable = selection.kind === 'variable' ? project.globals.find(v => v.name === selection.name) : undefined;
  const name = fn?.name ?? (selection.kind === 'variable' ? selection.name : '新函数');
  const file = fn?.file ?? variable?.file ?? '', line = fn?.line ?? variable?.line ?? 0;
  const [note, setNote] = useState(p.note);
  useEffect(() => { setNote(p.note); }, [name, p.note]);

  const fnKey = fn ? `${fn.id}:${fn.hash}` : '';
  const [blocksMap, setBlocksMap] = useState<Record<string, Block[]>>({});
  const [blockError, setBlockError] = useState<string>('');
  const loadFnBlocks = (targetFn: Fn) => {
    const key = `${targetFn.id}:${targetFn.hash}`;
    if (targetFn.hash === 'draft') { setBlocksMap(old => ({ ...old, [key]: [] })); return; }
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

  const blocks = fn ? blocksMap[fnKey] : undefined;
  const rawSteps = useMemo(() => (fn && blocks ? blockSteps(fn, blocks) : []), [fn, blocks]);
  const reads=useMemo(()=>fn?.globals.filter(name=>variableAccessSteps(rawSteps,name).some(access=>access.read))??[],[fn,rawSteps]);
  const fnDrafts = useMemo(() => (fn ? (p.drafts ?? []).filter(d => d.fnId === fn.id) : []), [fn, p.drafts]);
  const steps = useMemo(() => {
    if (!fn) return [];
    const link = (ss: Step[]): Step[] => ss.map(s => ({
      ...s,
      children: link(s.children),
      calls: [...s.calls, ...fnDrafts.filter(d => d.kind === 'new_fn' && d.stepKey === s.id).map(d => String(d.meta?.targetId))],
    }));
    return link(applyStepDrafts(rawSteps, fnDrafts));
  }, [fn, rawSteps, fnDrafts]);

  const [editor, setEditor] = useState<{ step?: Step; add: boolean; text: string } | null>(null);
  useEffect(() => { setEditor(null); }, [fnKey]);
  const flatSteps = useMemo(() => flattenSteps(steps), [steps]);
  const emit = (kind: Draft['kind'], targetStep?: Step, after?: string, index?: number) => {
    if (!fn) return;
    p.onDraft?.({ id: crypto.randomUUID(), kind, fnId: fn.id, stepKey: targetStep?.id, before: targetStep?.text, after, index });
  };
  const saveEditor = () => {
    if (!editor) return;
    const t = editor.text.trim();
    if (t && (editor.add || t !== editor.step?.text)) {
      emit(editor.add ? 'add' : 'modify', editor.step, t, editor.step ? Math.max(0, flatSteps.findIndex(s => s.id === editor.step!.id)) : undefined);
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
      onChange={e => setEditor(v => v ? { ...v, text: e.target.value } : v)}
      onClick={e => e.stopPropagation()}
      onBlur={saveEditor}
      onKeyDown={e => {
        e.stopPropagation();
        if (e.key === 'Enter') saveEditor();
        if (e.key === 'Escape') setEditor(null);
      }}
    />
  );

  const renderSteps = (list: Step[], depth = 0) => list.map((raw, index) => {
    const s = raw as DraftStep;
    const active = step?.id === s.id;
    return (
      <div key={s.id}>
        <div
          className={`fw-ins-step ${s.block.kind === 'if' || s.block.kind === 'switch' ? 'decision' : ''} ${s.missing ? 'missing' : ''} ${active ? 'selected' : ''} ${s.draftKind ? 'draft-' + s.draftKind : ''}`}
          style={{ marginLeft: depth * 12 }}
          role="button"
          tabIndex={0}
          aria-label={`${s.text}${s.block.line > 0 ? ` · 第 ${s.block.line} 行` : ''}`}
          onKeyDown={e => { if (e.key === 'Enter' && fn) onSelect({ kind: 'step', fnId: fn.id, step: s }); }}
          onClick={() => { if (fn) onSelect({ kind: 'step', fnId: fn.id, step: s }); }}
        >
          {s.draftKind && <small className="fw-draft-label">{draftLabels[s.draftKind]}</small>}
          {s.before && s.before !== s.text && <del className="fw-before">{s.before}</del>}
          {editor?.step?.id === s.id && !editor.add ? inlineInput() : (
            <span className="fw-ins-step-text">
              {s.block.kind === 'loop' && <span className="fw-loop">↻ </span>}
              {s.branch && <small>{s.branch} → </small>}
              {s.text}
            </span>
          )}
          {s.block.line > 0 && <small className="fw-ins-step-line">:{s.block.line}</small>}
          {!!s.calls.length && <small className="fw-call" title={s.calls.join('、')}>↗ {s.calls.join(' · ')}</small>}
          {p.editing && p.onDraft && fn && (
            <div className="fw-edit-tools" onClick={e => e.stopPropagation()}>
              {([
                ['✎', '改写这一步'],
                ['↑', '上移'],
                ['↓', '下移'],
                ['＋', '在下面加一步'],
                ...(p.onNewFunction ? [['↗', '从这一步调用新函数'] as const] : []),
                ['✕', '删掉这一步'],
              ] as const).map(([symbol, label]) => (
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
                    else emit('move', s, undefined, Math.max(0, Math.min(list.length - 1, index + (symbol === '↑' ? -1 : 1))));
                  }}
                >
                  {symbol}
                </button>
              ))}
            </div>
          )}
        </div>
        {editor?.step?.id === s.id && editor.add && <div className="fw-ins-step draft-add">{inlineInput()}</div>}
        {renderSteps(s.children, depth + 1)}
      </div>
    );
  });

  const roots = fn ? project.threadMap.roots.filter(r => r === fn.id || project.threadMap.groups[r]?.includes(fn.id)) : [];
  const draftCalls = useMemo(
    () => (fn ? (p.drafts ?? []).filter(d => d.kind === 'add_call' && d.fnId === fn.id && d.after).map(d => ({ from: fn.id, to: d.after!, kind: 'call' as const, inferred: false })) : []),
    [fn, p.drafts],
  );
  const orderedOutIds = useMemo(() => {
    if (!fn) return [];
    const proj = draftCalls.length ? { functions: project.functions, edges: [...project.edges, ...draftCalls] } : project;
    return orderedCallIds(fn.id, rawSteps, proj);
  }, [fn, rawSteps, project, draftCalls]);
  const relatedInIds = fn ? [...new Set(project.edges.filter(e => e.kind === 'call' && e.to === fn.id).map(e => e.from))] : [];
  const functions = (ids: string[]) => [...new Set(ids)].map(id => {
    const f = project.functions.find(x => x.id === id);
    return f ? <button key={id} onClick={() => onSelect({ kind: 'function', fnId: id })}>{f.name}</button> : null;
  });
  const callListItems = orderedOutIds.map((id, idx) => {
    const f = project.functions.find(x => x.id === id);
    if (!f || f.library) return null;
    return (
      <li key={id} className="fw-rel-item">
        <span className="fw-rel-idx">{idx + 1}.</span>
        <button className="fw-rel-fn" title={f.annotation?.summary || '缺说明'} onClick={() => onSelect({ kind: 'function', fnId: id })}>{f.name}</button>

      </li>
    );
  }).filter(Boolean);

  const vars = (names: string[]) => [...new Set(names)].map(vname => <button key={vname} onClick={() => onSelect({ kind: 'variable', name: vname })}>{vname}</button>);
  const findings = project.findings?.filter(f => fn ? f.function === fn.id || (!f.function && f.file === fn.file && f.line >= fn.line && f.line <= fn.endLine) : f.related?.includes(`g:${name}`)) ?? [];
  const readers = project.functions.filter(f => f.globals.includes(name)), writers = project.functions.filter(f => f.writes.includes(name));
  const facts=fn?signatureFacts(fn.signature,fn.name):{parameters:[]};

  return (
    <aside className="fw-inspector" aria-label="画布检查器">
      <header className="fw-ins-top">
        <div className="fw-ins-title"><strong>{name}</strong><button aria-label="关闭检查器" onClick={p.onClose}>×</button></div>
        {file && <button className="fw-ins-location" title={file} onClick={() => onOpen(file, step?.block.line || line)}>{file}:{step?.block.line || line}</button>}
        <div className="fw-ins-tags">
          {fn && <span>{({ fresh: '说明最新', stale: '说明过期', missing: '说明缺失' })[fn.status]}</span>}
          {roots.map(id => <span key={id}>{project.functions.find(f => f.id === id)?.name}</span>)}
          {variable && <span>{variable.ty}</span>}

        </div>
      </header>
      <section>
        <h3>主要介绍</h3>
        <p>{fn?.annotation?.summary ?? (fn ? '尚无白话说明' : variable?.ty ?? name)}</p>
        {!!fn?.annotation?.steps?.length&&<p className="fw-ins-description">{fn.annotation.steps.join('；')}</p>}
        {fn&&<div className="fw-ins-actions"><button onClick={()=>p.onAnnotate(fn.id)}>补写说明</button><button onClick={()=>onOpen(file,line)}>在编辑器打开</button></div>}
      </section>
      {fn&&(facts.parameters.length||facts.returns||reads.length||fn.writes.length)?<section><h3>输入与输出</h3><dl className="fw-io">
       {!!facts.parameters.length&&<><dt>参数</dt><dd>{facts.parameters.map((x,i)=><div key={i}><code>{x}</code></div>)}</dd></>}
       {facts.returns&&<><dt>返回值</dt><dd><code>{facts.returns}</code></dd></>}
       {!!reads.length&&<><dt>读取</dt><dd>{reads.map(n=>{const v=project.globals.find(v=>v.name===n);return <div key={n}>{vars([n])}{v&&<code> : {v.ty}</code>}</div>;})}</dd></>}
       {!!fn.writes.length&&<><dt>写入</dt><dd>{fn.writes.map(n=>{const v=project.globals.find(v=>v.name===n);return <div key={n}>{vars([n])}{v&&<code> : {v.ty}</code>}</div>;})}</dd></>}
      </dl></section>:null}
      <section><h3>上下游</h3><dl className="fw-relations">{fn?<>
       {!!relatedInIds.length&&<div><dt>被谁调用</dt><dd>{functions(relatedInIds)}</dd></div>}
       {!!callListItems.length&&<div><dt>调用了谁</dt><dd><ol className="fw-rel-ordered">{callListItems}</ol></dd></div>}
      </>:<><div><dt>读取</dt><dd>{functions(readers.map(f=>f.id))}</dd></div><div><dt>写入</dt><dd>{functions(writers.map(f=>f.id))}</dd></div></>}</dl></section>
      {fn && (
        <section>
          <h3>源代码</h3>
          {file&&<Source file={file} from={line} to={fn.endLine} hiFrom={step?.block.line} hiTo={step?.block.endLine} version={version}/>}
          <details className="fw-ins-step-editor"><summary>编辑白话步骤（{flatSteps.length}）</summary>
          {blocks ? (
            <div className="fw-ins-steps">
              {steps.length ? renderSteps(steps) : <p className="fw-ins-muted">没有可展示的逻辑块</p>}
            </div>
          ) : blockError ? (
            <button onClick={() => loadFnBlocks(fn)}>加载失败 · 重试</button>
          ) : (
            <p className="fw-ins-muted">正在读取逻辑块…</p>
          )}
          {p.editing && p.onDraft && (
            editor?.add && !editor.step
              ? <div className="fw-ins-step draft-add">{inlineInput()}</div>
              : <button type="button" className="fw-ins-add-step" onClick={() => setEditor({ add: true, text: '' })}>＋ 加一步</button>
          )}
          </details>
        </section>
      )}
      {fn&&<section><h3>最近改动</h3><RecentChanges fn={fn} root={project.root} version={version} state={p.loopState} onOpen={onOpen}/></section>}
      {(
        <section>
          <h3>笔记</h3>
          <textarea aria-label="画布笔记" placeholder="写下笔记…" value={note} onChange={e => setNote(e.target.value)} onBlur={() => { if (note !== p.note) p.onNote(note); }} />
        </section>
      )}

      {!!findings.length && (
        <section>
          <h3>代码检查</h3>
          {findings.map((f, i) => <button key={i} className="fw-ins-finding" onClick={() => onOpen(f.file, f.line)}><span>{f.rule} · {f.line}</span>{f.message}</button>)}
        </section>
      )}
      {selection.kind === 'variable' && <VariableSteps project={project} name={name} onSelect={onSelect} />}
    </aside>
  );
}

export function VariableSteps({ project, name, onSelect }: { project: ProjectView; name: string; onSelect: (s: FrameworkSelection) => void }) {
  const [entries, setEntries] = useState<{ fn: Fn; step: Step; read: boolean; write: boolean }[]>([]), [error, setError] = useState(''), [loading, setLoading] = useState(true);
  useEffect(() => {
    let disposed = false; setEntries([]); setError(''); setLoading(true);
    const users = project.functions.filter(f => !f.library && (f.globals.includes(name) || f.writes.includes(name)));
    let index = 0;
    const worker = async () => {
      while (index < users.length && !disposed) {
        const fn = users[index++];
        try {
          const steps = flattenSteps(blockSteps(fn, await loadFunctionBlocks(project.root, fn)));
          if (!disposed) setEntries(old => [...old, ...steps.filter(s => !s.children.length).flatMap(step => { const a = variableAccess(step.block.code, name); return a.read || a.write ? [{ fn, step, ...a }] : []; })]);
        } catch (e) { if (!disposed) setError(String(e)); }
      }
    };
    void Promise.all(Array.from({ length: Math.min(4, users.length) }, worker)).then(() => { if (!disposed) setLoading(false); });
    return () => { disposed = true; };
  }, [project, name]);
  return <section className="fw-variable-steps"><div className="ins-h">相关步骤</div>{entries.map(e => <button key={e.step.id} onClick={() => onSelect({ kind: 'step', fnId: e.fn.id, step: e.step })}><strong>{e.write ? '写' : ''}{e.read ? ' / 读' : ''} · {e.fn.name}:{e.step.block.line}</strong><br />{e.step.text}</button>)}{loading && <p>读取相关函数…</p>}{!loading && !entries.length && <p>没有可定位的直接读写步骤</p>}{error && <p role="alert">部分函数读取失败：{error}</p>}</section>;
}
