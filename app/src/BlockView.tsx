// 函数逻辑大纲：像 Keil 的 Call Graph 一样缩进，判断 / 循环 / 调用一行一行往下读
import { useEffect, useState } from "react";
import { api, shortName, type Answer, type Block, type Fn } from "./api";
import QuestionBox from "./QuestionBox";
import { resolveName, type Index } from "./graph";
import NoteBox from "./NoteBox";
import { AI_FLOW_TOOLTIP, AiBadge } from "./SourceBadge";
import { IndirectSection, SuspectSection } from "./StaleHints";

interface Ctx {
  ix: Index;
  /** 当前正在画的函数（块标签按它的行号取） */
  fn: Fn;
  depth: number;
  onOpen: (id: string) => void;
  onOpenFile?: (rel: string, line: number) => void;
  onHover: (r: { file: string; from: number; to: number } | null) => void;
  version: number;
  /** 函数 ID → 审阅范围里改动的行（绝对行号） */
  changedLines?: (id: string) => [number, number][];
}

const LOG_RE = /^(printf|fprintf|perror|puts|std::cout|std::cerr|cout|cerr|LOG\w*|log\w*|spdlog::\w+|qDebug)\b/;
const WAIT_RE = /cond_wait|\.wait\(|wait_for\(|wait_until\(|xQueueReceive|OSSemPend|OSQPend|OSTaskSemPend|sem_wait|xSemaphoreTake/;

const label = (b: Block, c: Ctx) => c.fn.annotation?.blocks?.[String(b.line - c.fn.line)];

/** 一行：悬停时右侧源码高亮对应行 */
function Row({ b, c, tw, onTw, className, children }: { b: Block; c: Ctx; tw?: string; onTw?: () => void; className?: string; children: React.ReactNode }) {
  // 判断 / 循环只看它自己那一行，其余看整块
  const [from, to] = b.kind === "if" || b.kind === "loop" || b.kind === "switch" ? [b.line, b.line] : [b.line, b.endLine];
  const chg = (c.changedLines?.(c.fn.id) ?? []).some(([x, y]) => x <= to && from <= y);
  const indirectHere = (c.fn.indirect ?? []).filter((ic) => ic.line >= from && ic.line <= to);
  return (
    <div
      className={`ol-row ${className ?? ""} ${chg ? "chg" : ""}`}
      title={chg ? "这一处在当前高亮的提交 / 改动里被改过" : undefined}
      onMouseEnter={(e) => (e.stopPropagation(), c.onHover({ file: c.fn.file, from: b.line, to: b.endLine }))}
      onMouseLeave={() => c.onHover(null)}
    >
      <span className={`ol-tw ${onTw ? "btn" : ""}`} onClick={onTw}>
        {tw ?? "·"}
      </span>
      <div className="ol-main">
        {children}
        {indirectHere.length > 0 && (
          <button
            type="button"
            className="sh-ol-indirect"
            title={`这些调用目标无法静态确定，图上没有画出，请看代码：\n${indirectHere.map((ic) => `L${ic.line}: ${ic.text}`).join("\n")}`}
            onClick={(e) => (e.stopPropagation(), c.onOpenFile?.(c.fn.file, indirectHere[0].line))}
          >
            ⤳ 间接调用{indirectHere.length > 1 ? ` ${indirectHere.length}` : ""}
          </button>
        )}
      </div>
      <span className="ol-ln">{b.line}</span>
    </div>
  );
}

/** 一行里出现的项目内函数：点 ▸ 在下面就地展开，双击名字进入 */
function useCallees(b: Block, c: Ctx) {
  const fs = (b.calls ?? []).map((n) => resolveName(c.ix, n, c.fn.file)).filter((x): x is Fn => !!x && x.id !== c.fn.id);
  const spawns = (c.ix.out.get(c.fn.id) ?? [])
    .filter((e) => e.kind === "spawn")
    .map((e) => c.ix.byId.get(e.to)!)
    .filter((t) => t && new RegExp(`\\b${t.name.replace(/[<>@]/g, "")}\\b`).test(b.code) && !fs.includes(t));
  return [...fs.map((f) => ({ f, spawn: f.threadEntry && /pthread_create|thread|Task/.test(b.code) })), ...spawns.map((f) => ({ f, spawn: true }))];
}

function Callees({ list, c, open, setOpen }: { list: { f: Fn; spawn: boolean }[]; c: Ctx; open: string | null; setOpen: (id: string | null) => void }) {
  if (!list.length) return null;
  return (
    <span className="ol-calls">
      {list.map(({ f, spawn }) => (
        <span
          key={f.id}
          className={`ol-fn ${spawn ? "th" : ""} ${open === f.id ? "on" : ""}`}
          title="单击就地展开 · 双击进入"
          onClick={(e) => (e.stopPropagation(), setOpen(open === f.id ? null : f.id))}
          onDoubleClick={(e) => (e.stopPropagation(), c.onOpen(f.id))}
        >
          {spawn ? "⇉ " : open === f.id ? "▾ " : "▸ "}
          {shortName(f)}
        </span>
      ))}
    </span>
  );
}

function Expanded({ id, c, spawn }: { id: string | null; c: Ctx; spawn: boolean }) {
  const f = id ? c.ix.byId.get(id) : undefined;
  if (!f) return null;
  return (
    <div className="ol-kids ol-open">
      <div className="ol-open-h">
        {spawn ? "在新线程里运行 " : ""}
        <b>{shortName(f)}</b>
        {f.annotation && (
          <span className="src-ai-inline">
            {" "}—— <AiBadge />
            {f.annotation.summary}
          </span>
        )}
      </div>
      {c.depth < 4 ? <Blocks fn={f} c={{ ...c, fn: f, depth: c.depth + 1 }} /> : <div className="dim small">层级太深，双击函数名进入查看</div>}
    </div>
  );
}

function Leaf({ b, c }: { b: Block; c: Ctx }) {
  const [open, setOpen] = useState<string | null>(null);
  const l = label(b, c);
  const list = useCallees(b, c);
  if (!l && b.kind === "stmt" && (b.merged ?? 1) <= 1 && LOG_RE.test(b.code)) {
    return (
      <Row b={b} c={c} className="log">
        <span>打印日志</span>
      </Row>
    );
  }
  const callee = list.find((x) => x.f.annotation)?.f;
  const text = l ?? (b.kind === "call" && callee?.annotation ? callee.annotation.summary : undefined);
  const incoming = WAIT_RE.test(b.code) ? (c.ix.inc.get(c.fn.id) ?? []).filter((e) => e.kind === "flow") : [];
  const icon = b.kind === "return" ? "↩ 返回 " : b.kind === "jump" ? "↷ " : "";
  return (
    <>
      <Row b={b} c={c} className={`k-${b.kind}`}>
        {text ? (
          <span className="ol-text src-ai-text">
            <AiBadge />
            {icon}
            {text}
          </span>
        ) : (
          <code className="ol-code">
            {icon}
            {b.code}
            {(b.merged ?? 0) > 1 && <em> 等 {b.merged} 行</em>}
          </code>
        )}
        <Callees list={list} c={c} open={open} setOpen={setOpen} />
        {incoming.map((e) => (
          <span key={e.from} className="ol-wake" title={AI_FLOW_TOOLTIP}>
            <AiBadge /> ⇠ 由 {shortName(c.ix.byId.get(e.from)!)} 叫醒：{e.label}
          </span>
        ))}
      </Row>
      <Expanded id={open} c={c} spawn={!!list.find((x) => x.f.id === open)?.spawn} />
    </>
  );
}

function Cond({ b, c }: { b: Block; c: Ctx }) {
  const [fold, setFold] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const l = label(b, c);
  const list = useCallees(b, c);
  return (
    <>
      <Row b={b} c={c} tw={fold ? "▸" : "▾"} onTw={() => setFold((f) => !f)} className="k-if">
        <span className={`ol-k if ${l ? "src-ai-label" : ""}`}>
          {l && <AiBadge />}◆ {l ?? "如果"}
        </span>
        {!l && <code className="ol-code">{b.cond}</code>}
        <Callees list={list} c={c} open={open} setOpen={setOpen} />
      </Row>
      <Expanded id={open} c={c} spawn={false} />
      {!fold && (
        <div className="ol-kids">
          {b.branches?.map((br, i) => (
            <div key={i} className="ol-br">
              <div className="ol-br-k">{br.label.startsWith("否则如果") ? <>否则如果 <code>{br.label.slice(4)}</code></> : br.label}</div>
              <div className="ol-kids">{br.blocks.length ? <Seq bs={br.blocks} c={c} /> : <div className="ol-empty">（什么也不做）</div>}</div>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function Loop({ b, c }: { b: Block; c: Ctx }) {
  const [fold, setFold] = useState(false);
  const l = label(b, c);
  const forever = /^(1|true)$/.test((b.cond ?? "").trim()) || b.cond === ";;";
  return (
    <>
      <Row b={b} c={c} tw={fold ? "▸" : "▾"} onTw={() => setFold((f) => !f)} className="k-loop">
        <span className={`ol-k loop ${l ? "src-ai-label" : ""}`}>
          {l && <AiBadge />}⟳ {l ?? (forever ? "一直循环" : "循环")}
        </span>
        {!l && !forever && <code className="ol-code">{b.cond}</code>}
      </Row>
      {!fold && (
        <div className="ol-kids">
          <Seq bs={b.body ?? []} c={c} />
        </div>
      )}
    </>
  );
}

function Seq({ bs, c }: { bs: Block[]; c: Ctx }) {
  return (
    <>
      {bs.map((b, i) =>
        b.kind === "if" || b.kind === "switch" ? <Cond key={i} b={b} c={c} /> : b.kind === "loop" ? <Loop key={i} b={b} c={c} /> : <Leaf key={i} b={b} c={c} />,
      )}
    </>
  );
}

function Blocks({ fn, c }: { fn: Fn; c: Ctx }) {
  const [bs, setBs] = useState<Block[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    let cancel = false;
    setBs(null);
    api
      .blocks(fn.id)
      .then((x) => !cancel && setBs(x))
      .catch((e) => !cancel && setErr(String(e)));
    return () => {
      cancel = true;
    };
  }, [fn.id, fn.hash, c.version]);
  if (err) return <div className="error">{err}</div>;
  if (!bs) return <div className="dim small">解析中…</div>;
  return <Seq bs={bs} c={c} />;
}

interface Props {
  answer?: Answer;
  onAnswer: (answer: Answer | null) => void;
  onOpenFile?: (rel: string, line: number) => void;
  fn: Fn;
  ix: Index;
  version: number;
  note: string;
  onNote: (text: string) => void;
  onOpen: (id: string) => void;
  onHover: (r: { file: string; from: number; to: number } | null) => void;
  changedLines?: (id: string) => [number, number][];
}

export default function BlockView({ fn, ix, version, note, onNote, onOpen, onHover, changedLines, onOpenFile, answer, onAnswer }: Props) {
  const a = fn.annotation;
  const c: Ctx = { ix, fn, depth: 0, onOpen, onOpenFile, onHover, version, changedLines };
  const starters = (ix.inc.get(fn.id) ?? []).filter((e) => e.kind === "spawn" || e.kind === "flow");
  const callers = (ix.inc.get(fn.id) ?? []).filter((e) => e.kind === "call");
  const [stepsOpen, setStepsOpen] = useState(false);
  return (
    <div className="oview">
      <div className="ohead">
        <div className="ohead-m">
          {onOpenFile && <button className="ed-source" onClick={() => onOpenFile(fn.file, fn.line)}>打开源码</button>}
          {fn.file}:{fn.line}
          {fn.threadEntry && <span className="ptag">线程入口</span>}
          {fn.status === "stale" && <span className="ptag red">代码已变 · 说明待重读</span>}
        </div>
        <h2>{shortName(fn)}</h2>
        {a ? (
          <p className="osum src-ai-block">
            <AiBadge />
            {a.summary}
          </p>
        ) : (
          <p className="osum dim">尚无白话说明（在 harness 里运行 vibec stale 让 AI 补）</p>
        )}
        {a && a.steps.length > 0 && (
          <div className="osteps">
            <button className="btn-text" onClick={() => setStepsOpen((o) => !o)}>
              {stepsOpen ? "▾" : "▸"} 白话步骤（{a.steps.length}） <AiBadge />
            </button>
            {stepsOpen && (
              <ol className="src-ai-block">
                {a.steps.map((s, i) => (
                  <li key={i}>{s}</li>
                ))}
              </ol>
            )}
          </div>
        )}
        <SuspectSection fn={fn} />
        {a?.note ? <div className="src-ai-block"><QuestionBox fn={fn} answer={answer} onAnswer={onAnswer} /></div> : <QuestionBox fn={fn} answer={answer} onAnswer={onAnswer} />}
        <NoteBox value={note} onSave={onNote} />
        <div className="octx">
          {starters.map((e) => (
            <span key={e.kind + e.from} className={`octx-i k-${e.kind}`} title={e.kind === "flow" ? AI_FLOW_TOOLTIP : undefined} onClick={() => onOpen(e.from)}>
              {e.kind === "flow" && <><AiBadge /> </>}
              {e.kind === "spawn" ? "⇉ 由 " : "⇠ "}
              <b>{shortName(ix.byId.get(e.from)!)}</b>
              {e.kind === "spawn" ? " 启动为线程" : `：${e.label}`}
            </span>
          ))}
          {callers.length > 0 && (
            <span className="octx-i">
              被调用：
              {callers.slice(0, 6).map((e) => (
                <b key={e.from} className="link" onClick={() => onOpen(e.from)}>
                  {shortName(ix.byId.get(e.from)!)}
                </b>
              ))}
            </span>
          )}
        </div>
        <IndirectSection
          fn={fn}
          onJump={onOpenFile ? (line) => onOpenFile(fn.file, line) : (line) => onHover({ file: fn.file, from: line, to: line })}
          onHover={(line) => onHover(line ? { file: fn.file, from: line, to: line } : null)}
        />
      </div>
      <div className="obody">
        <Blocks fn={fn} c={c} />
        <div className="oend">函数结束</div>
      </div>
    </div>
  );
}
