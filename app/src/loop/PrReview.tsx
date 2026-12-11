import StatusBadge from '../ui/StatusBadge';
import Counter from '../ui/Counter';
import PrCanvasPreview from './PrCanvasPreview';
import { clearReviewLayout, hasReviewLayoutPatch, readReviewLayout } from './reviewLayout';
import {reconcileColors} from '../canvas/draftModel';
import ReconcileView,{reconcileReturn,needAnchor} from './ReconcileView';
import { useComposer } from '../composer/ComposerContext';
import { useEffect, useMemo, useRef, useState } from 'react';
import {
  api,
  type Changes,
  type CommentAnchor,
  type DiffHunk,
  type LoopAction,
  type LoopState,
  type ProjectView,
  type SmallPr,
} from '../api';
import UserAvatar from '../ui/UserAvatar';
import AgentAvatar, {AgentIdentity} from '../ui/AgentAvatar';
import type { LoopRoute } from './route';
import { Empty, PrStatus, shortSha, timeText } from './PageParts';
import { Markdown } from './Markdown';
import { diffLines, diffStats, hunkLines, isVibecDataPath, otherHunks, stackFor, type DiffLine } from './pageModel';
import './pages.css';
import { ReviewAside } from './TaskParts';
import { reviewReady, prCommitCount } from './taskModel';

type Props = {
  state: LoopState;
  prId: string;
  project: ProjectView | null;
  act: (a: LoopAction) => Promise<LoopState | null>;
  navigate: (r: LoopRoute) => void;
  onLocateFunction?: (fnId: string) => void;
  onOpenFile?: (rel: string, line?: number) => void;
};

const STORY_SECTIONS = [
  ['what', '01', '改了什么'],
  ['why', '02', '为什么这么改'],
  ['principle', '03', '用到的原理'],
  ['impact', '04', '影响哪儿'],
  ['verify', '05', '怎么验证的'],
] as const;

type SectionKey = (typeof STORY_SECTIONS)[number][0];

type ParsedOtherFile = {
  path: string;
  emptyDiff: boolean;
  hunks: { header: string; lines: DiffLine[] }[];
  stats: { added: number; deleted: number };
};

export default function PrReview(p: Props) {
  const pr = p.state.prs.find((x) => x.id === p.prId);
  return pr ? (
    <Review key={pr.id} {...p} pr={pr} />
  ) : (
    <div className="lp-page lp-not-found">
      <div className="lp-page-head">
        <nav className="lp-breadcrumb">
          <button type="button" onClick={() => p.navigate({ page: 'home' })}>
            循环
          </button>
          <span>/</span>
          <span className="lp-crumb-cur">PR {p.prId}</span>
        </nav>
      </div>
      <div className="lp-final-scroll">
        <div className="lp-final-content">
          <Empty hint="该 PR 可能已被清理，或编号不存在。">找不到 PR {p.prId}</Empty>
        </div>
      </div>
    </div>
  );
}

