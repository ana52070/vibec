import { useEffect, useMemo, useState } from "react";
import { api, shortName, type Block, type Finding, type Fn, type GEdge, type ProjectView } from "./api";
import { FindingsSection } from "./Findings";
import StatusBadge from "./ui/StatusBadge";
import CodePane from "./CodePane";
import type { Index } from "./graph";
import NoteBox from "./NoteBox";
import { AI_DISCLAIMER, AiBadge, AiReviewList, InspectorFactMeta } from "./SourceBadge";
import { IndirectSection, SuspectSection } from "./StaleHints";
import { Markdown } from "./loop/Markdown";

interface Props {
  findings?: Finding[];
  onFix?: (f: Finding) => void;
  onOpenFile?: (rel: string, line: number) => void;
  onClose: () => void;
  fn: Fn;
  ix: Index;
  version: number;
  onSelect: (id: string) => void;
  onFocus?: (id: string) => void;
  onLocate?: (id: string) => void;
  onHoverRange?: (range: { file: string; from: number; to: number } | null) => void;
  onAnnotate?: (id: string) => void;
  hideCodePane?: boolean;
  note: string;
  onNote: (text: string) => void;
}

const STATUS = {
  fresh: ["说明最新", "st-fresh"],
  stale: ["代码已变 · 说明待更新", "st-stale"],
  missing: ["尚无白话说明", "st-missing"],
} as const;

interface FlatStep {
  key: string;
  depth: number;
  kind: Block["kind"] | "branch";
  line: number;
  endLine: number;
  label: string;
  aiAnnotated: boolean;
  badge?: string;
}

function flattenBlockSteps(fn: Fn, blocks: Block[], depth = 0, prefix = "b"): FlatStep[] {
  const out: FlatStep[] = [];
  blocks.forEach((b, idx) => {
    const key = `${prefix}-${idx}`;
    const aiText = fn.annotation?.blocks?.[String(b.line - fn.line)];
    if (b.kind === "if" || b.kind === "switch") {
      const kindLabel = b.kind === "switch" ? "分支" : "如果";
      out.push({
        key,
        depth,
        kind: b.kind,
        line: b.line,
        endLine: b.endLine,
        label: aiText ?? (b.cond ? b.cond : kindLabel),
        aiAnnotated: !!aiText,
        badge: kindLabel,
      });
      for (const [bi, br] of (b.branches ?? []).entries()) {
        if (!br.blocks.length) continue;
        const first = br.blocks[0], last = br.blocks[br.blocks.length - 1];
        out.push({
          key: `${key}-br-${bi}`,
          depth: depth + 1,
          kind: "branch",
          line: first.line,
          endLine: last.endLine,
          label: br.label,
          aiAnnotated: false,
        });
        out.push(...flattenBlockSteps(fn, br.blocks, depth + 2, `${key}-${bi}`));
      }
      return;
    }
    if (b.kind === "loop") {
      const forever = /^(1|true)$/.test((b.cond ?? "").trim()) || b.cond === ";;";
      out.push({
        key,
        depth,
        kind: "loop",
        line: b.line,
        endLine: b.endLine,
        label: aiText ?? (forever ? "一直循环" : b.cond || "循环"),
        aiAnnotated: !!aiText,
        badge: "循环",
      });
      out.push(...flattenBlockSteps(fn, b.body ?? [], depth + 1, key));
      return;
    }
    const codeLine = b.code.split("\n")[0]?.trim() || "";
    const badge = b.kind === "return" ? "返回" : b.kind === "jump" ? "跳转" : undefined;
    out.push({
      key,
      depth,
      kind: b.kind,
      line: b.line,
      endLine: b.endLine,
      label: aiText ?? codeLine,
      aiAnnotated: !!aiText,
      badge,
    });
  });
  return out;
}

function Links({ title, edges, pick, ix, onSelect }: { title: string; edges: GEdge[]; pick: (e: GEdge) => string; ix: Index; onSelect: (id: string) => void }) {
  if (!edges.length) return null;
  return (
    <div className="ins-links">
      <div className="ins-h">{title}</div>
      {edges.map((e) => {
        const f = ix.byId.get(pick(e));
        if (!f) return null;
        return (
          <div key={e.kind + pick(e)} className="row" onClick={() => onSelect(f.id)}>
            <i className={`dot dot-${f.status}`} />
            <span className="fn-name">
              {f.class ? f.class + "::" : ""}
              {shortName(f)}
            </span>
            {e.kind === "spawn" && <span className="tag tag-thread">线程</span>}
            {e.kind === "flow" && <span className="tag tag-flow">{e.label}</span>}
            {e.inferred && e.kind === "call" && <span className="dim small">推测</span>}
          </div>
        );
      })}
    </div>
  );
}

