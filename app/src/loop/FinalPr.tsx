import Counter from '../ui/Counter';
import { useComposer } from '../composer/ComposerContext';
import StatusBadge, { issueBadge } from '../ui/StatusBadge';
import { useEffect, useRef, useState } from 'react';
import { api, type LoopAction, type LoopState, type UatEntry, type UatStep, type UatStepResult, type ProjectView } from '../api';
import { IssueAside } from './TaskParts';
import UserAvatar from '../ui/UserAvatar';
import AgentAvatar, {AgentIdentity} from '../ui/AgentAvatar';
import type { LoopRoute } from './route';
import { Empty, Modal, PrStatus, shortSha, timeText } from './PageParts';
import { Markdown } from './Markdown';
import { finalMergeReason } from './pageModel';
import './pages.css';

type Props = {
  project?: ProjectView | null;
  onLocateFunction?: (id:string)=>void;
  state: LoopState;
  issueId: number;
  act: (a: LoopAction) => Promise<LoopState | null>;
  navigate: (r: LoopRoute) => void;
  onOpenPrompt: () => void;
};

const blankResult = (): UatStepResult => ({ ok: null, note: '', images: [] });

function initialExpandedNotes(steps: UatStepResult[]): Set<number> {
  const expanded = new Set<number>();
  steps.forEach((r, idx) => {
    if (r.ok === false || r.note.trim() || r.images.length) expanded.add(idx);
  });
  return expanded;
}

function ImageThumb({
  issueId,
  name,
  onOpen,
  onRemove,
}: {
  issueId: number;
  name: string;
  onOpen: (src: string) => void;
  onRemove?: () => void;
}) {
  const [src, setSrc] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    let live = true;
    api.loopImage(issueId, name).then(
      (s) => {
        if (live) setSrc(s);
      },
      (e) => {
        if (live) setError(String(e));
      },
    );
    return () => {
      live = false;
    };
  }, [issueId, name]);

  return (
    <div className="lp-thumb">
      {src ? (
        <button type="button" onClick={() => onOpen(src)} title="放大图片">
          <img src={src} alt={name} />
        </button>
      ) : (
        <span className="lp-thumb-placeholder" title={error}>
          {error ? '图片加载失败' : '读取图片…'}
        </span>
      )}
      {onRemove && (
        <button type="button" className="lp-link" onClick={onRemove} aria-label={`移除图片 ${name}`}>
          移除
        </button>
      )}
    </div>
  );
}

export default function FinalPr(p: Props) {
  const issue = p.state.issues.find((i) => i.id === p.issueId);
  return issue ? (
    <FinalPage key={issue.id} {...p} />
  ) : (
    <div className="lp-page lp-not-found">
      <div className="lp-page-head">
        <nav className="lp-breadcrumb">
          <button type="button" onClick={() => p.navigate({ page: 'home' })}>
            循环
          </button>
          <span>/</span>
          <span className="lp-crumb-cur">#{p.issueId}</span>
        </nav>
      </div>
      <div className="lp-final-scroll">
        <div className="lp-final-content">
          <Empty hint="该 issue 可能已被移除，或编号不存在。">找不到 issue #{p.issueId}</Empty>
        </div>
      </div>
    </div>
  );
}

