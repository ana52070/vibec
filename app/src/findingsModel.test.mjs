import { test } from "node:test";
import assert from "node:assert/strict";
import {
  buildFixRequestText,
  findingCounts,
  findingsForFunction,
  findingsForVar,
  groupFindingsBySeverity,
  highestSeverity,
  varConflictInfo,
} from "./findingsModel.ts";

const sample = [
  { rule: "freertos/small-task-stack", severity: "info", function: "User/main.c#main", file: "User/main.c", line: 28, message: "栈深度过小", related: ["User/main.c#t1"] },
  { rule: "freertos/missing-volatile", severity: "warn", file: "User/main.c", line: 12, message: "缺少 volatile", related: ["g_flag", "User/main.c#USART1_IRQHandler", "User/main.c#t1"] },
  { rule: "freertos/isr-non-isr-api", severity: "error", function: "User/main.c#USART1_IRQHandler", file: "User/main.c", line: 42, message: "中断调用 xQueueSend" },
  { rule: "freertos/isr-shared-var-race", severity: "warn", function: "User/main.c#t1", file: "User/main.c", line: 50, message: "中断竞争 g_flag", related: ["g_flag", "User/main.c#USART1_IRQHandler"] },
];

test("严重度统计、分组与最高等级排序", () => {
  assert.deepEqual(findingCounts(sample), { total: 4, error: 1, warn: 2, info: 1 });
  assert.equal(highestSeverity(sample), "error");
  assert.equal(highestSeverity([]), null);
  const groups = groupFindingsBySeverity(sample);
  assert.deepEqual(groups.map((g) => g.severity), ["error", "warn", "info"]);
  assert.equal(groups[1].items.length, 2);
});

test("按函数与按共享变量匹配检查结果", () => {
  const fnHits = findingsForFunction(sample, "User/main.c#USART1_IRQHandler");
  assert.equal(fnHits.length, 1);
  assert.equal(fnHits[0].rule, "freertos/isr-non-isr-api");

  const varHits = findingsForVar(sample, "g:g_flag");
  assert.equal(varHits.length, 2);
  assert.equal(findingsForVar(sample, "g:g_other").length, 0);
});

test("共享变量矩阵冲突标红识别和 AI 修复文案生成", () => {
  const row = { key: "g:g_flag", name: "g_flag", ty: "uint8_t", cells: ["w", "r", ""] };
  const lanes = [{ members: ["User/main.c#t1"] }, { members: ["User/main.c#t2"] }, { members: ["User/main.c#t3"] }];
  const info = varConflictInfo(row, sample, lanes);
  assert.equal(info.conflict, true);
  assert.ok(info.rowTitle.includes("缺少 volatile"));
  assert.ok(info.cellTitles[0]?.includes("中断竞争"));
  assert.ok(info.cellTitles[1]?.includes("缺少 volatile"));
  assert.equal(info.cellTitles[2], undefined);

  const cleanInfo = varConflictInfo({ key: "g:g_safe", name: "g_safe", ty: "volatile int", cells: ["w", "r"] }, sample, lanes);
  assert.equal(cleanInfo.conflict, false);

  const fixText = buildFixRequestText(sample[2]);
  assert.ok(fixText.includes("freertos/isr-non-isr-api"));
  assert.ok(fixText.includes("User/main.c:42"));
  assert.ok(fixText.includes("中断调用 xQueueSend"));
});
