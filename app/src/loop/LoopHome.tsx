import { UserNameContext } from '../ui/UserAvatar';
import { AgentIdentity } from '../ui/AgentAvatar';
import { useEffect, useState, useRef, type ReactNode } from 'react';
import { takePendingRoute } from './pendingRoute';
import type { ProjectView } from '../api';
import { useLoop } from './useLoop';
import type { LoopRoute } from './route';
import type { TreeSelection } from './treeModel';
import GitTree from './GitTree';
import { inboxGroups, sortIssuesLatestFirst } from './pageModel';
import InitGit from './InitGit';
import NewIssue from './NewIssue';
import PrReview from './PrReview';
import FinalPr from './FinalPr';
import IssueDetail from './IssueDetail';
import { TaskHeader } from './TaskParts';
import { Markdown } from './Markdown';
import StatusBadge, { issueBadge, prBadge } from '../ui/StatusBadge';
import { useComposer } from '../composer/ComposerContext';
import './loop.css';
import './phase1.css';

export default function LoopHome({
  project,
  onLocateFunction,
  onOpenFile,
  worktree,
  authors,
  rightOpen = true,
}: {
  project: ProjectView | null;
  onLocateFunction?: (id: string) => void;
  onOpenFile?: (file: string, line?: number) => void;
  worktree?: ReactNode;
  authors?: Record<string, string>;
  rightOpen?: boolean;
}) {
  const { state, error, refresh, act, initialize } = useLoop();
  const c = useComposer();
  const [route, setRoute] = useState<LoopRoute>({ page: 'home' });
  const [selected, select] = useState<TreeSelection | null>(null);
  const [create, setCreate] = useState<{ title?: string; body?: string } | null>(null);
  const [notice, setNotice] = useState('');
  const root = useRef<HTMLDivElement>(null);

  const navigate = (r: LoopRoute) => {
    setRoute(r);
    requestAnimationFrame(() => {
      if (root.current) root.current.scrollTop = 0;
    });
    window.dispatchEvent(new CustomEvent('vibec:task-location', { detail: r }));
  };

  useEffect(() => {
    const syncPending = () => {
      const r = takePendingRoute();
      if (r) navigate(r);
    };
    syncPending();
    const open = (e: Event) => {
      setCreate((e as CustomEvent).detail ?? {});
      navigate({ page: 'home' });
    };
    const issueEv = (e: Event) => navigate({ page: 'issue', issueId: Number((e as CustomEvent).detail) });
    const notify = (e: Event) => setNotice(String((e as CustomEvent).detail));
    window.addEventListener('vibec:loop-route', syncPending);
    window.addEventListener('vibec:new-issue', open);
    window.addEventListener('vibec:select-issue', issueEv);
    window.addEventListener('vibec:loop-notice', notify);
    return () => {
      window.removeEventListener('vibec:loop-route', syncPending);
      window.removeEventListener('vibec:new-issue', open);
      window.removeEventListener('vibec:select-issue', issueEv);
      window.removeEventListener('vibec:loop-notice', notify);
    };
  }, []);

  const openSelection = (s: TreeSelection) =>
    navigate(s.kind === 'pr' ? { page: 'pr', prId: s.prId } : s.kind === 'final' ? { page: 'final', issueId: s.issueId } : { page: 'issue', issueId: s.issueId });

  const tab = route.page === 'home' ? route.tab ?? 'graph' : 'graph';
  const issue = state && 'issueId' in route ? state.issues.find((i) => i.id === route.issueId) : null;

  const previewPr = state && selected?.kind === 'pr' ? state.prs.find((p) => p.id === selected.prId) ?? null : null;
  const previewPrIssue = previewPr && state ? state.issues.find((i) => i.id === previewPr.issueId) ?? null : null;
  const previewIssue =
    state && selected && selected.kind !== 'pr' ? state.issues.find((i) => i.id === selected.issueId) ?? null : null;
  const previewIssuePrs = previewIssue && state ? state.prs.filter((p) => p.issueId === previewIssue.id) : [];
  const previewIssueUat = previewIssue && state ? state.uats.find((u) => u.issueId === previewIssue.id) : undefined;
  const previewPreferUat =
    !!previewIssue &&
    (selected?.kind === 'final' ||
      previewIssue.status === 'awaiting_uat' ||
      previewIssue.syncConflict ||
      (previewIssuePrs.length > 0 &&
        previewIssuePrs.every((p) => p.status === 'merged') &&
        previewIssue.status !== 'closed' &&
        previewIssue.status !== 'cancelled'));

  const todoGroups = state ? inboxGroups(state).filter((g) => g.items.length > 0) : [];

  return (
    <UserNameContext value={state?.userName ?? ''}>
      <div className="loop-root v3-root" ref={root}>
        {error && (
          <div className="loop-error" role="alert">
            {error}
            <button onClick={() => void refresh()}>重试</button>
          </div>
        )}
        {notice && (
          <div className="loop-notice">
            {notice}
            <button onClick={() => setNotice('')}>关闭</button>
          </div>
        )}
        {!state ? (
          <div className="ui-empty">正在读取任务…</div>
        ) : route.page === 'pr' ? (
          <PrReview
            state={state}
            prId={route.prId}
            project={project}
            act={act}
            navigate={navigate}
            onLocateFunction={onLocateFunction}
            onOpenFile={onOpenFile}
          />
        ) : route.page === 'final' ? (
          <FinalPr
            state={state}
            issueId={route.issueId}
            act={act}
            navigate={navigate}
            project={project}
            onLocateFunction={onLocateFunction}
            onOpenPrompt={() => {
              if (issue) c.add({ kind: 'issue', id: issue.id, label: `#${issue.id} ${issue.title}`, payload: {} });
            }}
          />
        ) : route.page === 'issue' && issue ? (
          <IssueDetail key={issue.id} issue={issue} state={state} project={project} navigate={navigate} onLocate={onLocateFunction} />
        ) : (
          <div className={`v3-page ${rightOpen ? '' : 'v3-right-off'}`}>
            <header className="v3-page-head">
              <TaskHeader state={state} onCreate={() => setCreate({})} />
              <nav className="v3-tabs">
                {([
                  ['graph', '提交图'],
                  ['all', '全部 issue'],
                  ['worktree', '工作区改动'],
                ] as const).map(([id, label]) => (
                  <button key={id} className={tab === id ? 'on' : ''} onClick={() => navigate({ page: 'home', tab: id })}>
                    {label}
                    {id === 'all' && <b>{state.issues.length}</b>}
                  </button>
                ))}
              </nav>
            </header>

            <div className="v3-cols">
              <main className="v3-main">
                {!state.isRepo || !state.mainHead ? (
                  <InitGit isRepo={state.isRepo} hasCommits={state.graph.commits.length > 0} initialize={initialize} />
                ) : tab === 'graph' ? (
                  <GitTree authors={authors} state={state} selected={selected} onSelect={select} onOpen={openSelection} />
                ) : tab === 'worktree' ? (
                  worktree
                ) : (
                  <div className="v3-card">
                    <header>全部 issue · {state.issues.length}</header>
                    {sortIssuesLatestFirst(state.issues).map((i) => (
                      <button key={i.id} className="v3-list-row" onClick={() => navigate({ page: 'issue', issueId: i.id })}>
                        <strong>
                          #{i.id} {i.title}
                        </strong>
                        <StatusBadge status={issueBadge(i, state)} />
                        <small>{i.branch}</small>
                      </button>
                    ))}
                    {!state.issues.length && <p className="ui-empty">从一个 issue 开始</p>}
                  </div>
                )}
              </main>

              {rightOpen && (
                <aside className="v3-aside" aria-label="任务详情预览与待办">
                  {previewPr && (
                    <section className="v3-preview-card">
                      <div className="v3-preview-head">
                        <span className="v3-preview-kicker">PR {previewPr.id}</span>
                        <StatusBadge status={prBadge(previewPr)} />
                        <button type="button" className="v3-preview-close" title="清除选中" aria-label="清除选中" onClick={() => select(null)}>
                          ×
                        </button>
                      </div>
                      <h3>{previewPr.title}</h3>
                      <div className="v3-preview-meta">
                        <AgentIdentity agent={previewPr.agent} size={18} />
                        <code className="ref">{previewPr.branch}</code>
                        <span className="v3-preview-sha">{previewPr.head.slice(0, 7)}</span>
                      </div>
                      <div className="v3-preview-body">
                        <Markdown text={previewPr.sections.what} empty="暂无「改了什么」说明" compact />
                      </div>
                      <div className="v3-preview-stats">
                        <span>{previewPr.touchedFunctions.length} 个函数</span>
                        <span>{previewPr.diff.length} 个文件</span>
                        <span>{previewPr.comments.filter((cm) => !cm.resolved).length} 条未处理评论</span>
                        <span>
                          {previewPr.checkFindings === null
                            ? '待检查'
                            : previewPr.checkFindings === 0
                              ? '检查通过'
                              : `${previewPr.checkFindings} 个检查问题`}
                        </span>
                      </div>
                      <div className="v3-preview-actions">
                        <button type="button" className="btn-primary" onClick={() => navigate({ page: 'pr', prId: previewPr.id })}>
                          去审阅 PR →
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            c.add({
                              kind: 'issue',
                              id: previewPr.issueId,
                              label: `#${previewPr.issueId} ${previewPrIssue?.title ?? previewPr.title}`,
                              payload: {},
                            })
                          }
                        >
                          加入 AI 任务
                        </button>
                      </div>
                    </section>
                  )}

                  {previewIssue && (
                    <section className="v3-preview-card">
                      <div className="v3-preview-head">
                        <span className="v3-preview-kicker">#{previewIssue.id}</span>
                        <StatusBadge status={issueBadge(previewIssue, state)} />
                        <button type="button" className="v3-preview-close" title="清除选中" aria-label="清除选中" onClick={() => select(null)}>
                          ×
                        </button>
                      </div>
                      <h3>{previewIssue.title}</h3>
                      <div className="v3-preview-meta">
                        <code className="ref">{previewIssue.branch}</code>
                        {previewIssue.featHead && <span className="v3-preview-sha">{previewIssue.featHead.slice(0, 7)}</span>}
                      </div>
                      <div className="v3-preview-body">
                        <Markdown
                          text={selected?.kind === 'final' && previewIssue.finalSummary ? previewIssue.finalSummary : previewIssue.body}
                          empty="尚未填写需求说明"
                          compact
                        />
                      </div>
                      <div className="v3-preview-stats">
                        <span>
                          PR {previewIssuePrs.filter((p) => p.status === 'merged').length}/{previewIssuePrs.length} 已合并
                        </span>
                        <span>
                          {previewIssueUat?.report
                            ? previewIssueUat.valid
                              ? previewIssueUat.report.verdict === 'pass'
                                ? 'UAT 通过'
                                : 'UAT 不通过'
                              : 'UAT 报告失效'
                            : `${previewIssueUat?.tutorial.length ?? 0} 条验收`}
                        </span>
                      </div>
                      {previewIssuePrs.some((p) => p.status !== 'merged') && (
                        <div className="v3-preview-prs">
                          {previewIssuePrs
                            .filter((p) => p.status !== 'merged')
                            .map((p) => (
                              <button key={p.id} type="button" className="v3-preview-pr" onClick={() => navigate({ page: 'pr', prId: p.id })}>
                                <span>
                                  PR {p.id} · {p.title}
                                </span>
                                <StatusBadge status={prBadge(p)} />
                              </button>
                            ))}
                        </div>
                      )}
                      <div className="v3-preview-actions">
                        {previewPreferUat ? (
                          <>
                            <button type="button" className="btn-primary" onClick={() => navigate({ page: 'final', issueId: previewIssue.id })}>
                              去 UAT 验收 →
                            </button>
                            <button type="button" onClick={() => navigate({ page: 'issue', issueId: previewIssue.id })}>
                              Issue 详情
                            </button>
                          </>
                        ) : (
                          <button type="button" className="btn-primary" onClick={() => navigate({ page: 'issue', issueId: previewIssue.id })}>
                            查看 Issue 详情 →
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() =>
                            c.add({
                              kind: 'issue',
                              id: previewIssue.id,
                              label: `#${previewIssue.id} ${previewIssue.title}`,
                              payload: {},
                            })
                          }
                        >
                          加入 AI 任务
                        </button>
                      </div>
                    </section>
                  )}

                  <section className="v3-focus">
                    <h4>待办收件箱</h4>
                    {todoGroups.map((g) => (
                      <div className="v3-todo-group" key={g.label}>
                        <h3>
                          {g.label} <small>{g.items.length}</small>
                        </h3>
                        {g.items.map((item, n) => {
                          const pr = item.kind === 'pr' ? state.prs.find((p) => p.id === item.prId) : null;
                          const itemIssue = state.issues.find((i) => i.id === (item.kind === 'pr' ? pr?.issueId : item.issueId));
                          return (
                            <div className="v3-todo" key={n}>
                              <button
                                type="button"
                                onClick={() => {
                                  select(item);
                                  if (tab !== 'graph') navigate({ page: 'home', tab: 'graph' });
                                }}
                              >
                                <strong>
                                  {pr ? `PR ${pr.id}` : `#${itemIssue?.id}`} · {pr?.title ?? itemIssue?.title}
                                </strong>
                              </button>
                              <button type="button" className="v3-direct" onClick={() => openSelection(item)}>
                                {item.kind === 'pr' ? '审阅' : item.kind === 'final' ? '验收' : '查看'} →
                              </button>
                            </div>
                          );
                        })}
                      </div>
                    ))}
                    {todoGroups.length === 0 && (
                      <div className="v3-todo-empty">
                        <span>✓</span>
                        <p>
                          <strong>当前没有待办</strong>新建 issue，或从画布整理下一轮改动。
                        </p>
                      </div>
                    )}
                  </section>
                </aside>
              )}
            </div>
          </div>
        )}
        {state && create && (
          <NewIssue
            initial={create}
            error={error}
            nextId={Math.max(0, ...state.issues.map((i) => i.id)) + 1}
            act={act}
            onClose={() => setCreate(null)}
            onCreated={(id) => {
              setCreate(null);
              navigate({ page: 'issue', issueId: id });
            }}
          />
        )}
      </div>
    </UserNameContext>
  );
}
