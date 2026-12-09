import { useMemo, useState } from 'react';
import { shortName, type Draft, type Fn, type Global, type ProjectView } from '../api';
import { entryLabel, isInterrupt, type FrameworkFilter } from './frameworkModel';
import { splitPageLabel, type ProgramPage } from './programPages';
import { draftLabels } from './draftModel';
import ContextMenu, { type MenuItem, type MenuState } from '../ContextMenu';
import { MI } from '../menuIcons';
import './framework.css';

export interface CanvasSidebarProps {
  project: ProjectView;
  pages: ProgramPage[];
  activePage: ProgramPage | null;
  onPageChange: (key: string) => void;
  threads: string[];
  onThreadsChange: (next: string[]) => void;
  only: FrameworkFilter['only'];
  onOnlyChange: (only: FrameworkFilter['only']) => void;
  selected: string | null;
  hiddenIds?: ReadonlySet<string>;
  onRestoreFunction?: (fnId: string) => void;
  onRestoreAllFunctions?: () => void;
  onSelectFunction: (fnId: string) => void;
  onSelectVariable: (varName: string) => void;
  drafts: Draft[];
  draftIssueIds?: Record<string, number>;
  onCreateFreeCard?: () => void;
}

const THREAD_DOT_COLORS = [
  '#4f83c7', // 0: blue
  '#4ea15c', // 1: green
  '#c49a2b', // 2: amber
  '#8968be', // 3: purple
  '#d67247', // 4: coral orange (fixed for interrupts via isInterrupt)
  '#479c95', // 5: teal
  '#c26693', // 6: rose
  '#768aa1', // 7: slate gray (also 'other')
] as const;

const NORMAL_COLOR_SLOTS = [0, 1, 2, 3, 5, 6, 7] as const;

interface ThreadGroup {
  id: string;
  label: string;
  color: string;
  isOther: boolean;
  functions: Fn[];
}

interface SharedVarItem {
  variable: Global;
  reads: number;
  writes: number;
}

interface DraftSummaryItem {
  id: string;
  label: string;
  text: string;
  issueId?: number;
  fnId?: string;
  varName?: string;
}

function FilterIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M2.25 3.25h11.5L9.5 8.35v3.9l-3 1.5V8.35L2.25 3.25Z"
        stroke="currentColor"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export default function CanvasSidebar(props: CanvasSidebarProps) {
  const {
    project,
    pages,
    activePage,
    onPageChange,
    threads,
    onThreadsChange,
    only,
    onOnlyChange,
    selected,
    hiddenIds,
    onRestoreFunction,
    onRestoreAllFunctions,
    onSelectFunction,
    onSelectVariable,
    drafts,
    draftIssueIds,
    onCreateFreeCard,
  } = props;

  const activeOnly: NonNullable<FrameworkFilter['only']> = only ?? 'all';
  const [fnMenu, setFnMenu] = useState<MenuState | null>(null);

  const pageFunctions = useMemo(() => {
    const nonLib = project.functions.filter(f => !f.library);
    return activePage ? nonLib.filter(f => activePage.ids.has(f.id)) : nonLib;
  }, [project.functions, activePage]);

  const byId = useMemo(() => new Map(pageFunctions.map(f => [f.id, f])), [pageFunctions]);

  const findingCountsByFn = useMemo(() => {
    const counts = new Map<string, number>();
    const findings = project.findings ?? [];
    if (!findings.length) return counts;
    for (const fn of pageFunctions) {
      let count = 0;
      for (const item of findings) {
        if (
          item.function === fn.id ||
          (!item.function && item.file === fn.file && item.line >= fn.line && item.line <= fn.endLine)
        ) {
          count++;
        }
      }
      if (count > 0) counts.set(fn.id, count);
    }
    return counts;
  }, [pageFunctions, project.findings]);

  const changedIds = useMemo(() => {
    const ids = new Set<string>();
    const resolveRef = (raw?: string) => {
      if (!raw) return;
      if (byId.has(raw)) {
        ids.add(raw);
        return;
      }
      const idx = raw.lastIndexOf(':');
      if (idx > 0) {
        const fnId = raw.slice(0, idx);
        if (byId.has(fnId)) ids.add(fnId);
      }
    };
    for (const fn of pageFunctions) {
      if (fn.hash === 'draft') ids.add(fn.id);
    }
    for (const d of drafts) {
      resolveRef(d.fnId);
      if (typeof d.meta?.targetId === 'string') resolveRef(d.meta.targetId);
      if (d.kind === 'add_call') resolveRef(d.after);
      if (Array.isArray(d.meta?.fnIds)) {
        for (const ref of d.meta.fnIds) {
          if (typeof ref === 'string') resolveRef(ref);
        }
      }
      if (d.kind === 'free_link') {
        resolveRef(d.from);
        resolveRef(d.to);
      }
    }
    return ids;
  }, [pageFunctions, drafts, byId]);

  const filterCounts = useMemo(() => {
    const missing = pageFunctions.filter(f => f.status !== 'fresh').length;
    const findings = pageFunctions.filter(f => (findingCountsByFn.get(f.id) ?? 0) > 0).length;
    return {
      all: pageFunctions.length,
      changed: changedIds.size,
      missing,
      findings,
    };
  }, [pageFunctions, changedIds, findingCountsByFn]);

  const groups = useMemo<ThreadGroup[]>(() => {
    const rawRoots = [...new Set((activePage?.roots ?? project.threadMap.roots).filter(id => byId.has(id)))];
    const owner = new Map<string, string>();
    const rootColors = new Map<string, string>();
    let normalColor = 0;

    for (const root of rawRoots) {
      for (const id of project.threadMap.groups[root] ?? []) {
        if (byId.has(id) && !owner.has(id)) owner.set(id, root);
      }
      owner.set(root, root);
      const rootFn = byId.get(root)!;
      rootColors.set(
        root,
        isInterrupt(rootFn)
          ? THREAD_DOT_COLORS[4]
          : THREAD_DOT_COLORS[NORMAL_COLOR_SLOTS[normalColor++ % NORMAL_COLOR_SLOTS.length]],
      );
    }

    const outgoing = new Map<string, string[]>();
    for (const e of project.edges) {
      if (e.kind !== 'call') continue;
      const list = outgoing.get(e.from) ?? [];
      list.push(e.to);
      outgoing.set(e.from, list);
    }

    const rootSet = new Set(rawRoots);
    const result: ThreadGroup[] = rawRoots.map(root => {
      const rootFn = byId.get(root)!;
      const ordered: Fn[] = [];
      const seen = new Set<string>();
      const visit = (id: string) => {
        if (seen.has(id) || owner.get(id) !== root) return;
        const fn = byId.get(id);
        if (!fn) return;
        seen.add(id);
        ordered.push(fn);
        for (const to of outgoing.get(id) ?? []) {
          if (!rootSet.has(to)) visit(to);
        }
      };
      visit(root);
      for (const fn of pageFunctions) {
        if (owner.get(fn.id) === root && !seen.has(fn.id)) visit(fn.id);
      }
      const sameNameCount = pageFunctions.filter(f => f.name === rootFn.name).length;
      const label = sameNameCount > 1 ? entryLabel(rootFn, pageFunctions) : shortName(rootFn);
      return {
        id: root,
        label,
        color: rootColors.get(root) ?? THREAD_DOT_COLORS[7],
        isOther: false,
        functions: ordered,
      };
    });

    const otherFns = pageFunctions.filter(f => !owner.has(f.id));
    if (otherFns.length) {
      result.push({
        id: '__other__',
        label: '其他函数',
        color: THREAD_DOT_COLORS[7],
        isOther: true,
        functions: otherFns,
      });
    }
    return result;
  }, [activePage, project.threadMap, project.edges, byId, pageFunctions]);

  const hideEmptyGroups =
    activeOnly === 'missing' ||
    activeOnly === 'findings' ||
    (activeOnly === 'changed' && changedIds.size > 0);

  const visibleGroups = useMemo(() => {
    const matchFn = (fn: Fn) => {
      if (activeOnly === 'missing') return fn.status !== 'fresh';
      if (activeOnly === 'findings') return (findingCountsByFn.get(fn.id) ?? 0) > 0;
      if (activeOnly === 'changed' && changedIds.size > 0) return changedIds.has(fn.id);
      return true;
    };
    const next = groups.map(g => ({ ...g, functions: g.functions.filter(matchFn) }));
    return hideEmptyGroups ? next.filter(g => g.functions.length > 0) : next;
  }, [groups, activeOnly, changedIds, findingCountsByFn, hideEmptyGroups]);

  const sharedVars = useMemo<SharedVarItem[]>(() => {
    const items: SharedVarItem[] = [];
    for (const variable of project.globals) {
      if (variable.isConst) continue;
      let reads = 0;
      let writes = 0;
      for (const fn of pageFunctions) {
        if (fn.globals.includes(variable.name)) reads++;
        if (fn.writes.includes(variable.name)) writes++;
      }
      if (reads > 0 || writes > 0) {
        items.push({ variable, reads, writes });
      }
    }
    items.sort((a, b) => b.writes + b.reads - (a.writes + a.reads) || a.variable.name.localeCompare(b.variable.name));
    return items;
  }, [project.globals, pageFunctions]);

  const draftItems = useMemo<DraftSummaryItem[]>(() => {
    const allById = new Map(project.functions.map(f => [f.id, f]));
    const fnName = (id?: string) => {
      if (!id) return '未知函数';
      const hit = byId.get(id) ?? allById.get(id);
      return hit ? shortName(hit) : id.split('#').pop() ?? id;
    };
    const resolveEndpoint = (raw?: string) => {
      if (!raw) return '未命名';
      const card = drafts.find(c => c.id === raw && c.kind === 'free_card');
      if (card) {
        return card.text?.split(/\r?\n/).map(s => s.trim()).find(Boolean) || '自由卡片';
      }
      const exact = byId.get(raw) ?? allById.get(raw);
      if (exact) return shortName(exact);
      const idx = raw.lastIndexOf(':');
      if (idx > 0) {
        const fnId = raw.slice(0, idx);
        const fnHit = byId.get(fnId) ?? allById.get(fnId);
        if (fnHit) return `${shortName(fnHit)} 步骤`;
      }
      return raw.split('#').pop() ?? raw;
    };

    return drafts.map(d => {
      const label = draftLabels[d.kind] ?? d.kind;
      const issueId = draftIssueIds?.[d.id];
      if (d.kind === 'free_card') {
        const firstLine = d.text?.split(/\r?\n/).map(s => s.trim()).find(Boolean) || '空白自由卡片';
        return { id: d.id, label, text: firstLine, issueId };
      }
      if (d.kind === 'free_link') {
        const fromId = d.from && byId.has(d.from) ? d.from : undefined;
        return {
          id: d.id,
          label,
          text: `${resolveEndpoint(d.from)} → ${resolveEndpoint(d.to)}`,
          issueId,
          fnId: fromId,
        };
      }
      if (d.kind === 'add_call') {
        return {
          id: d.id,
          label,
          text: `${fnName(d.fnId)} → ${fnName(d.after)}`,
          issueId,
          fnId: d.fnId,
        };
      }
      if (d.kind === 'new_var' || d.kind === 'del_var') {
        const varName = d.name ?? d.after ?? d.before ?? '共享变量';
        return { id: d.id, label, text: varName, issueId, varName };
      }
      if (d.kind === 'new_fn' || d.kind === 'new_thread') {
        const targetId = typeof d.meta?.targetId === 'string' ? d.meta.targetId : d.fnId;
        return {
          id: d.id,
          label,
          text: d.name ?? d.after ?? '新函数',
          issueId,
          fnId: targetId,
        };
      }
      return {
        id: d.id,
        label,
        text: `${fnName(d.fnId)} · ${d.after ?? d.before ?? '步骤调整'}`,
        issueId,
        fnId: d.fnId,
      };
    });
  }, [drafts, draftIssueIds, project.functions, byId]);

  const [openMap, setOpenMap] = useState<Record<string, boolean>>({});
  const [varsOpen, setVarsOpen] = useState(() => sharedVars.length > 0 && sharedVars.length <= 6);
  const [draftsOpen, setDraftsOpen] = useState(true);

  const pagePrefix = activePage?.key ?? '__all__';
  const isGroupOpen = (group: ThreadGroup, index: number) => {
    const key = `${pagePrefix}:${group.id}`;
    if (key in openMap) return openMap[key];
    return index === 0 || visibleGroups.length <= 3 || group.functions.some(f => f.id === selected);
  };
  const toggleGroupOpen = (group: ThreadGroup, currentlyOpen: boolean) => {
    const key = `${pagePrefix}:${group.id}`;
    setOpenMap(old => ({ ...old, [key]: !currentlyOpen }));
  };

  const toggleThreadFilter = (rootId: string) => {
    const next = threads.includes(rootId)
      ? threads.filter(id => id !== rootId)
      : [...threads, rootId];
    onThreadsChange(next);
  };

  const handleCreateFreeCard = () => {
    if (onCreateFreeCard) onCreateFreeCard();
    else window.dispatchEvent(new Event('vibec:canvas-new-free-card'));
  };

  const filterOptions: { key: NonNullable<FrameworkFilter['only']>; label: string; count: number }[] = [
    { key: 'all', label: '全部', count: filterCounts.all },
    { key: 'changed', label: '正在改动', count: filterCounts.changed },
    { key: 'missing', label: '缺/过期', count: filterCounts.missing },
    { key: 'findings', label: '有检查问题', count: filterCounts.findings },
  ];

  const globalNames = useMemo(() => new Set(project.globals.map(g => g.name)), [project.globals]);

  return (
    <nav className="fw-sidebar" aria-label="画布工程导航">
      {pages.length > 0 && (
        <section className="fw-sb-block">
          <div className="fw-sb-head">
            <span>程序入口</span>
            <span className="fw-sb-count">{pages.length}</span>
          </div>
          <div className="fw-sb-pages" role="listbox" aria-label="程序入口">
            {pages.map(pg => {
              const active = pg.key === (activePage?.key ?? pages[0]?.key);
              const { name, file } = splitPageLabel(pg.label);
              return (
                <button
                  key={pg.key}
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={`fw-sb-page-btn ${active ? 'is-active' : ''}`}
                  title={pg.label}
                  onClick={() => onPageChange(pg.key)}
                >
                  <span className="fw-sb-page-name">{name}</span>
                  {file && <span className="fw-sb-page-file">{file}</span>}
                </button>
              );
            })}
          </div>
        </section>
      )}

      <section className="fw-sb-block">
        <div className="fw-sb-head">
          <span>状态筛选</span>
        </div>
        <div className="fw-sb-filters" role="group" aria-label="函数状态筛选">
          {filterOptions.map(opt => {
            const active = activeOnly === opt.key;
            return (
              <button
                key={opt.key}
                type="button"
                className={`fw-sb-filter-btn ${active ? 'is-active' : ''}`}
                aria-pressed={active}
                onClick={() => onOnlyChange(opt.key)}
              >
                <span className="fw-sb-filter-label">{opt.label}</span>
                <span className="fw-sb-filter-num">{opt.count}</span>
              </button>
            );
          })}
        </div>
        {activeOnly === 'changed' && changedIds.size === 0 && (
          <p className="fw-sb-hint">画布中已按正在改动筛选（PR 改动在画布高亮）</p>
        )}
      </section>

      <section className="fw-sb-block">
        <div className="fw-sb-head">
          <span>线程与调用</span>
          <span className="fw-sb-count">{groups.length}</span>
          <button
            type="button"
            className={`fw-sb-reset ${threads.length > 0 ? 'is-active' : ''}`}
            disabled={threads.length === 0}
            onClick={() => onThreadsChange([])}
          >
            全部线程
          </button>
        </div>
        {visibleGroups.length ? (
          <div className="fw-sb-tree">
            {visibleGroups.map((group, index) => {
              const open = isGroupOpen(group, index);
              const isFiltered = !group.isOther && threads.includes(group.id);
              const dimmed = threads.length > 0 && !isFiltered;
              return (
                <div key={group.id} className={`fw-sb-thread ${dimmed ? 'is-dimmed' : ''}`}>
                  <div className="fw-sb-thread-row">
                    <button
                      type="button"
                      className="fw-sb-thread-toggle"
                      aria-expanded={open}
                      onClick={() => toggleGroupOpen(group, open)}
                      title={group.label}
                    >
                      <span className={`fw-sb-chevron ${open ? 'is-open' : ''}`} aria-hidden="true">
                        ▸
                      </span>
                      <span className="fw-sb-dot" style={{ background: group.color }} aria-hidden="true" />
                      <span className="fw-sb-thread-name">{group.label}</span>
                      <span className="fw-sb-thread-num">{group.functions.length}</span>
                    </button>
                    {!group.isOther && (
                      <button
                        type="button"
                        className={`fw-sb-filter-icon ${isFiltered ? 'is-on' : ''}`}
                        aria-pressed={isFiltered}
                        aria-label={isFiltered ? `取消只看 ${group.label}` : `只看 ${group.label}`}
                        title={isFiltered ? '取消线程过滤' : '只看此线程'}
                        onClick={() => toggleThreadFilter(group.id)}
                      >
                        <FilterIcon />
                      </button>
                    )}
                  </div>
                  {open && (
                    <div className="fw-sb-fn-list">
                      {group.functions.map(fn => {
                        const isSelected = selected === fn.id;
                        const isHidden = !!hiddenIds?.has(fn.id);
                        const findingCount = findingCountsByFn.get(fn.id) ?? 0;
                        return (
                          <button
                            key={fn.id}
                            type="button"
                            className={`fw-sb-fn ${isSelected ? 'is-selected' : ''} ${isHidden ? 'is-hidden' : ''}`}
                            title={isHidden ? `${fn.annotation?.summary || fn.file}\n（已隐藏，右键恢复显示）` : (fn.annotation?.summary || fn.file)}
                            onClick={() => onSelectFunction(fn.id)}
                            onContextMenu={e => {
                              if (!isHidden || !onRestoreFunction) return;
                              e.preventDefault();
                              e.stopPropagation();
                              const items: MenuItem[] = [
                                {
                                  label: '恢复显示',
                                  icon: MI.eye,
                                  onClick: () => onRestoreFunction(fn.id),
                                },
                              ];
                              if ((hiddenIds?.size ?? 0) > 1 && onRestoreAllFunctions) {
                                items.push({
                                  label: `恢复全部已隐藏 (${hiddenIds!.size})`,
                                  icon: MI.refresh,
                                  onClick: onRestoreAllFunctions,
                                });
                              }
                              setFnMenu({ x: e.clientX, y: e.clientY, items });
                            }}
                          >
                            <span className="fw-sb-fn-name">{shortName(fn)}</span>
                            <span className="fw-sb-indicators">
                              {isHidden && <span className="fw-sb-hidden-label">已隐藏</span>}
                              {findingCount > 0 && (
                                <span
                                  className="fw-sb-finding-dot"
                                  title={`${findingCount} 项代码检查问题`}
                                >
                                  {findingCount}
                                </span>
                              )}
                              {fn.status === 'stale' && (
                                <span className="fw-sb-status-dot is-stale" title="说明过期" />
                              )}
                              {fn.status === 'missing' && (
                                <span className="fw-sb-status-dot is-missing" title="说明缺失" />
                              )}
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <p className="fw-sb-empty">当前筛选无匹配函数</p>
        )}
      </section>

      <details
        className="fw-sb-details"
        open={varsOpen}
        onToggle={e => setVarsOpen(e.currentTarget.open)}
      >
        <summary className="fw-sb-details-summary">
          <span className={`fw-sb-chevron ${varsOpen ? 'is-open' : ''}`} aria-hidden="true">
            ▸
          </span>
          <span>共享变量</span>
          <span className="fw-sb-count">{sharedVars.length}</span>
        </summary>
        <div className="fw-sb-details-body">
          {sharedVars.length ? (
            sharedVars.map(({ variable, reads, writes }) => {
              const isSelected = selected === `g:${variable.name}`;
              return (
                <button
                  key={variable.name}
                  type="button"
                  className={`fw-sb-var-row ${isSelected ? 'is-selected' : ''}`}
                  title={`${variable.ty} · ${variable.file}:${variable.line}`}
                  onClick={() => onSelectVariable(variable.name)}
                >
                  <span className="fw-sb-var-name">{variable.name}</span>
                  <span className="fw-sb-var-tags">
                    {reads > 0 && <span className="fw-sb-mini-tag">读 {reads}</span>}
                    {writes > 0 && <span className="fw-sb-mini-tag is-write">写 {writes}</span>}
                  </span>
                </button>
              );
            })
          ) : (
            <p className="fw-sb-empty">当前入口页无共享变量</p>
          )}
        </div>
      </details>

      <details
        className="fw-sb-details"
        open={draftsOpen}
        onToggle={e => setDraftsOpen(e.currentTarget.open)}
      >
        <summary className="fw-sb-details-summary">
          <span className={`fw-sb-chevron ${draftsOpen ? 'is-open' : ''}`} aria-hidden="true">
            ▸
          </span>
          <span>草稿与自由卡片</span>
          <span className="fw-sb-count">{drafts.length}</span>
        </summary>
        <div className="fw-sb-details-body">
          <button
            type="button"
            className="fw-sb-new-card"
            onClick={handleCreateFreeCard}
          >
            ＋ 新建自由卡片
          </button>
          {draftItems.length ? (
            <div className="fw-sb-draft-list">
              {draftItems.map(item => {
                const canJumpFn = !!(item.fnId && byId.has(item.fnId));
                const canJumpVar = !!(item.varName && globalNames.has(item.varName));
                const lockTag = item.issueId !== undefined ? <span className="fw-sb-draft-lock">#{item.issueId} · 待 PR</span> : null;
                if (canJumpFn || canJumpVar) {
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className={`fw-sb-draft-item is-clickable ${item.issueId !== undefined ? 'is-locked' : ''}`}
                      title={item.text}
                      onClick={() => {
                        if (canJumpFn && item.fnId) onSelectFunction(item.fnId);
                        else if (canJumpVar && item.varName) onSelectVariable(item.varName);
                      }}
                    >
                      <span className="fw-sb-draft-kind">{item.label}</span>
                      {lockTag}
                      <span className="fw-sb-draft-text">{item.text}</span>
                    </button>
                  );
                }
                return (
                  <div key={item.id} className={`fw-sb-draft-item ${item.issueId !== undefined ? 'is-locked' : ''}`} title={item.text}>
                    <span className="fw-sb-draft-kind">{item.label}</span>
                    {lockTag}
                    <span className="fw-sb-draft-text">{item.text}</span>
                  </div>
                );
              })}
            </div>
          ) : (
            <p className="fw-sb-empty">暂无草稿改动</p>
          )}
        </div>
      </details>
      {fnMenu && <ContextMenu {...fnMenu} onClose={() => setFnMenu(null)} />}
    </nav>
  );
}
