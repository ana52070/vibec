import type { Answer, Fn } from "./api";

/** 与 store::Answer::status 保持一致。 */
export function answerStatus(fn: Fn, answer: Answer) {
  if (answer.ignored) return "已忽略";
  if (fn.hash !== answer.hash || (fn.annotation?.note ?? "") !== answer.question) return "已处理";
  return "待 AI 处理";
}

export function pendingAnswers(functions: Fn[], answers: Record<string, Answer>) {
  return functions.flatMap(fn => {
    const answer = answers[fn.id];
    return answer && answerStatus(fn, answer) === "待 AI 处理" ? [{ fn, answer }] : [];
  });
}

export type PendingAnswer = ReturnType<typeof pendingAnswers>[number];

export function answersPrompt(pending: PendingAnswer[]) {
  if (!pending.length) return "";
  return "\n\n用户已经回答了以下问题，请按回答处理（需要改代码就改，处理后更新该函数的说明，去掉已解决的 note），完成后再运行 vibec answers 确认：\n" +
    pending.map(({ fn, answer }, i) => `${i + 1}. 函数 ${fn.qual}（${fn.file}:${fn.line}）\n   问题：${answer.question}\n   回答：${answer.choice}`).join("\n");
}
