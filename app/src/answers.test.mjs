import { test } from "node:test";
import assert from "node:assert/strict";
import { answerStatus, pendingAnswers, answersPrompt } from "./answers.ts";

const fn = { id: "src/uart.c#Serial3_Init", qual: "Serial3_Init", file: "src/uart.c", line: 120, hash: "h", annotation: { note: "分组 3 是否有意？" } };
const answer = { hash: "h", question: "分组 3 是否有意？", choice: "改成分组 2", custom: true, ignored: false, at: 1 };

test("回答状态与 Rust 的优先级一致，处理后的问题不进入提示词", () => {
  assert.equal(answerStatus(fn, answer), "待 AI 处理");
  assert.equal(answerStatus({ ...fn, hash: "new" }, answer), "已处理");
  assert.equal(answerStatus({ ...fn, annotation: null }, answer), "已处理");
  assert.equal(answerStatus({ ...fn, annotation: { note: "新问题" } }, answer), "已处理");
  assert.equal(answerStatus({ ...fn, hash: "new" }, { ...answer, ignored: true }), "已忽略");
  assert.deepEqual(pendingAnswers([fn], { [fn.id]: { ...answer, ignored: true } }), []);
  assert.deepEqual(pendingAnswers([{ ...fn, hash: "new" }], { [fn.id]: answer }), []);
  assert.deepEqual(pendingAnswers([], { [fn.id]: answer }), []);
});

test("提示词包含函数、位置、问题原文和自定义回答", () => {
  const prompt = answersPrompt(pendingAnswers([fn], { [fn.id]: answer }));
  assert.match(prompt, /Serial3_Init（src\/uart.c:120）/);
  assert.match(prompt, /问题：分组 3 是否有意？/);
  assert.match(prompt, /回答：改成分组 2/);
  assert.equal(answersPrompt([]), "");
});