export default function Inspector({
  onClose,
  fn,
  ix,
  version,
  onSelect,
  onFocus,
  onLocate,
  onHoverRange,
  onAnnotate,
  hideCodePane,
  note,
  onNote,
  onOpenFile,
  findings,
  onFix,
}: Props) {
  const a = fn.annotation;
  const [label] = STATUS[fn.status];
  const [copied, setCopied] = useState(false);
  const [blocks, setBlocks] = useState<Block[] | null>(null);
  const [blocksError, setBlocksError] = useState("");

  useEffect(() => {
    let cancel = false;
    setBlocks(null);
    setBlocksError("");
    if (fn.hash === "draft") {
      setBlocks([]);
      return;
    }
    api
      .blocks(fn.id)
      .then((res) => {
        if (!cancel) setBlocks(res);
      })
      .catch((e) => {
        if (!cancel) setBlocksError(String(e));
      });
    return () => {
      cancel = true;
      onHoverRange?.(null);
    };
  }, [fn.id, fn.hash, version]);

  const flatSteps = useMemo(() => (blocks ? flattenBlockSteps(fn, blocks) : []), [fn, blocks]);
  const copy = (s: string) => {
    void navigator.clipboard.writeText(s).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    }, () => {});
  };
  const inc = ix.inc.get(fn.id) ?? [];
  const out = ix.out.get(fn.id) ?? [];
  const factInc = inc.filter((e) => e.kind !== "flow");
  const factOut = out.filter((e) => e.kind !== "flow");
  const aiInc = inc.filter((e) => e.kind === "flow");
  const aiOut = out.filter((e) => e.kind === "flow");
  const locateTarget = onLocate ?? onFocus;

  return (
    <div className="inspector">
      <div className="ins-top">
        <button className="ins-close" onClick={onClose} title="关闭" aria-label="关闭检查器">
          ×
        </button>
        <div className="ins-class">{fn.class ?? fn.module}</div>
        <div className="ins-name">{shortName(fn)}</div>
        <div className="ins-meta">
          <StatusBadge tone={fn.status === "fresh" ? "green" : fn.status === "stale" ? "amber" : "muted"}>{label}</StatusBadge>
          <span className="mono dim">
            {fn.file}:{fn.line}-{fn.endLine}
          </span>
        </div>
        <div className="ins-actions">
          {locateTarget && !fn.library && (
            <button type="button" className="btn-primary" onClick={() => locateTarget(fn.id)}>
              在画布中定位
            </button>
          )}
          {!hideCodePane && onOpenFile && (
            <button type="button" onClick={() => onOpenFile(fn.file, fn.line)}>
              在编辑器中打开
            </button>
          )}
          <button type="button" onClick={() => copy(fn.id)} title="复制函数 ID，可在 harness 里用 vibec show <ID>">
            {copied ? "已复制 ID" : "复制 ID"}
          </button>
        </div>

        <section className="ins-sec ins-sec-ai" aria-label="AI 的解读">
          <div className="ins-sec-h">
            AI 的解读 <AiBadge />
          </div>
          <div className="ins-ai-disclaimer">{AI_DISCLAIMER}</div>
          {a ? (
            <div className="ins-ann src-ai-block">
              <div className="card-summary">
                <Markdown text={a.summary} compact />
              </div>
              {a.note?.trim() && (
                <div className="ins-note-callout">
                  <Markdown text={a.note} compact />
                </div>
              )}
              {a.steps.length > 0 && !flatSteps.some((s) => s.aiAnnotated) && (
                <ol className="card-steps">
                  {a.steps.map((s, i) => (
                    <li key={i}>
                      <span className="n">{i + 1}</span>
                      <span>{s}</span>
                    </li>
                  ))}
                </ol>
              )}
              <AiReviewList review={a.review} />
            </div>
          ) : (
            <div className="ins-ann dim small">
              在 harness 里运行 <code>vibec stale</code>，让 AI 按 skill 补白话说明。
              {onAnnotate && (
                <div style={{ marginTop: 8 }}>
                  <button type="button" onClick={() => onAnnotate(fn.id)}>
                    加入补写说明任务
                  </button>
                </div>
              )}
            </div>
          )}

          {blocksError && <div className="dim small">步骤读取失败：{blocksError}</div>}
          {flatSteps.length > 0 && (
            <div className="ins-steps" aria-label="白话步骤">
              <div className="ins-h">
                步骤逻辑{onHoverRange ? "（悬停高亮源码 · 点击跳行）" : ""}
              </div>
              <div className="ins-step-list">
                {flatSteps.map((s) => (
                  <button
                    key={s.key}
                    type="button"
                    className={`ins-step-row ${s.kind === "branch" ? "is-branch" : ""} ${s.aiAnnotated ? "is-ai" : ""}`}
                    style={{ paddingLeft: `${8 + s.depth * 12}px` }}
                    onMouseEnter={() => onHoverRange?.({ file: fn.file, from: s.line, to: s.endLine })}
                    onMouseLeave={() => onHoverRange?.(null)}
                    onClick={() => onOpenFile?.(fn.file, s.line)}
                    title={`L${s.line}${s.endLine > s.line ? `-${s.endLine}` : ""}: ${s.label}`}
                  >
                    {s.badge && <span className={`ins-step-tag kind-${s.kind}`}>{s.badge}</span>}
                    <span className="ins-step-text">{s.label}</span>
                    <span className="ins-step-ln">L{s.line}</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          <SuspectSection fn={fn} />
          {(aiInc.length > 0 || aiOut.length > 0) && (
            <div className="ins-grid">
              <Links title="AI 登记的流入" edges={aiInc} pick={(e) => e.from} ix={ix} onSelect={onSelect} />
              <Links title="AI 登记的流出" edges={aiOut} pick={(e) => e.to} ix={ix} onSelect={onSelect} />
            </div>
          )}
        </section>

        <section className="ins-sec ins-sec-fact" aria-label="代码事实">
          <div className="ins-sec-h">代码事实</div>
          <InspectorFactMeta fn={fn} ix={ix} onSelect={onSelect} />
          {(factInc.length > 0 || factOut.length > 0) && (
            <div className="ins-grid">
              <Links title="谁调用它" edges={factInc} pick={(e) => e.from} ix={ix} onSelect={onSelect} />
              <Links title="它调用谁" edges={factOut} pick={(e) => e.to} ix={ix} onSelect={onSelect} />
            </div>
          )}
          <IndirectSection
            fn={fn}
            onJump={onOpenFile ? (line) => onOpenFile(fn.file, line) : undefined}
            onHover={onHoverRange ? (line) => onHoverRange(line ? { file: fn.file, from: line, to: line } : null) : undefined}
          />
          <FindingsSection findings={findings} onFix={onFix} onOpenFile={onOpenFile} />
        </section>

        <NoteBox value={note} onSave={onNote} />
      </div>
      {!hideCodePane && <CodePane file={fn.file} from={fn.line} to={fn.endLine} version={version} onOpen={onOpenFile} />}
    </div>
  );
}

/** 文件模式右侧检查器（光标不在函数内时）：展示当前文件函数速览与检查问题 */
export function FileInspector({
  rel,
  functions,
  findings,
  onOpenFile,
  onInspectFn,
  onLocate,
  onFix,
}: {
  rel: string;
  functions: Fn[];
  findings?: Finding[];
  onOpenFile: (rel: string, line: number) => void;
  onInspectFn?: (id: string) => void;
  onLocate?: (id: string) => void;
  onFix?: (f: Finding) => void;
}) {
  const fileFns = useMemo(() => functions.filter((f) => f.file === rel).sort((a, b) => a.line - b.line), [functions, rel]);
  const fileFindings = useMemo(() => (findings ?? []).filter((f) => f.file === rel), [findings, rel]);
  const fileName = rel.split(/[\\/]/).pop() ?? rel;

  return (
    <div className="inspector ins-file-overview">
      <div className="ins-top">
        <div className="ins-class">{rel}</div>
        <div className="ins-name">{fileName}</div>
        <div className="ins-meta">
          <span className="dim small">{fileFns.length} 个函数</span>
          {fileFindings.length > 0 && <StatusBadge tone="amber">{fileFindings.length} 个检查问题</StatusBadge>}
        </div>

        <section className="ins-sec" aria-label="文件函数速览">
          <div className="ins-sec-h">函数速览（点击跳行 · 光标移入函数体自动联动）</div>
          {fileFns.length === 0 ? (
            <div className="dim small">当前文件没有解析到函数。</div>
          ) : (
            <div className="ins-fn-list">
              {fileFns.map((f) => (
                <div
                  key={f.id}
                  role="button"
                  tabIndex={0}
                  className="ins-fn-item"
                  onClick={() => {
                    onOpenFile(f.file, f.line);
                    onInspectFn?.(f.id);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onOpenFile(f.file, f.line);
                      onInspectFn?.(f.id);
                    }
                  }}
                >
                  <i className={`dot dot-${f.status}`} />
                  <div className="ins-fn-body">
                    <div className="ins-fn-head">
                      <strong className="mono">{shortName(f)}</strong>
                      <span className="mono dim">L{f.line}</span>
                    </div>
                    <div className="ins-fn-sum">{f.annotation?.summary ?? "尚无白话说明"}</div>
                  </div>
                  {onLocate && !f.library && (
                    <button
                      type="button"
                      className="ins-fn-locate"
                      title="在画布中定位"
                      onClick={(e) => {
                        e.stopPropagation();
                        onLocate(f.id);
                      }}
                    >
                      画布
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
        </section>

        <FindingsSection findings={fileFindings} onFix={onFix} onOpenFile={onOpenFile} />
      </div>
    </div>
  );
}

/** 共享变量胶囊：谁写、谁读、定义在哪 */
export function VarInspector({
  project,
  ix,
  varKey,
  version,
  onClose,
  onSelect,
  onOpenFile,
  findings,
  onFix,
}: {
  project: ProjectView;
  ix: Index;
  varKey: string;
  version: number;
  onClose: () => void;
  onSelect: (id: string) => void;
  onOpenFile?: (file: string, line: number) => void;
  findings?: Finding[];
  onFix?: (f: Finding) => void;
}) {
  const isGlobal = varKey.startsWith("g:");
  const name = isGlobal ? varKey.slice(2) : varKey.slice(2).split("::").pop()!;
  const cls = isGlobal ? null : varKey.slice(2).split("::")[0];
  const g = isGlobal ? project.globals.find((x) => x.name === name) : undefined;
  const c = cls ? project.classes.find((x) => x.name === cls) : undefined;
  const ty = g?.ty ?? c?.fields.find((f) => f.name === name)?.ty ?? "";
  const users = project.functions.filter((f) => (isGlobal ? f.globals.includes(name) : f.class === cls && f.fields.includes(name)));
  const writers = users.filter((f) => f.writes.includes(name));
  const readers = users.filter((f) => !f.writes.includes(name));
  const row = (f: Fn) => (
    <div key={f.id} className="row" onClick={() => onSelect(f.id)}>
      <i className={`dot dot-${f.status}`} />
      <span className="fn-name">{shortName(f)}</span>
      <span className="dim small">{f.file.split("/").pop()}</span>
    </div>
  );
  const threadsOf = (f: Fn) => Object.entries(project.threadMap.groups).filter(([, ids]) => ids.includes(f.id)).map(([r]) => ix.byId.get(r)?.name).filter(Boolean);
  const threadSet = new Set(users.flatMap(threadsOf));
  return (
    <div className="inspector">
      <div className="ins-top">
        <button className="ins-close" onClick={onClose} title="关闭">
          ×
        </button>
        <div className="ins-class">{isGlobal ? "全局变量" : `${cls} 的成员`}</div>
        <div className="ins-name">{name}</div>
        <div className="ins-meta">
          <span className="mono dim">{ty}</span>
        </div>
        {threadSet.size > 1 && <div className="zcard-w">⚠ 被 {threadSet.size} 个线程使用（{[...threadSet].join("、")}），读写要注意加锁</div>}
        <FindingsSection findings={findings} onFix={onFix} onOpenFile={onOpenFile} />
        <div className="ins-grid">
          <div className="ins-links">
            <div className="ins-h">谁写它 {writers.length}</div>
            {writers.map(row)}
          </div>
          <div className="ins-links">
            <div className="ins-h">谁读它 {readers.length}</div>
            {readers.map(row)}
          </div>
        </div>
      </div>
      {g && <CodePane file={g.file} from={g.line} to={g.line} version={version} onOpen={onOpenFile} />}
      {!g && c && <CodePane file={c.file} from={c.line} to={c.line} version={version} onOpen={onOpenFile} />}
    </div>
  );
}
