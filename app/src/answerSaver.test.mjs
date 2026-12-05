import { test } from "node:test";
import assert from "node:assert/strict";
import { createAnswerSaver } from "./answerSaver.ts";

test("回答与撤销按顺序落盘，旧回答不会覆盖撤销", async () => {
  let release;
  let disk;
  const calls = [];
  const first = new Promise(resolve => { release = resolve; });
  const save = createAnswerSaver(async value => {
    calls.push(value);
    if (calls.length === 1) await first;
    disk = value;
  });
  const answered = { f: { choice: "保持" } };
  const p1 = save(answered);
  const p2 = save({});
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(calls.length, 1);
  release();
  await Promise.all([p1, p2]);
  assert.deepEqual(calls, [answered, {}]);
  assert.deepEqual(disk, {});
});

test("保存失败会返回错误，后续保存仍可继续", async () => {
  let n = 0;
  const save = createAnswerSaver(async () => { if (++n === 1) throw new Error("写入失败"); });
  await assert.rejects(save({}), /写入失败/);
  await save({});
  assert.equal(n, 2);
});
