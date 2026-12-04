import { useEffect, useState } from "react";
import { api, shortName, type Block, type Fn } from "./api";
import { resolveName, type Index } from "./zones";

interface Ctx {
  ix: Index;
  /** 当前正在画的函数（标签按它的行号取） */
  fn: Fn;
  depth: number;
  onOpen: (id: string) => void;
  onHover: (r: { file: string; from: number; to: number } | null) => void;
  version: number;
}

const LOG_RE = /^(printf|fprintf|perror|puts|std::cout|std::cerr|cout|cerr|LOG\w*|log\w*|spdlog::\w+|qDebug)\b/;

const WAIT_RE = /cond_wait|\.wait\(|wait_for\(|wait_until\(|xQueueReceive|OSSemPend|OSQPend|OSTaskSemPend|sem_wait|xSemaphoreTake/;

function label(b: Block, c: Ctx): string | undefined {
  return c.fn.annotation?.blocks?.[String(b.line - c.fn.line)];
}

function Hover({ b, c, children, className }: { b: Block; c: Ctx; children: React.ReactNode; className?: string }) {
  return (
    <div className={className} onMouseEnter={(e) => (e.stopPropagation(), c.onHover({ file: c.fn.file, from: b.line, to: b.endLine }))} onMouseLeave={() => c.onHover(null)}>
      {children}
    </div>
  );
}

/** 调用芯片：项目内函数可就地展开、双击进入 */
function CallChip({ f, c, spawn }: { f: Fn; c: Ctx; spawn?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <span
        className={`bchip ${spawn ? "th" : ""} ${open ? "on" : ""}`}
        title="单击就地展开 · 双击进入这个函数"
        onClick={(e) => (e.stopPropagation(), setOpen((o) => !o))}
        onDoubleClick={(e) => (e.stopPropagation(), c.onOpen(f.id))}
      >
        {spawn ? "⇉ " : open ? "▾ " : "▸ "}
        {shortName(f)}
      </span>
      {open && (
        <div className="bopen" onClick={(e) => e.stopPropagation()}>
          <div className="bopen-h">
            {spawn ? "在新线程里运行" : "展开"} {shortName(f)}
            {f.annotation && <span> —— {f.annotation.summary}</span>}
          </div>
          {c.depth < 4 ? <Blocks fn={f} c={{ ...c, fn: f, depth: c.depth + 1 }} /> : <div className="dim small">层级太深，双击进入查看</div>}
        </div>
      )}
    </>
  );
}

function Chips({ b, c }: { b: Block; c: Ctx }) {
  const fs = (b.calls ?? []).map((n) => resolveName(c.ix, n, c.fn.file)).filter((x): x is Fn => !!x && x.id !== c.fn.id);
  // 这一块里以函数名形式传给 pthread_create 等的线程入口
  const spawns = (c.ix.out.get(c.fn.id) ?? [])
    .filter((e) => e.kind === "spawn")
    .map((e) => c.ix.byId.get(e.to)!)
    .filter((t) => t && new RegExp(`\\b${t.name.replace(/[<>@]/g, "")}\\b`).test(b.code) && !fs.includes(t));
  if (!fs.length && !spawns.length) return null;
  return (
    <div className="bchips">
      {fs.map((f) => (
        <CallChip key={f.id} f={f} c={c} spawn={f.threadEntry && /pthread_create|thread|Task/.test(b.code)} />
      ))}
      {spawns.map((f) => (
        <CallChip key={f.id} f={f} c={c} spawn />
      ))}
    </div>
  );
}

function Leaf({ b, c }: { b: Block; c: Ctx }) {
  const l = label(b, c);
  // 只是打印日志：压成一条细线
  if (!l && b.kind === "stmt" && (b.merged ?? 1) <= 1 && LOG_RE.test(b.code)) {
    return (
      <Hover b={b} c={c} className="blog">
        <span>打印日志</span>
        <code>{b.code.replace(/^\w+(::\w+)?\s*\(?/, "").slice(0, 60)}</code>
      </Hover>
    );
  }
  const callee = (b.calls ?? []).map((n) => resolveName(c.ix, n, c.fn.file)).find((f) => f?.annotation);
  const text = l ?? (b.kind === "call" && callee?.annotation ? callee.annotation.summary : undefined);
  const waits = WAIT_RE.test(b.code);
  const incoming = waits ? (c.ix.inc.get(c.fn.id) ?? []).filter((e) => e.kind === "flow") : [];
  const icon = b.kind === "return" ? "↩ " : b.kind === "jump" ? "↷ " : "";
  return (
    <Hover b={b} c={c} className={`bblk k-${b.kind} ${text ? "" : "raw"}`}>
      <div className="bbar" />
      <div className="bbody">
        <div className="bmain">
          {text ? (
            <span className="btext">{icon}{text}</span>
          ) : (
            <span className="bcode">
              {icon}
              {b.code}
              {(b.merged ?? 0) > 1 && <em> 等 {b.merged} 行</em>}
            </span>
          )}
          <span className="bln">L{b.line}</span>
        </div>
        {text && <div className="bcode small">{b.code}</div>}
        <Chips b={b} c={c} />
        {incoming.map((e) => (
          <div key={e.from} className="bhand">
            ⇠ 由 <b>{shortName(c.ix.byId.get(e.from)!)}</b> 叫醒 / 送来：{e.label}
          </div>
        ))}
      </div>
    </Hover>
  );
}

function Cond({ b, c }: { b: Block; c: Ctx }) {
  const l = label(b, c);
  const callee = (b.calls ?? []).map((n) => resolveName(c.ix, n, c.fn.file)).find((f) => f?.annotation);
  return (
    <Hover b={b} c={c} className="bcond">
      <div className="bcond-q">
        <span>
          <i>◆</i> {l ?? b.cond}
          {l && <code> {b.cond}</code>}
        </span>
        <span className="bln">L{b.line}</span>
      </div>
      {!l && callee?.annotation && <div className="bcond-hint">{shortName(callee)}：{callee.annotation.summary}</div>}
      <Chips b={b} c={c} />
      {b.branches?.map((br, i) => (
        <div key={i} className="bbr">
          <div className="bbr-k">{br.label.startsWith("否则如果") ? <>否则如果<code>{br.label.slice(4)}</code></> : br.label}</div>
          <div className="bbr-v">{br.blocks.length ? <Seq bs={br.blocks} c={c} /> : <div className="dim small">（空）</div>}</div>
        </div>
      ))}
    </Hover>
  );
}

function Loop({ b, c }: { b: Block; c: Ctx }) {
  const l = label(b, c);
  const forever = /^(1|true)$/.test((b.cond ?? "").trim()) || b.cond === ";;";
  return (
    <Hover b={b} c={c} className="bloop">
      <div className="bloop-q">
        <span>⟳ {l ?? (forever ? "一直循环" : `循环：${b.cond}`)}</span>
        <span className="bln">L{b.line}</span>
      </div>
      <div className="bloop-in">
        <Seq bs={b.body ?? []} c={c} />
      </div>
    </Hover>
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
  fn: Fn;
  ix: Index;
  version: number;
  onOpen: (id: string) => void;
  onHover: (r: { file: string; from: number; to: number } | null) => void;
}

export default function BlockView({ fn, ix, version, onOpen, onHover }: Props) {
  const a = fn.annotation;
  const c: Ctx = { ix, fn, depth: 0, onOpen, onHover, version };
  const starters = (ix.inc.get(fn.id) ?? []).filter((e) => e.kind === "spawn" || e.kind === "flow");
  const callers = (ix.inc.get(fn.id) ?? []).filter((e) => e.kind === "call");
  const [stepsOpen, setStepsOpen] = useState(false);
  return (
    <div className="bview">
      <div className="bhead">
        <div className="bhead-m">
          {fn.file}:{fn.line}
          {fn.threadEntry && <span className="ztag">线程入口</span>}
          {fn.status === "stale" && <span className="ztag red">代码已变 · 说明待重读</span>}
        </div>
        <h2>{shortName(fn)}</h2>
        {a ? <p className="bsum">{a.summary}</p> : <p className="bsum dim">尚无白话说明（在 harness 里运行 vibec stale 让 AI 补）</p>}
        {a && a.steps.length > 0 && (
          <div className="bsteps">
            <button className="btn-text" onClick={() => setStepsOpen((o) => !o)}>
              {stepsOpen ? "▾" : "▸"} 白话步骤（{a.steps.length}）
            </button>
            {stepsOpen && (
              <ol>
                {a.steps.map((s, i) => (
                  <li key={i}>{s}</li>
                ))}
              </ol>
            )}
          </div>
        )}
        {a?.note && <div className="zcard-w">⚠ {a.note}</div>}
        <div className="bctx">
          {starters.map((e) => (
            <span key={e.kind + e.from} className={`bctx-i k-${e.kind}`} onClick={() => onOpen(e.from)}>
              {e.kind === "spawn" ? "⇉ 由 " : "⇠ "}
              <b>{shortName(ix.byId.get(e.from)!)}</b>
              {e.kind === "spawn" ? " 启动为线程" : `：${e.label}`}
            </span>
          ))}
          {callers.length > 0 && (
            <span className="bctx-i">
              被调用：
              {callers.slice(0, 6).map((e) => (
                <b key={e.from} className="link" onClick={() => onOpen(e.from)}>
                  {shortName(ix.byId.get(e.from)!)}
                </b>
              ))}
            </span>
          )}
        </div>
      </div>
      <div className="bflow">
        <Blocks fn={fn} c={c} />
        <div className="bend">函数结束</div>
      </div>
    </div>
  );
}
