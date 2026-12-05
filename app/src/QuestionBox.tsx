import { useEffect, useState } from "react";
import type { Answer, Fn } from "./api";
import { answerStatus } from "./answers";

interface Props {
  fn: Fn;
  answer?: Answer;
  onAnswer: (answer: Answer | null) => void;
}

export default function QuestionBox({ fn, answer, onAnswer }: Props) {
  const [editing, setEditing] = useState(false);
  const [other, setOther] = useState(false);
  const [text, setText] = useState("");
  const note = fn.annotation?.note ?? "";
  useEffect(() => { setEditing(false); setOther(false); setText(""); }, [fn.id, fn.hash, note, answer]);
  if (!note && !answer) return null;
  const submit = (choice: string, custom = false, ignored = false) => {
    if (!ignored && !choice.trim()) return;
    onAnswer({ hash: fn.hash, question: note, choice: choice.trim(), custom, ignored, at: Math.floor(Date.now() / 1000) });
    setEditing(false); setOther(false); setText("");
  };
  const choices = fn.annotation?.choices?.length ? fn.annotation.choices : ["是有意的，保持现状", "是问题，请修复"];
  return (
    <div className="qb-box" aria-label="提醒与回答">
      {note && <div className="qb-question">⚠ {note}</div>}
      {answer && <div className="qb-result">
        <span>你的回答：{answer.ignored ? "忽略" : answer.choice} · {answerStatus(fn, answer)}</span>
        {note && <button onClick={() => { setEditing(true); setOther(answer.custom); setText(answer.custom ? answer.choice : ""); }}>修改</button>}
        <button onClick={() => onAnswer(null)}>撤销</button>
      </div>}
      {note && (!answer || editing) && <>
        <div className="qb-options">
          {choices.map((choice, i) => <button key={i} onClick={() => submit(choice)}>{choice}</button>)}
          <button aria-expanded={other} onClick={() => setOther(v => !v)}>其他…</button>
          <button onClick={() => submit("", false, true)}>忽略</button>
          {editing && <button onClick={() => setEditing(false)}>取消</button>}
        </div>
        {other && <form className="qb-custom" onSubmit={e => { e.preventDefault(); submit(text, true); }}>
          <input autoFocus aria-label="自定义回答" placeholder="输入你的回答" value={text} onChange={e => setText(e.target.value)} />
          <button type="submit" disabled={!text.trim()}>提交</button>
        </form>}
      </>}
    </div>
  );
}
