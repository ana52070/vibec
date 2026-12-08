// 竖向 Git 树：左侧是分支车道（最新在上），右侧每个提交一行：说明 + issue / PR 状态胶囊 + 作者时间 + SHA。
import UserAvatar from '../ui/UserAvatar';
import AgentAvatar, { AgentIdentity } from '../ui/AgentAvatar';
import { commitIdentity } from '../ui/avatarModel';
import { useMemo, type CSSProperties } from 'react';
import { issueColor } from './taskModel';
import type { LoopState } from '../api';
import { buildTree, GRAPH_LANE, GRAPH_PAD, graphWidth, type PillTone, type TreeSelection } from './treeModel';
import { Empty } from './ui';
import StatusBadge from '../ui/StatusBadge';
import type { StatusTone } from '../ui/status';

export type { TreeSelection } from './treeModel';

const ROW = 38;
const TONE: Record<PillTone, string> = { main: 'var(--ink)', active: 'var(--accent)', good: 'var(--green)', bad: 'var(--red)', muted: 'var(--mute)', purple: 'var(--purple)' };
const badgeTone: Record<PillTone, StatusTone> = { main: 'muted', active: 'accent', good: 'green', bad: 'red', muted: 'muted', purple: 'purple' };
const laneX = (lane: number) => GRAPH_PAD + lane * GRAPH_LANE;

function ago(sec: number) {
  const d = Date.now() / 1000 - sec;
  if (d < 60) return '刚刚';
  if (d < 3600) return `${Math.floor(d / 60)} 分钟前`;
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  if (d < 86400 * 30) return `${Math.floor(d / 86400)} 天前`;
  return new Date(sec * 1000).toLocaleDateString();
}

/** 斜向连线用 S 形曲线，竖线保持直线 */
function seg(x1: number, y1: number, x2: number, y2: number) {
  if (x1 === x2) return `M ${x1} ${y1} L ${x2} ${y2}`;
  const m = (y1 + y2) / 2;
  return `M ${x1} ${y1} C ${x1} ${m} ${x2} ${m} ${x2} ${y2}`;
}

const same = (a: TreeSelection | null, b: TreeSelection | null) =>
  !!a && !!b && a.kind === b.kind && (a.kind === 'pr' ? a.prId === (b as { prId: string }).prId : a.issueId === (b as { issueId: number }).issueId);

