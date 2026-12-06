import { shortName, type Answer, type Finding, type Fn, type GEdge, type OwnershipEntry, type ProjectView, type SetOwnershipInput } from "./api";
import { FindingsSection } from "./Findings";
import { OwnershipSection } from "./Ownership";
import QuestionBox from "./QuestionBox";
import CodePane from "./CodePane";
import type { Index } from "./graph";
import NoteBox from "./NoteBox";
import type { Request } from './requests';
import { AI_DISCLAIMER, AiBadge, AiReviewList, InspectorFactMeta } from "./SourceBadge";
import { IndirectSection, SuspectSection } from "./StaleHints";

interface Props {
  findings?: Finding[];
  onFix?: (f: Finding) => void;
  specRequest?: Request;
  onEditSpec?: () => void;
  answer?: Answer;
  onAnswer: (answer: Answer | null) => void;
  onOpenFile?: (rel: string, line: number) => void;
  onClose: () => void;
  fn: Fn;
  ix: Index;
  version: number;
  onSelect: (id: string) => void;
  onFocus: (id: string) => void;
  note: string;
  onNote: (text: string) => void;
  ownership?: OwnershipEntry;
  onOwnership?: (input: SetOwnershipInput) => Promise<void>;
}

const STATUS = {
  fresh: ["说明最新", "st-fresh"],
  stale: ["代码已变 · 说明待更新", "st-stale"],
  missing: ["尚无白话说明", "st-missing"],
} as const;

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

export default function Inspector({ onClose, fn, ix, version, onSelect, onFocus, note, onNote, onOpenFile, answer, onAnswer, specRequest, onEditSpec, findings, onFix, ownership, onOwnership }: Props) {
  const a = fn.annotation;
  const [label, cls] = STATUS[fn.status];
  const copy = (s: string) => navigator.clipboard.writeText(s);
  const inc = ix.inc.get(fn.id) ?? [];
  const out = ix.out.get(fn.id) ?? [];
  const factInc = inc.filter((e) => e.kind !== "flow");
  const factOut = out.filter((e) => e.kind !== "flow");
  const aiInc = inc.filter((e) => e.kind === "flow");
  const aiOut = out.filter((e) => e.kind === "flow");
  return (
    <div className="inspector">
      <div className="ins-top">
        <button className="ins-close" onClick={onClose} title="关闭">×</button>
        <div className="ins-class">{fn.class ?? fn.module}</div>
        <div className="ins-name">{shortName(fn)}</div>
        <div className="ins-meta">
          <span className={`badge ${cls}`}>{label}</span>
          <span className="mono dim">
            {fn.file}:{fn.line}-{fn.endLine}
          </span>
        </div>
        <div className="ins-actions">
          {onEditSpec && <button onClick={onEditSpec}>改说明</button>}
          {onOpenFile && <button onClick={() => onOpenFile(fn.file, fn.line)}>在编辑器中打开</button>}
          <button onClick={() => onFocus(fn.id)}>看逻辑</button>
          <button onClick={() => copy(fn.id)} title="复制函数 ID，可在 harness 里用 vibec show <ID>">
            复制 ID
          </button>
        </div>
        {onOwnership && <OwnershipSection fn={fn} entry={ownership} onSave={onOwnership} />}
        <section className="ins-sec ins-sec-fact" aria-label="代码事实">
          <div className="ins-sec-h">代码事实</div>
          <InspectorFactMeta fn={fn} ix={ix} onSelect={onSelect} />
          {(factInc.length > 0 || factOut.length > 0) && (
            <div className="ins-grid">
              <Links title="谁调用它" edges={factInc} pick={(e) => e.from} ix={ix} onSelect={onSelect} />
              <Links title="它调用谁" edges={factOut} pick={(e) => e.to} ix={ix} onSelect={onSelect} />
            </div>
          )}
          <IndirectSection fn={fn} onJump={onOpenFile ? (line) => onOpenFile(fn.file, line) : undefined} />
          <FindingsSection findings={findings} onFix={onFix} onOpenFile={onOpenFile} />
        </section>
        <section className="ins-sec ins-sec-ai" aria-label="AI 的解读">
          <div className="ins-sec-h">
            AI 的解读 <AiBadge />
          </div>
          <div className="ins-ai-disclaimer">{AI_DISCLAIMER}</div>
          {a ? (
            <div className="ins-ann src-ai-block">
              <div className="card-summary">{a.summary}</div>
              {a.steps.length > 0 && (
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
            </div>
          )}
          <SuspectSection fn={fn} />
          {specRequest?.new && <div className="request-spec-compare"><span className="request-tag">规格已改</span><div className="request-old">原说明：{specRequest.old?.summary}<ol>{specRequest.old?.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></div><div>新规格：{specRequest.new.summary}<ol>{specRequest.new.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></div></div>}
          {a?.note ? <div className="src-ai-block"><QuestionBox fn={fn} answer={answer} onAnswer={onAnswer} /></div> : <QuestionBox fn={fn} answer={answer} onAnswer={onAnswer} />}
          {(aiInc.length > 0 || aiOut.length > 0) && (
            <div className="ins-grid">
              <Links title="AI 登记的流入" edges={aiInc} pick={(e) => e.from} ix={ix} onSelect={onSelect} />
              <Links title="AI 登记的流出" edges={aiOut} pick={(e) => e.to} ix={ix} onSelect={onSelect} />
            </div>
          )}
        </section>
        <NoteBox value={note} onSave={onNote} />
      </div>
      <CodePane file={fn.file} from={fn.line} to={fn.endLine} version={version} onOpen={onOpenFile} />
    </div>
  );
}

/** 共享变量胶囊：谁写、谁读、定义在哪 */
export function VarInspector({ project, ix, varKey, version, onClose, onSelect, onOpenFile, findings, onFix }: { project: ProjectView; ix: Index; varKey: string; version: number; onClose: () => void; onSelect: (id: string) => void; onOpenFile?: (file: string, line: number) => void; findings?: Finding[]; onFix?: (f: Finding) => void }) {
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
        <button className="ins-close" onClick={onClose} title="关闭">×</button>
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