function Review({ pr, ...p }: Props & { pr: SmallPr }) {
  const [tab, setTab] = useState('conversation');
  const composer = useComposer();
  const issue = p.state.issues.find((i) => i.id === pr.issueId);
  const needs=issue?.needs??[], reconciliation=pr.reconcile;
  const reconcileOk=reconciliation?.items.filter(i=>i.status==='ok').length??0;
  const colors=useMemo(()=>reconcileColors(needs,reconciliation),[needs,reconciliation]);
  const [loaded, setLoaded] = useState<{ head: string; changes: Changes } | null>(null);
  const [loadError, setLoadError] = useState('');
  const [retry, setRetry] = useState(0);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);
  const [compose, setCompose] = useState<{ mode: 'comment' | 'question' | 'return'; anchor: CommentAnchor } | null>(null);
  const [text, setText] = useState('');
  const [notice, setNotice] = useState('');
  const [openSections, setOpenSections] = useState<Set<SectionKey>>(() => new Set(['what','why']));
  const host = useRef<HTMLDivElement>(null);
  const composerRef = useRef<HTMLFormElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const readonly = pr.status === 'merged' || issue?.status === 'closed' || issue?.status === 'cancelled';
  const stack = stackFor(p.state.prs, pr.id);
  const pending = stack.filter((x) => x.status !== 'merged');
  const commitCount = prCommitCount(p.state, pr);
  const changes = loaded?.head === pr.head ? loaded.changes : null;
  const highlightedIds = useMemo(
    () => new Set([...pr.touchedFunctions, ...(changes?.functions.map((f) => f.id) ?? [])]),
    [pr.touchedFunctions, changes],
  );

  useEffect(() => {
    let live = true;
    setLoadError('');
    api.loopChanges(pr.id).then(
      (nextChanges) => {
        if (live) setLoaded({ head: pr.head, changes: nextChanges });
      },
      (e) => {
        if (live) setLoadError(String(e));
      },
    );
    return () => {
      live = false;
    };
  }, [pr.id, pr.head, retry]);

  useEffect(() => {
    if (!compose) return;
    composerRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    textareaRef.current?.focus({ preventScroll: true });
  }, [compose]);

  const rows = useMemo(
    () =>
      changes?.functions.map((f) => {
        const lines = diffLines(f.old, f.new, f.oldLine ?? 1, f.line ?? 1);
        return { fn: f, rows: lines, stats: diffStats(lines) };
      }) ?? [],
    [changes],
  );

  const otherFiles = useMemo(() => {
    if (!changes) return { normal: [] as ParsedOtherFile[], vibec: [] as ParsedOtherFile[] };
    const normal: ParsedOtherFile[] = [];
    const vibec: ParsedOtherFile[] = [];
    for (const file of pr.diff) {
      const matched: DiffHunk[] = otherHunks(
        file.hunks,
        changes.functions.filter((f) => f.file === file.path),
      );
      if (!matched.length && file.hunks.length) continue;
      const parsedHunks = matched.map((h) => ({ header: h.header, lines: hunkLines(h) }));
      const entry: ParsedOtherFile = {
        path: file.path,
        emptyDiff: !file.hunks.length,
        hunks: parsedHunks,
        stats: diffStats(parsedHunks.flatMap((h) => h.lines)),
      };
      if (isVibecDataPath(file.path)) vibec.push(entry);
      else normal.push(entry);
    }
    return { normal, vibec };
  }, [changes, pr.diff]);

  const allSectionsOpen = openSections.size === STORY_SECTIONS.length;
  const unresolvedCount = pr.comments.filter((c) => !c.resolved).length;

  const toggleSection = (key: SectionKey) =>
    setOpenSections((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const toggleAllSections = () =>
    setOpenSections(allSectionsOpen ? new Set<SectionKey>(['what']) : new Set<SectionKey>(STORY_SECTIONS.map((s) => s[0])));

  const startCompose = (mode: 'comment' | 'question' | 'return', anchor: CommentAnchor = {}) => {
    setTab('conversation');
    setCompose({ mode, anchor });
    setText(mode==='return'?reconcileReturn(needs,reconciliation):'');
    setNotice('');
  };

  async function run(action: LoopAction) {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    setError('');
    try {
      const root = p.project?.root;
      const targetHeads = action.type === 'merge_pr' ? { [action.prId]: action.expectedHead }
        : action.type === 'merge_stack' ? action.expectedHeads : null;
      const reviewLayouts = root && targetHeads ? Object.fromEntries(
        Object.entries(targetHeads).map(([id, head]) => [id, readReviewLayout(root, id, head)] as const)
          .filter(([, patch]) => hasReviewLayoutPatch(patch)),
      ) : {};
      const hasLayout = Object.keys(reviewLayouts).length > 0;
      const result = await p.act(hasLayout ? { ...action, reviewLayouts } as LoopAction : action);
      if (!result) {
        setError(
          action.type === 'merge_pr' || action.type === 'merge_stack'
            ? '合并未完成；若 AI 更新了这个 PR，请刷新后重新审阅。'
            : '操作未完成，请查看错误提示后重试。',
        );
        return;
      }
      setCompose(null);
      setText('');
      const layoutWarning = result.warnings?.find(warning => warning.includes('画布布局保存失败'));
      if (root && targetHeads && hasLayout && !layoutWarning) {
        for (const [id, head] of Object.entries(targetHeads)) {
          if (reviewLayouts[id] && result.prs.some(item => item.id === id && item.status === 'merged')) {
            clearReviewLayout(root, id, head);
          }
        }
        window.dispatchEvent(new Event('vibec:review-layout-applied'));
      }
      setNotice(layoutWarning ?? (hasLayout ? '已合并，画布布局已同步' : '已保存'));
    } catch (e) {
      setError(/head|版本|更新|提交.*变化/i.test(String(e)) ? 'AI 更新了这个 PR，请刷新后重新审阅' : String(e));
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }

  const jump = (file: string | null, line: number | null, fnName: string | null) => {
    setTab('files');
    requestAnimationFrame(() => {
    const targets = Array.from(host.current?.querySelectorAll<HTMLElement>('[data-file]') ?? []);
    const target =
      targets.find((e) => e.dataset.file === file && e.dataset.line === String(line)) ||
      targets.find((e) => e.dataset.file === file && (!fnName || e.dataset.fn === fnName));
    if (target) {
      let cur = target.parentElement;
      while (cur && cur !== host.current) {
        if (cur instanceof HTMLDetailsElement && !cur.open) cur.open = true;
        cur = cur.parentElement;
      }
      target.scrollIntoView({ block: 'center', behavior: 'smooth' });
      target.focus({ preventScroll: true });
    } else if (file) {
      p.onOpenFile?.(file, line ?? undefined);
    }
    });
  };

  const renderLines = (lines: DiffLine[], file: string, fnName?: string) => (
    <div className="lp-diff-body">
      {lines.map((l, i) => (
        <div
          key={i}
          tabIndex={-1}
          data-file={file}
          data-line={l.line ?? l.oldLine}
          data-fn={fnName}
          className={`lp-diff-line ${l.type === '+' ? 'is-add' : l.type === '-' ? 'is-del' : ''}`}
        >
          <span className="lp-line-no">{l.oldLine}</span>
          <span className="lp-line-no">{l.line}</span>
          <button
            type="button"
            className="lp-line-add"
            disabled={readonly || busy}
            title={`${file}:${l.line ?? l.oldLine} 添加锚定评论${l.type === '-' ? '（旧版）' : ''}`}
            aria-label={`${file}:${l.line ?? l.oldLine} 添加评论`}
            onClick={() => startCompose('comment', { file, line: l.line ?? l.oldLine, fnName })}
          >
            +
          </button>
          <span className="lp-sign">{l.type}</span>
          <code>{l.text || ' '}</code>
        </div>
      ))}
    </div>
  );

  const renderOtherFile = (entry: ParsedOtherFile, isVibec = false) => (
    <section className="lp-function" key={entry.path} data-file={entry.path} tabIndex={-1}>
      <div className="lp-function-head">
        <span className={`lp-fn-kind ${isVibec ? 'is-vibec' : 'is-other'}`}>{isVibec ? '数据文件' : '其他改动'}</span>
        <button type="button" className="lp-anchor lp-fn-file" onClick={() => p.onOpenFile?.(entry.path)}>
          {entry.path}
        </button>
        {(entry.stats.added > 0 || entry.stats.deleted > 0) && (
          <span className="lp-diff-stat">
            {entry.stats.added > 0 && <span className="is-add">+{entry.stats.added}</span>}
            {entry.stats.deleted > 0 && <span className="is-del">-{entry.stats.deleted}</span>}
          </span>
        )}
      </div>
      {entry.emptyDiff && <p className="lp-empty-inline">文件元信息或二进制内容发生变化，无文本差异行。</p>}
      {entry.hunks.map((h, i) => (
        <div className="lp-hunk-block" key={i}>
          <div className="lp-hunk-header">{h.header}</div>
          {renderLines(h.lines, entry.path)}
        </div>
      ))}
    </section>
  );

  return (
    <div className="lp-page lp-review v3-page" data-tab={tab} ref={host}>
      <header className="lp-page-head">
        <nav className="lp-breadcrumb" aria-label="面包屑导航">
          <button type="button" onClick={() => p.navigate({ page: 'home' })}>
            任务
          </button>
          <span>/</span>
          <button type="button" onClick={() => p.navigate({ page: 'issue', issueId: pr.issueId })}>
            #{pr.issueId} {issue?.title}
          </button>
          <span>/</span>
          <span className="lp-crumb-cur">PR {pr.id}</span>
        </nav>

        <div className="lp-title-row">
          <h1>{pr.title} <span>PR {pr.id}</span></h1>
          <PrStatus status={pr.status} blocked={pr.blocked} />
        </div>

        <div className="lp-meta">
          <AgentIdentity agent={pr.agent}/><span>想把 {commitCount === null ? '这个 PR 的提交' : `${commitCount} 个提交`}合并进</span>
          <code className="lp-branch-chip">
            {issue?.branch} ← {pr.branch} · 属于 #{pr.issueId}
          </code>
          <span className="lp-sha-chip">
            {shortSha(pr.baseCommit)} → {shortSha(pr.head)}
          </span>
          {readonly && <span className="lp-readonly-note">只读审阅记录</span>}
        </div>

        <details
          className={`lp-evidence ${
            pr.checkFindings === 0 ? 'is-green' : pr.checkFindings === null ? '' : 'is-red'
          }`}
        >
          <summary>
            <span className="lp-evidence-dot" aria-hidden="true" />
            <strong>{pr.checkFindings === null ? '检查未完成' : `检查 ${pr.checkFindings} 个问题`}</strong>
            <span className="lp-muted">登记时的自动证据 · 展开明细</span>
          </summary>
          <pre>
            {pr.checkDetails.join('\n') ||
              (pr.checkFindings === 0 ? '确定性检查通过，0 个问题。' : '未提供检查明细。')}
          </pre>
        </details>

        {pr.blocked && <div className="lp-notice is-red">叠栈下层被打回，请先处理下层 PR。</div>}

        {stack.length > 1 && (
          <div className="lp-stack">
            <span className="lp-stack-label">叠栈 {stack.length} 个（先审最下层）</span>
            <div className="lp-stack-list">
              {stack.map((x, i) => (
                <button
                  type="button"
                  key={x.id}
                  className={x.id === pr.id ? 'is-selected' : ''}
                  onClick={() => p.navigate({ page: 'pr', prId: x.id })}
                >
                  <span className="lp-stack-idx">{i + 1}</span>
                  <span>PR {x.id}</span>
                  <PrStatus status={x.status} blocked={x.blocked} />
                </button>
              ))}
            </div>
          </div>
        )}

        {error && (
          <p className="lp-notice is-red" role="alert">
            {error}
          </p>
        )}
        {notice && (
          <p role="status" className="lp-status-toast">
            {notice}
          </p>
        )}
        <nav className="v3-tabs">{([['conversation','对话'],['reconcile',reconciliation?`对账 ${reconcileOk}/${reconciliation.items.length}`:'对账 · n/a'],['map','框架图'],['files',`改动文件 · ${pr.diff.length}`]] as const).map(([id,label])=><button key={id} className={tab===id?'on':''} onClick={()=>setTab(id)}>{label}</button>)}</nav>
      </header>
      <div className="v3-cols"><div className="v3-pr-main">
      {tab==='reconcile' && <ReconcileView needs={needs} result={reconciliation} project={p.project} disabled={readonly||busy} onSource={n=>{const anchor=needAnchor(n,p.project);if(anchor.file)jump(anchor.file,anchor.line??null,anchor.fnName??null);}} onComment={(text,anchor)=>void run({type:'add_comment',prId:pr.id,text,...anchor})}/>}
      <div className="lp-review-grid">
        <section className="lp-review-story" aria-label="变更说明与评论"><div className="v3-story-avatar"><AgentAvatar agent={pr.agent} size={40}/></div>
          <div className="lp-uat-impact" role="note">UAT：{pr.uatImpact === 'none' ? '无需调整' : pr.uatImpact === 'updated' ? '已更新' : '尚未说明'}{pr.uatNote ? ` — ${pr.uatNote}` : ''}</div>
          <div className="lp-story-head">
            <div className="lp-story-title">
              <h2>变更说明</h2>
              <AgentIdentity agent={pr.agent}/>
            </div>
            <button type="button" className="lp-story-toggle" onClick={toggleAllSections}>
              {allSectionsOpen ? '仅看首段' : '全部展开'}
            </button>
          </div>

          <div className="lp-story-cards">
            {STORY_SECTIONS.map(([key, num, label]) => {
              const isOpen = openSections.has(key);
              return (
                <details key={key} open={isOpen} className="lp-sec-card">
                  <summary
                    onClick={(e) => {
                      e.preventDefault();
                      toggleSection(key);
                    }}
                  >
                    <span className="lp-sec-num">{num}</span>
                    <span className="lp-sec-title">{label}</span>
                    <span className="lp-sec-chevron" aria-hidden="true" />
                  </summary>
                  <div className="lp-sec-body">
                    <Markdown text={pr.sections[key]} empty="暂无说明" />
                  </div>
                </details>
              );
            })}
          </div>

          <PrCanvasPreview key={`${pr.baseCommit}:${pr.head}`} pr={pr} colors={colors} baseline={p.project} editable={!readonly}
            active={tab === 'map'} highlightedIds={highlightedIds} />
          <div className="lp-comments-wrap">
            <div className="lp-section-head">
              <h2>评论线程</h2>
              <span className="lp-thread-count"><Counter value={unresolvedCount} /> 条未处理</span>
            </div>

            {!pr.comments.length && (
              <Empty hint="悬停右侧代码行并点击行号旁的 +，即可留下锚定评论或追问。">暂无审阅评论</Empty>
            )}

            <div className="lp-comment-list">
              {pr.comments.map((c) => {

                return (
                  <article className={`lp-comment ${c.resolved ? 'is-resolved' : ''}`} key={c.id}>
                    <div className="lp-comment-head">
                      <UserAvatar name={c.author === '你' ? p.state.userName : c.author} size={28}/>
                      <span className="lp-comment-author">{c.author}</span>
                      <time className="lp-comment-time">{timeText(c.at)}</time>
                      <StatusBadge tone={c.resolved ? 'green' : 'amber'}>
                        {c.resolved ? '已处理' : '未处理'}
                      </StatusBadge>
                    </div>

                    {c.file && (
                      <button
                        type="button"
                        className="lp-anchor-chip"
                        onClick={() => jump(c.file, c.line, c.fnName)}
                        title="在右侧代码对照中定位"
                      >
                        {c.file}
                        {c.line !== null ? `:${c.line}` : ''}
                        {c.fnName ? ` · ${c.fnName}` : ''}
                      </button>
                    )}

                    <div className="lp-comment-body">
                      <Markdown text={c.text} compact />
                      <button className="btn-ghost" onClick={() => composer.add({kind: 'comment', id: c.id, label: `PR ${pr.id} · ${c.text.slice(0, 32)}`, payload: {prId: pr.id}})}>加入交给 AI</button>
                      {!c.resolved && !readonly && <button disabled={busy} onClick={()=>void run({type:'resolve_comment',prId:pr.id,commentId:c.id})}>标为已处理</button>}
                    </div>

                    {c.replies.map((r, i) => (
                      <div className="lp-reply" key={i}>
                        <div className="lp-reply-head">
                          <AgentIdentity agent={r.agent}/>
                          <time className="lp-comment-time">{timeText(r.at)}</time>
                        </div>
                        <Markdown text={r.text} compact />
                      </div>
                    ))}
                  </article>
                );
              })}
            </div>

            {compose && !readonly && (
              <form
                ref={composerRef}
                className={`lp-composer ${compose.mode === 'return' ? 'is-return' : ''}`}
                onSubmit={(e) => {
                  e.preventDefault();
                  void run({
                    type: compose.mode === 'return' ? 'request_changes' : 'add_comment',
                    prId: pr.id,
                    text: compose.mode === 'question' ? `追问：${text.trim()}` : text.trim(),
                    ...compose.anchor,
                  });
                }}
              >
                <div className="lp-composer-head">
                  <h3>{compose.mode === 'question' ? '追问' : compose.mode === 'return' ? '评论打回' : '锚定评论'}</h3>
                  <span className="lp-composer-anchor">
                    {compose.anchor.file
                      ? `${compose.anchor.file}:${compose.anchor.line ?? ''}${compose.anchor.fnName ? ` · ${compose.anchor.fnName}` : ''}`
                      : 'PR 总评'}
                  </span>
                </div>
                <textarea
                  ref={textareaRef}
                  autoFocus
                  aria-label="评论内容"
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                  placeholder="写下你的问题或修改建议（支持 Markdown）"
                />
                <div className="lp-actions">
                  <button type="button" onClick={() => setCompose(null)} disabled={busy}>
                    取消
                  </button>
                  <button
                    type="button"
                    disabled={busy || compose.mode === 'question'}
                    onClick={() => setCompose({ ...compose, mode: 'question' })}
                  >
                    改为追问
                  </button>
                  <button
                    type="submit"
                    className={compose.mode === 'return' ? 'btn-danger' : 'btn-secondary'}
                    disabled={!text.trim() || busy}
                  >
                    {busy ? '提交中…' : compose.mode === 'return' ? '提交并打回' : '提交评论'}
                  </button>
                </div>
              </form>
            )}
          </div>
        </section>

        <section className="lp-review-code" aria-label="代码对照">
          <div className="lp-section-head">
            <h2>代码对照</h2>
            <span className="lp-muted">
              {changes
                ? `${rows.length} 个函数${otherFiles.normal.length ? ` · ${otherFiles.normal.length} 个其他文件` : ''} · 旧版 / 新版`
                : '旧版 / 新版 · 按函数分组'}
            </span>
          </div>

          {loadError ? (
            <div role="alert" className="lp-notice is-red">
              {loadError}
              <button type="button" onClick={() => setRetry((x) => x + 1)}>
                重新加载
              </button>
            </div>
          ) : !changes ? (
            <Empty hint="正在解析函数级差异与变更 hunk">正在读取 PR 代码…</Empty>
          ) : (
            <>
              {rows.map(({ fn, rows: fnRows, stats }) => (
                <section
                  className="lp-function"
                  key={fn.id}
                  data-file={fn.file}
                  data-fn={fn.name}
                  tabIndex={-1}
                >
                  <div className="lp-function-head">
                    <span className={`lp-fn-kind is-${fn.kind}`}>
                      {fn.kind === 'added' ? '新增' : fn.kind === 'deleted' ? '删除' : '修改'}
                    </span>
                    <strong>{fn.qual || fn.name}</strong>
                    <button
                      type="button"
                      className="lp-anchor"
                      onClick={() => p.onOpenFile?.(fn.file, fn.line ?? fn.oldLine ?? undefined)}
                    >
                      {fn.file}:{fn.line ?? fn.oldLine}
                    </button>
                    {(stats.added > 0 || stats.deleted > 0) && (
                      <span className="lp-diff-stat">
                        {stats.added > 0 && <span className="is-add">+{stats.added}</span>}
                        {stats.deleted > 0 && <span className="is-del">-{stats.deleted}</span>}
                      </span>
                    )}
                    {p.onLocateFunction && (
                      <button
                        type="button"
                        className="lp-link"
                        disabled={!!p.project && !p.project.functions.some((f) => f.id === fn.id)}
                        onClick={() => p.onLocateFunction?.(fn.id)}
                      >
                        在画布上看
                      </button>
                    )}
                  </div>
                  {renderLines(fnRows, fn.file, fn.name)}
                </section>
              ))}

              {otherFiles.normal.map((entry) => renderOtherFile(entry, false))}

              {otherFiles.vibec.length > 0 && (
                <details className="lp-vibec-fold">
                  <summary>
                    <span className="lp-sec-chevron" aria-hidden="true" />
                    <span className="lp-vibec-title">vibec 数据文件（{otherFiles.vibec.length}）</span>
                    <span className="lp-vibec-paths">{otherFiles.vibec.map((f) => f.path).join(' · ')}</span>
                  </summary>
                  <div className="lp-vibec-body">
                    {otherFiles.vibec.map((entry) => renderOtherFile(entry, true))}
                  </div>
                </details>
              )}

              {!changes.functions.length && !pr.diff.length && (
                <Empty hint="当前 PR 与基线之间没有可展示的代码或文件差异。">没有可展示的代码差异</Empty>
              )}
            </>
          )}
        </section>
      </div>

      <div className="v3-review-checks v3-card">
        <div className="v3-check"><i className={pr.checkFindings===0?'ok':'warn'}>{pr.checkFindings===0?'✓':'!'}</i><div><b>自动检查</b><small>{pr.checkFindings===null?'尚无检查结果':`${pr.checkFindings} 个问题`}</small></div></div>
        <div className="v3-check"><i className={reconciliation?(reconcileOk===reconciliation.items.length&&!reconciliation.extra.length?'ok':'warn'):''}>{reconciliation?(reconcileOk===reconciliation.items.length?'✓':'!'):'—'}</i><div><b>对账 {reconciliation?`${reconcileOk}/${reconciliation.items.length}`:'· n/a'}</b><small>{reconciliation?`${reconciliation.items.length-reconcileOk} 处待处理 · 多改 ${reconciliation.extra.length} 处`:'提交为 issue 的画布草稿才有对账'}</small></div><button onClick={()=>setTab('reconcile')}>查看</button></div>
        <div className="v3-check"><i className={unresolvedCount?'warn':'ok'}>{unresolvedCount || '✓'}</i><div><b>未处理评论 · {unresolvedCount}</b><small>{unresolvedCount?'处理评论后再合并进 feat':'所有评论已处理'}</small></div></div>
      <footer className="lp-footer">
        <button
          type="button"
          disabled={readonly || busy}
          onClick={() =>
            startCompose(
              'question',
              compose?.anchor ??
                (rows[0]
                  ? {
                      file: rows[0].fn.file,
                      line: rows[0].fn.line ?? rows[0].fn.oldLine ?? undefined,
                      fnName: rows[0].fn.name,
                    }
                  : {}),
            )
          }
        >
          追问…
        </button>
        <span className="lp-spacer" />
        {readonly ? (
          <span className="lp-muted">已归档，保留说明、代码与评论记录</span>
        ) : (
          <>
            <button
              type="button"
              className="btn-danger"
              disabled={busy}
              onClick={() => startCompose('return', compose?.anchor)}
            >
              评论打回
            </button>
            {pending.length > 1 && (
              <button
                type="button"
                disabled={busy || pending.some((x) => !reviewReady(x))}
                onClick={() =>
                  void run({
                    type: 'merge_stack',
                    prId: pending[pending.length - 1].id,
                    expectedHeads: Object.fromEntries(pending.map((x) => [x.id, x.head])),
                  })
                }
              >
                整摞合并
              </button>
            )}
            <button
              type="button"
              className="btn-merge"
              disabled={busy || !reviewReady(pr)}
              onClick={() => void run({ type: 'merge_pr', prId: pr.id, expectedHead: pr.head })}
            >
              {busy ? '正在处理…' : '合并进 feat'}
            </button>
          </>
        )}
      </footer>
      </div></div><ReviewAside pr={{...pr,touchedFunctions:pr.touchedFunctions.length ? pr.touchedFunctions : changes?.functions.map(f=>f.id) ?? []}} project={p.project} navigate={p.navigate} onLocate={p.onLocateFunction}/></div>
    </div>
  );
}