function FinalPage(p: Props) {
  const [tab,setTab]=useState('acceptance');
  const composer = useComposer();
  const issue = p.state.issues.find((i) => i.id === p.issueId)!;
  const uat = p.state.uats.find((u) => u.issueId === issue.id);
  const prs = p.state.prs.filter((x) => x.issueId === issue.id);
  const readonly = issue.status === 'closed' || issue.status === 'cancelled';

  const [tutorial, setTutorial] = useState<UatStep[]>(() => structuredClone(uat?.tutorial ?? []));
  const [results, setResults] = useState<UatStepResult[]>(() =>
    (uat?.tutorial ?? []).map((_, i) => structuredClone(uat?.report?.steps[i] ?? blankResult())),
  );
  const [expandedNotes, setExpandedNotes] = useState<Set<number>>(() =>
    initialExpandedNotes((uat?.tutorial ?? []).map((_, i) => uat?.report?.steps[i] ?? blankResult())),
  );
  const [legacyFailSteps, setLegacyFailSteps] = useState<Set<number>>(() => new Set());
  const [binding, setBinding] = useState({ commit: issue.featHead ?? '', hash: uat?.tutorialHash ?? '' });
  const [verdict, setVerdict] = useState<'pass' | 'fail'>(uat?.report?.verdict ?? 'pass');
  const [editing, setEditing] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [cancel, setCancel] = useState(false);
  const [image, setImage] = useState('');
  const lock = useRef(false);

  const changed = binding.commit !== (issue.featHead ?? '') || binding.hash !== (uat?.tutorialHash ?? '');
  const reason = finalMergeReason(issue, prs, uat);
  const incomplete = results.length !== tutorial.length || results.some((r) => r.ok === null);
  const invalidTutorial = !tutorial.length || tutorial.some((s) => !s.do.trim() || !s.expect.trim());
  const passMismatch = verdict === 'pass' && results.some((r) => r.ok !== true);
  const checkedCount = results.filter((r) => r.ok !== null).length;

  function reload(nextUat: UatEntry | undefined = uat, commit = issue.featHead ?? '') {
    const nextTutorial = structuredClone(nextUat?.tutorial ?? []);
    const nextResults = nextTutorial.map((_, i) => structuredClone(nextUat?.report?.steps[i] ?? blankResult()));
    setTutorial(nextTutorial);
    setResults(nextResults);
    setExpandedNotes(initialExpandedNotes(nextResults));
    setLegacyFailSteps(new Set());
    setBinding({ commit, hash: nextUat?.tutorialHash ?? '' });
    setVerdict(nextUat?.report?.verdict ?? 'pass');
    setEditing(false);
    setDirty(false);
  }

  // 轮询可刷新服务端状态；草稿始终保留，版本改变需主动重新载入。
  async function run(action: LoopAction) {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    setError('');
    setNotice('');
    try {
      const next = await p.act(action);
      if (!next) {
        setError('操作未完成，请查看错误提示后重试；填写内容已保留。');
        return;
      }
      if (action.type === 'set_tutorial' || action.type === 'submit_uat') {
        reload(
          next.uats.find((u) => u.issueId === issue.id),
          next.issues.find((i) => i.id === issue.id)?.featHead ?? '',
        );
      }
      setNotice(
        action.type === 'submit_uat'
          ? '验收报告已提交'
          : action.type === 'set_tutorial'
            ? '教程已保存，请按当前教程验收'
            : action.type === 'merge_final'
              ? '已合并到 main'
              : 'issue 已取消',
      );
      setCancel(false);
    } catch (e) {
      setError(String(e));
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }

  const startEditing = () => {
    setLegacyFailSteps(new Set(tutorial.map((s, idx) => (s.fail?.trim() ? idx : -1)).filter((idx) => idx >= 0)));
    setEditing(true);
  };

  const editStep = (i: number, key: 'do' | 'expect' | 'fail', value: string) => {
    setTutorial((steps) => steps.map((s, j) => (j === i ? { ...s, [key]: value, source: 'user', agent: undefined } : s)));
  };

  const updateResult = (i: number, patch: Partial<UatStepResult>) => {
    setResults((rows) => rows.map((r, j) => (j === i ? { ...r, ...patch } : r)));
    setDirty(true);
  };

  const toggleNote = (i: number) =>
    setExpandedNotes((prev) => {
      const next = new Set(prev);
      if (next.has(i)) next.delete(i);
      else next.add(i);
      return next;
    });

  const removeStep = (i: number) => {
    setTutorial((t) => t.filter((_, j) => j !== i));
    setResults((r) => r.filter((_, j) => j !== i));
    setExpandedNotes((prev) => {
      const next = new Set<number>();
      for (const idx of prev) {
        if (idx < i) next.add(idx);
        else if (idx > i) next.add(idx - 1);
      }
      return next;
    });
    setLegacyFailSteps((prev) => {
      const next = new Set<number>();
      for (const idx of prev) {
        if (idx < i) next.add(idx);
        else if (idx > i) next.add(idx - 1);
      }
      return next;
    });
  };

  async function upload(files: File[], i: number) {
    if (lock.current || readonly || changed || editing) return;
    lock.current = true;
    setBusy(true);
    setError('');
    try {
      for (const file of files) {
        if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) {
          throw new Error('请选择 PNG、JPEG、WebP 或 GIF 图片');
        }
        if (file.size > 12 * 1024 * 1024) {
          throw new Error('每张图片不能超过 12 MiB');
        }
        const data = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = () => reject(new Error('无法读取图片'));
          reader.readAsDataURL(file);
        });
        const name = await api.loopSaveImage(issue.id, file.name || `粘贴图片.${file.type.split('/')[1]}`, data);
        setResults((rows) => rows.map((r, j) => (j === i ? { ...r, images: [...r.images, name] } : r)));
        setExpandedNotes((prev) => new Set(prev).add(i));
        setDirty(true);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }


  return (
    <div className="lp-page lp-final v3-page" data-tab={tab}>
      <header className="lp-page-head">
        <nav className="lp-breadcrumb" aria-label="面包屑导航">
          <button type="button" onClick={() => p.navigate({ page: 'home' })}>
            任务
          </button>
          <span>/</span>
          <button onClick={()=>p.navigate({page:'issue',issueId:issue.id})}>#{issue.id}</button>
          <span>/</span>
          <span className="lp-crumb-cur">最终 PR</span>
        </nav>

        <div className="lp-title-row">
          <h1>{issue.title} <span>#{issue.id}</span></h1>
          <StatusBadge status={issueBadge(issue, p.state)} />
          <span className="lp-spacer" />
          {!readonly && (
            <details className="lp-more">
              <summary aria-label="更多操作">更多操作</summary>
              <div className="lp-more-menu">
                <button type="button" className="lp-danger" onClick={() => setCancel(true)}>
                  取消 issue…
                </button>
              </div>
            </details>
          )}
        </div>

        <div className="lp-meta">
          <code className="lp-branch-chip">{issue.branch} → main</code><code className="lp-sha-chip">{shortSha(issue.featHead)}</code>
          {readonly && <span className="lp-pill-muted">历史验收记录 · 只读</span>}
        </div>

        {issue.syncConflict && !readonly ? (
          <div className="lp-notice is-red" role="alert">
            同步主干有冲突，处理后重新验收
            <button disabled={busy} onClick={()=>void run({type:'sync_main',issueId:issue.id})}>同步主干</button>
            <button type="button" className="btn-ghost" onClick={() => composer.add({ kind: 'issue', id: issue.id, label: `#${issue.id} 同步主干冲突`, payload: {} })}>加入提示词</button>
          </div>
        ) : issue.needsSync && !readonly && (
          <div className="lp-notice is-amber">
            主干有新提交，请同步后继续验收
            <button type="button" className="btn-ghost" disabled={busy} onClick={() => void run({ type: 'sync_main', issueId: issue.id })}>同步主干</button>
          </div>
        )}
        {error && (
          <p role="alert" className="lp-notice is-red">
            {error}
          </p>
        )}
        {notice && (
          <p role="status" className="lp-status-toast">
            {notice}
          </p>
        )}
        <nav className="v3-tabs">{([['acceptance',`验收 · ${tutorial.length}`],['summary','功能汇总'],['prs',`PR · ${prs.length}`],['conversation','对话']] as const).map(([id,label])=><button key={id} className={tab===id?'on':''} onClick={()=>setTab(id)}>{label}</button>)}</nav>
      </header>
      <div className="v3-cols"><div className="v3-final-main"><div className="v3-story-avatar"><AgentAvatar agent={issue.finalSummaryAgent ?? tutorial.find(s=>s.agent)?.agent} size={40}/></div>
      {tab==='conversation' && <section className="v3-card"><header>对话</header><div className="v3-card-body"><Markdown text={issue.body}/><button onClick={()=>p.navigate({page:'issue',issueId:issue.id})}>打开 issue 时间线</button></div></section>}
      <div className="lp-final-scroll">
        <div className="lp-final-content">
          <section className="lp-final-section">
            <div className="lp-section-head">
              <h2>
                <span className="lp-index">01</span> 功能汇总
              </h2>
              <AgentIdentity agent={issue.finalSummaryAgent}/>
            </div>
            <div className="lp-summary-card">
              <Markdown text={issue.finalSummary} empty="等 AI 写汇总" />
            </div>
            {issue.body?.trim() && (
              <details className="lp-issue-origin">
                <summary>
                  <span className="lp-sec-chevron" aria-hidden="true" />
                  <span>原始需求说明</span>
                </summary>
                <div className="lp-issue-origin-body">
                  <Markdown text={issue.body} compact />
                </div>
              </details>
            )}
          </section>

          <section className="lp-final-section">
            <div className="lp-section-head">
              <h2>
                <span className="lp-index">02</span> 小 PR 清单
              </h2>
              <Counter value={prs.length} />
            </div>
            {!prs.length ? (
              <Empty hint="AI 在独立分支完成改动后会交到这里。">等 AI 交小 PR</Empty>
            ) : (
              <div className="lp-pr-list">
                {prs.map((pr) => (
                  <button
                    type="button"
                    className="lp-pr-row"
                    key={pr.id}
                    onClick={() => p.navigate({ page: 'pr', prId: pr.id })}
                  >
                    <code className="lp-pr-id">PR {pr.id}</code>
                    <span className="lp-pr-title">{pr.title}<span className="v3-pr-author"><AgentIdentity agent={pr.agent}/></span></span>
                    <PrStatus status={pr.status} blocked={pr.blocked} />
                    <time className="lp-pr-time">
                      {pr.mergedSha
                        ? timeText(p.state.graph.commits.find((c) => c.sha === pr.mergedSha)?.time)
                        : '尚未合并'}
                    </time>
                  </button>
                ))}
              </div>
            )}
          </section>

          <section className="lp-final-section">
            <div className="lp-section-head">
              <div className="lp-section-title-group">
                <h2>
                  <span className="lp-index">03</span> UAT 人工验收
                </h2>
                {tutorial.length > 0 && !editing && (
                  <StatusBadge tone={checkedCount === tutorial.length ? 'green' : 'amber'}>
                    已验 {checkedCount}/{tutorial.length}
                  </StatusBadge>
                )}
              </div>
              {!readonly && !editing && (
                <button type="button" disabled={busy || changed} onClick={startEditing}>
                  编辑教程
                </button>
              )}
            </div>

            <div className={`lp-version ${uat?.report && !uat.valid ? 'is-red' : ''}`}>
              <div className="lp-version-main">
                <span className="lp-muted">本报告对应代码</span>
                <code className="lp-branch-chip">
                  {issue.branch} @ {shortSha(readonly ? uat?.report?.commit : binding.commit)}
                </code>
              </div>
              {uat?.report && !uat.valid && (
                <div className="lp-version-warn">
                  <strong>代码或教程已更新，本报告已失效，需复测</strong>
                  <span className="lp-muted">上次报告：{shortSha(uat.report.commit)}</span>
                </div>
              )}
              {uat?.report && (
                <div className="lp-version-meta">
                  <span className="lp-muted">上次提交 {timeText(uat.report.submittedAt)}</span>
                  <StatusBadge tone={!uat.valid ? 'amber' : uat.report.verdict === 'pass' ? 'green' : 'red'}>
                    {uat.valid && uat.report.verdict === 'pass'
                      ? `通过（绑定 ${shortSha(uat.report.commit)}）`
                      : uat.report.verdict === 'fail'
                        ? '不过'
                        : '已失效需复测'}
                  </StatusBadge>
                </div>
              )}
            </div>

            {changed && !readonly && (
              <div className="lp-notice is-red">
                代码或教程已更新，当前填写仍绑定 {shortSha(binding.commit)}。请重新载入后复测。
                <button type="button" disabled={busy} onClick={() => reload()}>
                  载入当前版本并重新验收
                </button>
              </div>
            )}

            {issue.needsTutorial && !readonly && (
              <Empty hint="生成提示词时会自动带入补写 UAT 教程的要求。">等 AI 写测试教程</Empty>
            )}

            {editing && <p className="lp-notice">保存教程会使已有报告失效，请按新教程重新验收。</p>}

            <div className="lp-uat-list">
              {tutorial.map((s, i) => {
                const res = results[i] ?? blankResult();
                const hasNote = Boolean(res.note.trim());
                const imgCount = res.images.length;
                const hasDetails = hasNote || imgCount > 0;
                const drawerOpen = readonly ? hasDetails : expandedNotes.has(i);
                const stepTone = editing ? 'is-editing' : res.ok === true ? 'is-ok' : res.ok === false ? 'is-fail' : '';

                return (
                  <article
                    className={`lp-uat-step ${stepTone}`}
                    key={i}
                    onPaste={(e) => {
                      const files = Array.from(e.clipboardData.files).filter((f) => f.type.startsWith('image/'));
                      if (files.length && !readonly && !busy && !editing && !changed) {
                        e.preventDefault();
                        void upload(files, i);
                      }
                    }}
                  >
                    <div className="lp-uat-main">
                      <span className="lp-uat-num">{String(i + 1).padStart(2, '0')}</span>

                      <div className="lp-uat-content">
                        {editing ? (
                          <div className="lp-uat-edit-body">
                            <div className="lp-uat-edit-head">
                              <span className="lp-uat-edit-title">第 {i + 1} 步</span>
                              {s.source === 'user' ? (
                                <span className="ui-identity"><UserAvatar name={p.state.userName} size={22}/>你</span>
                              ) : (
                                <AgentIdentity agent={s.agent}/>
                              )}
                              <button
                                type="button"
                                disabled={busy}
                                className="lp-danger"
                                onClick={() => removeStep(i)}
                              >
                                删除步骤
                              </button>
                            </div>
                            <label className="lp-step-field">
                              <span>做什么</span>
                              <textarea
                                aria-label={`第 ${i + 1} 步 做什么`}
                                disabled={busy}
                                value={s.do}
                                onChange={(e) => editStep(i, 'do', e.target.value)}
                              />
                            </label>
                            <label className="lp-step-field">
                              <span>应该看到</span>
                              <textarea
                                aria-label={`第 ${i + 1} 步 应该看到`}
                                disabled={busy}
                                value={s.expect}
                                onChange={(e) => editStep(i, 'expect', e.target.value)}
                              />
                            </label>
                            {legacyFailSteps.has(i) && (
                              <label className="lp-step-field is-legacy">
                                <span>失败判定（可选）</span>
                                <textarea
                                  aria-label={`第 ${i + 1} 步 算失败`}
                                  disabled={busy}
                                  value={s.fail ?? ''}
                                  onChange={(e) => editStep(i, 'fail', e.target.value)}
                                />
                              </label>
                            )}
                          </div>
                        ) : (
                          <>
                            <div className="lp-uat-step-meta">
                              {s.source === 'user' ? (
                                <span className="ui-identity"><UserAvatar name={p.state.userName} size={22}/>你</span>
                              ) : (
                                <AgentIdentity agent={s.agent}/>
                              )}
                            </div>
                            <div className="lp-uat-flow">
                              <div className="lp-uat-field">
                                <span className="lp-uat-k">操作</span>
                                <div className="lp-uat-v">
                                  <Markdown text={s.do} compact />
                                </div>
                              </div>
                              <div className="lp-uat-field">
                                <span className="lp-uat-k">应看到</span>
                                <div className="lp-uat-v">
                                  <Markdown text={s.expect} compact />
                                </div>
                              </div>
                              {s.fail?.trim() ? (
                                <div className="lp-uat-field is-legacy">
                                  <span className="lp-uat-k">失败判定</span>
                                  <div className="lp-uat-v">
                                    <Markdown text={s.fail} compact />
                                  </div>
                                </div>
                              ) : null}
                            </div>
                          </>
                        )}
                      </div>

                      {!editing && (
                        <fieldset className="lp-step-result" disabled={readonly || busy || editing || changed}>
                          <legend className="lp-sr-only">第 {i + 1} 步实际结果</legend>
                          <div className="lp-segments">
                            {[true, false].map((ok) => (
                              <button
                                type="button"
                                key={String(ok)}
                                className={res.ok === ok ? (ok ? 'is-green is-selected' : 'is-red is-selected') : ''}
                                aria-pressed={res.ok === ok}
                                onClick={() => {
                                  updateResult(i, { ok });
                                  if (!ok) {
                                    setVerdict('fail');
                                    setExpandedNotes((prev) => new Set(prev).add(i));
                                  }
                                }}
                              >
                                {ok ? '对' : '不对'}
                              </button>
                            ))}
                          </div>
                          {!readonly && (
                            <button
                              type="button"
                              className={`lp-uat-note-toggle ${drawerOpen ? 'is-open' : ''}`}
                              disabled={busy || editing || changed}
                              aria-expanded={drawerOpen}
                              onClick={() => toggleNote(i)}
                            >
                              {drawerOpen
                                ? '收起'
                                : hasDetails
                                  ? `现象 / 贴图${imgCount ? ` (${imgCount})` : ' (已填)'}`
                                  : '写现象 / 贴图'}
                            </button>
                          )}
                        </fieldset>
                      )}
                    </div>

                    {!editing && drawerOpen && (
                      <div className="lp-uat-drawer">
                        {readonly ? (
                          hasNote && <p className="lp-plain-note">{res.note}</p>
                        ) : (
                          <div className="lp-uat-drawer-edit">
                            <textarea
                              aria-label={`第 ${i + 1} 步实际现象`}
                              placeholder="实际看到的现象；可直接 Ctrl+V 粘贴截图"
                              disabled={readonly || busy || editing || changed}
                              value={res.note}
                              onChange={(e) => updateResult(i, { note: e.target.value })}
                            />
                            <div className="lp-uat-drawer-bar">
                              <label className="lp-upload">
                                选择图片
                                <input
                                  type="file"
                                  disabled={readonly || busy || editing || changed}
                                  accept="image/png,image/jpeg,image/webp,image/gif"
                                  multiple
                                  onChange={(e) => {
                                    void upload(Array.from(e.target.files ?? []), i);
                                    e.target.value = '';
                                  }}
                                />
                              </label>
                              <span className="lp-muted">支持 PNG / JPEG / WebP / GIF（≤ 12 MiB）或直接粘贴截图</span>
                            </div>
                          </div>
                        )}
                        <div className="lp-images">
                          {res.images.map((name) => (
                            <ImageThumb
                              key={name}
                              issueId={issue.id}
                              name={name}
                              onOpen={setImage}
                              onRemove={
                                readonly || busy || editing || changed
                                  ? undefined
                                  : () =>
                                      updateResult(i, {
                                        images: res.images.filter((n) => n !== name),
                                      })
                              }
                            />
                          ))}
                        </div>
                      </div>
                    )}
                  </article>
                );
              })}
            </div>

            {editing && (
              <div className="lp-actions">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setTutorial((t) => [...t, { do: '', expect: '', fail: '', source: 'user' }]);
                    setResults((r) => [...r, blankResult()]);
                  }}
                >
                  + 添加步骤
                </button>
                <span className="lp-spacer" />
                <button type="button" disabled={busy} onClick={() => reload()}>
                  取消编辑
                </button>
                <button
                  type="button"
                  className="btn-secondary"
                  disabled={busy || changed || invalidTutorial}
                  onClick={() =>
                    void run({
                      type: 'set_tutorial',
                      issueId: issue.id,
                      steps: tutorial.map((s) => ({ ...s, fail: s.fail ?? '' })),
                    })
                  }
                >
                  保存教程
                </button>
              </div>
            )}

            {!readonly && !editing && (
              <div className="lp-report-submit">
                <div className="lp-verdict-row">
                  <span className="lp-verdict-label">整体结论</span>
                  <div className="lp-segments" role="radiogroup" aria-label="验收结论">
                    {(['pass', 'fail'] as const).map((v) => (
                      <button type="button" key={v} role="radio" aria-checked={verdict===v} disabled={busy || changed} className={verdict===v ? (v==='pass'?'is-green is-selected':'is-red is-selected'):''} onClick={()=>{setVerdict(v);setDirty(true);}}>{v==='pass'?'通过':'不过'}</button>
                    ))}
                  </div>
                </div>
                <span className="lp-muted">
                  {changed
                    ? '请载入当前版本后复测'
                    : incomplete
                      ? '请逐步选择对 / 不对'
                      : passMismatch
                        ? '有步骤不对，结论应选不过'
                        : dirty
                          ? '报告尚未提交'
                          : ''}
                </span>
              </div>
            )}
          </section>
        </div>
      </div>

      <div className="v3-final-checks v3-card">
      <div className="v3-check"><i className={prs.length && prs.every(p=>p.status==='merged')?'ok':'warn'}>{prs.length && prs.every(p=>p.status==='merged')?'✓':'!'}</i><div><b>{prs.filter(p=>p.status==='merged').length}/{prs.length} 个 PR 已合进 feat</b></div><button onClick={()=>setTab('prs')}>查看</button></div>
      <div className="v3-check"><i className={issue.syncConflict?'bad':issue.needsSync?'warn':'ok'}>{issue.syncConflict?'!':issue.needsSync?'!':'✓'}</i><div><b>{issue.syncConflict?'同步主干有冲突':issue.needsSync?'需要同步主干':'已同步主干'}</b><small>{issue.syncConflict?'将冲突交给 AI 处理后重新验收':'验收报告绑定当前 feat 提交'}</small></div>{!readonly && (issue.syncConflict || issue.needsSync) && <><button disabled={busy} onClick={()=>void run({type:'sync_main',issueId:issue.id})}>同步主干</button><button onClick={()=>composer.add({kind:'issue',id:issue.id,label:`#${issue.id} 同步主干`,payload:{}})}>加入交给 AI</button></>}</div>
      <div className="v3-check"><i className={uat?.valid && uat.report?.verdict==='pass'?'ok':'warn'}>{checkedCount}/{tutorial.length}</i><div><b>验收 {checkedCount}/{tutorial.length}</b><small>{reason || '验收通过，可以合入 main'}</small></div><button onClick={()=>setTab('acceptance')}>验收清单</button></div>
      <footer className="lp-footer">
        {!readonly && <button disabled={busy || changed || incomplete || invalidTutorial || passMismatch || !binding.commit || !binding.hash || editing} onClick={()=>void run({type:'submit_uat',issueId:issue.id,commit:binding.commit,tutorialHash:binding.hash,verdict,steps:results})}>提交报告</button>}
        <span className="lp-muted">
          {readonly
            ? `历史验收 · ${shortSha(issue.acceptedCommit)} → ${shortSha(issue.mergedSha)}`
            : editing
              ? '请先保存教程并重新验收'
              : dirty
                ? '请先提交当前报告'
                : reason || `通过（绑定 ${shortSha(uat?.report?.commit)}）`}
        </span>
        <span className="lp-spacer" />
        {!readonly && (
          <button
            type="button"
            className="btn-merge"
            disabled={busy || editing || dirty || changed || !!reason}
            onClick={() => void run({ type: 'merge_final', issueId: issue.id })}
          >
            {busy ? '正在处理…' : '合入 main'}
          </button>
        )}
      </footer>
      </div></div><IssueAside issue={issue} state={p.state} project={p.project ?? null} navigate={p.navigate} onLocate={p.onLocateFunction}/></div>

      {cancel && (
        <Modal
          title="取消这个 issue？"
          onClose={() => {
            if (!busy) setCancel(false);
          }}
        >
          <p>取消「#{issue.id} {issue.title}」后，将关闭 issue 并清理功能分支。</p>
          <div className="lp-actions">
            <button type="button" disabled={busy} onClick={() => setCancel(false)}>
              继续保留
            </button>
            <button
              type="button"
              className="lp-danger-solid"
              disabled={busy}
              onClick={() => void run({ type: 'cancel_issue', issueId: issue.id })}
            >
              确认取消 issue
            </button>
          </div>
        </Modal>
      )}

      {image && (
        <Modal title="验收图片" wide onClose={() => setImage('')}>
          <img className="lp-image-full" src={image} alt="验收证据大图" />
        </Modal>
      )}
    </div>
  );
}