export default function GitTree({
  state,
  selected,
  onSelect,
  onOpen,
  authors = {},
}: {
  state: LoopState;
  selected: TreeSelection | null;
  onSelect: (s: TreeSelection) => void;
  onOpen?: (s: TreeSelection) => void;
  authors?: Record<string, string>;
}) {
  const model = useMemo(() => buildTree(state), [state]);
  const graphW = graphWidth(model.width);
  const cols = `${graphW}px minmax(240px, 2.4fr) minmax(110px, 1.15fr) 152px 62px`;

  if (!state.isRepo) {
    return (
      <section className="loop-tree">
        <header>Git 树</header>
        <Empty>
          当前工程还不是 Git 仓库。
          <br />
          在工程目录初始化 Git 后，即可开始循环。
        </Empty>
      </section>
    );
  }

  // 选中 issue / PR 时，高亮该 issue 名下的所有提交行
  const selIssue = selected ? (selected.kind === 'pr' ? state.prs.find(p => p.id === selected.prId)?.issueId : selected.issueId) : undefined;
  const openTarget = onOpen ?? onSelect;

  return (
    <section className="loop-tree" style={{ '--gt-cols': cols } as CSSProperties}>
      <div className="v3-graph-head" style={{ gridTemplateColumns: cols }}>
        <span>图</span>
        <span>说明</span>
        <span>标签</span>
        <span>作者 · 时间</span>
        <span>SHA</span>
      </div>
      {!state.graph.commits.length ? (
        <Empty>还没有提交，先提交工程代码，再创建 issue。</Empty>
      ) : (
        <div className="gt-list" role="list">
          {model.rows.map(r => {
            const pr = state.prs.find(p => p.head === r.commit.sha || p.mergedSha === r.commit.sha);
            const identity = commitIdentity(r.commit, pr?.agent);
            const tone = r.tone;
            const color = r.owner.kind === 'issue' ? issueColor(r.owner.issueId) : TONE[tone];
            const active = same(r.select, selected);
            const related = selIssue !== undefined && r.owner.kind === 'issue' && r.owner.issueId === selIssue;
            const cx = laneX(r.lane),
              cy = ROW / 2;
            const nodeR = r.node === 'final' ? 6 : r.node === 'pr' ? 5 : 3.5;
            return (
              <div
                key={r.commit.sha}
                role="listitem"
                className={`gt-row ${r.owner.kind === 'main' ? 'gt-main' : ''} ${active ? 'gt-active' : related ? 'gt-related' : ''} ${r.select ? 'gt-clickable' : ''}`}
                style={{ gridTemplateColumns: cols }}
                tabIndex={r.select ? 0 : undefined}
                onKeyDown={e => {
                  if (e.target !== e.currentTarget || !r.select) return;
                  if (e.key === ' ') {
                    e.preventDefault();
                    onSelect(r.select);
                  } else if (e.key === 'Enter') {
                    e.preventDefault();
                    openTarget(r.select);
                  }
                }}
                onClick={() => r.select && onSelect(r.select)}
                onDoubleClick={() => r.select && openTarget(r.select)}
                title={`${r.commit.subject}\n${r.commit.short} · ${new Date(r.commit.time * 1000).toLocaleString()}${r.select ? '\n单击预览 · 双击打开详情' : ''}`}
              >
                <svg className="gt-graph" width={graphW} height={ROW} aria-hidden="true">
                  {r.segments.map((s, i) => {
                    const t = s.tone;
                    const d = s.half === 'top' ? seg(laneX(s.from), 0, laneX(s.to), cy) : seg(laneX(s.from), cy, laneX(s.to), ROW);
                    return <path key={i} d={d} fill="none" stroke={s.issueId ? issueColor(s.issueId) : TONE[t]} strokeWidth={t === 'main' && s.from === s.to ? 2.2 : 1.8} strokeLinecap="round" />;
                  })}
                  {r.node === 'commit' ? (
                    <circle cx={cx} cy={cy} r={nodeR} fill={color} />
                  ) : (
                    <circle cx={cx} cy={cy} r={nodeR} fill={r.node === 'final' ? TONE.purple : 'var(--paper)'} stroke={r.node === 'final' ? TONE.purple : color} strokeWidth={2} />
                  )}
                  {r.node === 'final' && <path d={`M ${cx - 2.6} ${cy} l 1.8 1.8 l 3.4 -3.6`} stroke="var(--paper)" strokeWidth={1.6} fill="none" />}
                  {r.alert && <circle cx={cx + 6} cy={cy - 6} r={3.2} fill="var(--red)" stroke="var(--paper)" strokeWidth={1.2} />}
                </svg>
                <div className="gt-subject-cell">
                  <span className="gt-subject">{r.commit.subject}</span>
                  {r.select && (
                    <button
                      type="button"
                      className="gt-open-btn"
                      onClick={e => {
                        e.stopPropagation();
                        openTarget(r.select!);
                      }}
                    >
                      打开 →
                    </button>
                  )}
                </div>
                <div className="gt-body">
                  {r.pills.map((p, i) => (
                    <button
                      key={i}
                      type="button"
                      className={`gt-pill gt-${p.tone}`}
                      title={p.title}
                      onClick={e => {
                        if (p.select) {
                          e.stopPropagation();
                          openTarget(p.select);
                        }
                      }}
                    >
                      <StatusBadge tone={badgeTone[p.tone]}>{p.text}</StatusBadge>
                    </button>
                  ))}
                </div>
                <span className="gt-time">
                  {identity.actor === 'vibec' ? (
                    <span className="ui-identity">
                      <AgentAvatar agent="vibec" size={20} />
                      <span>{identity.label}</span>
                    </span>
                  ) : identity.actor !== 'user' ? (
                    <AgentIdentity agent={identity.actor} size={20} />
                  ) : (
                    <span className="ui-identity">
                      <UserAvatar name={r.commit.author || authors[r.commit.sha] || state.userName} size={20} />
                      <span>{r.commit.author || authors[r.commit.sha] || state.userName || '你'}</span>
                    </span>
                  )}
                  <span>{ago(r.commit.time)}</span>
                </span>
                <span className="gt-sha">{r.commit.short}</span>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
