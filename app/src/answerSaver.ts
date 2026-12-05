import type { Answer } from "./api";

/** 顺序保存完整快照，避免旧请求覆盖后来的修改或撤销。 */
export function createAnswerSaver(save: (answers: Record<string, Answer>) => Promise<void>) {
  let previous = Promise.resolve();
  return (answers: Record<string, Answer>) => {
    const next = previous.catch(() => {}).then(() => save(answers));
    previous = next;
    return next;
  };
}
