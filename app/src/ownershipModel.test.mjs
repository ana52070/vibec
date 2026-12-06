import { test } from "node:test";
import assert from "node:assert/strict";
import {
  buildVerifyRequestSeed,
  classifyEntry,
  effectiveLevel,
  isEntryStale,
  summarizeOwnership,
} from "./ownershipModel.ts";

function makeFn(overrides = {}) {
  return {
    library: false,
    id: "src/main.c#helper",
    name: "helper",
    qual: "helper",
    class: null,
    file: "src/main.c",
    module: "src",
    line: 10,
    endLine: 19,
    signature: "void helper(void)",
    hash: "h1",
    isLoop: false,
    threadEntry: false,
    fields: [],
    globals: [],
    writes: [],
    status: "fresh",
    annotation: null,
    ...overrides,
  };
}

test("哈希绑定失效判定与有效等级计算", () => {
  const entry = { fnId: "a#f", level: 3, hash: "h1", note: "实机通过", at: 1000 };
  assert.equal(isEntryStale(entry, "h1"), false);
  assert.equal(effectiveLevel(entry, "h1"), 3);
  assert.equal(isEntryStale(entry, "h2"), true);
  assert.equal(effectiveLevel(entry, "h2"), 0);
  assert.equal(isEntryStale({ fnId: "a#f", level: 0, hash: "h1", at: 1000 }, "h2"), false);
});

test("加权负责度、入口覆盖统计与库函数过滤", () => {
  const mainFn = makeFn({ id: "User/main.c#main", name: "main", qual: "main", hash: "h-main" });
  const taskFn = makeFn({ id: "User/main.c#led_task", name: "led_task", qual: "led_task", threadEntry: true, isLoop: true, hash: "h-led" });
  const isrFn = makeFn({ id: "Hardware/usart.c#USART1_IRQHandler", name: "USART1_IRQHandler", qual: "USART1_IRQHandler", threadEntry: true, globals: ["rxQueue"], writes: ["rxQueue"], hash: "h-isr" });
  const normalFn = makeFn({ id: "Hardware/key.c#Key_Scan", name: "Key_Scan", qual: "Key_Scan", hash: "h-key" });
  const libFn = makeFn({ library: true, id: "Library/gpio.c#GPIO_Init", name: "GPIO_Init", qual: "GPIO_Init", hash: "h-lib" });

  const project = {
    functions: [mainFn, taskFn, isrFn, normalFn, libFn],
    globals: [{ name: "rxQueue", ty: "QueueHandle_t", file: "User/main.c", line: 12, isConst: false }],
    classes: [],
  };

  const entries = {
    [mainFn.id]: { fnId: mainFn.id, level: 3, hash: "h-main", note: "上电运行通过", at: 100 },
    [taskFn.id]: { fnId: taskFn.id, level: 2, hash: "h-led", at: 110 },
    [isrFn.id]: { fnId: isrFn.id, level: 1, hash: "old-hash", at: 90 }, // 已失效，不计入分数
    [libFn.id]: { fnId: libFn.id, level: 3, hash: "h-lib", note: "ignored", at: 120 },
  };

  const summary = summarizeOwnership(project, entries);
  assert.equal(summary.total, 4);
  assert.deepEqual(summary.counts, { verified: 1, reviewed: 1, understood: 0, stale: 1, unconfirmed: 1 });
  // (1 + 2/3 + 0 + 0) / 4 = 1.6667 / 4 = 41.66% -> 42%
  assert.equal(summary.score, 42);
  assert.equal(summary.threadEntries.total, 2);
  assert.equal(summary.threadEntries.verified, 1);
  assert.equal(summary.threadEntries.reviewed, 1);
  assert.equal(summary.interruptEntries.total, 1);
  assert.equal(summary.interruptEntries.stale, 1);
  assert.equal(summary.staleItems.length, 1);
  assert.equal(summary.staleItems[0].fn.id, isrFn.id);
  assert.equal(summary.highRiskUnconfirmed.length, 1);
  assert.equal(summary.highRiskUnconfirmed[0].fn.id, normalFn.id);
});

test("空工程负责度为 0", () => {
  const summary = summarizeOwnership({ functions: [], globals: [], classes: [] }, {});
  assert.equal(summary.total, 0);
  assert.equal(summary.score, 0);
});

test("高风险未确认函数按 中断 > 线程 > 写共享变量 > 常驻循环 排序", () => {
  const normalShort = makeFn({ id: "src/a.c#shortFn", name: "shortFn", line: 1, endLine: 5 });
  const sharedWriter = makeFn({ id: "src/b.c#writeShared", name: "writeShared", globals: ["g_temp"], writes: ["g_temp"], line: 1, endLine: 5 });
  const loopSharedWriter = makeFn({ id: "src/b.c#loopShared", name: "loopShared", globals: ["g_temp"], writes: ["g_temp"], isLoop: true, line: 1, endLine: 5 });
  const threadEntry = makeFn({ id: "src/c.c#worker_task", name: "worker_task", threadEntry: true, line: 1, endLine: 5 });
  const isrEntry = makeFn({ id: "src/d.c#SysTick_Handler", name: "SysTick_Handler", threadEntry: true, line: 1, endLine: 5 });

  const project = {
    functions: [normalShort, sharedWriter, loopSharedWriter, threadEntry, isrEntry],
    globals: [{ name: "g_temp", ty: "volatile int", file: "src/b.c", line: 1, isConst: false }],
    classes: [],
  };

  const summary = summarizeOwnership(project, {});
  assert.deepEqual(
    summary.highRiskUnconfirmed.map((x) => x.fn.id),
    [isrEntry.id, threadEntry.id, loopSharedWriter.id, sharedWriter.id, normalShort.id],
  );
  assert.ok(summary.highRiskUnconfirmed[0].reasons.includes("中断入口"));
  assert.ok(summary.highRiskUnconfirmed[2].reasons.some((r) => r.includes("写共享变量")));
  assert.ok(summary.highRiskUnconfirmed[2].reasons.includes("常驻循环"));
});

test("入口分类规则支持按语言可插拔扩展", () => {
  const rustMain = makeFn({ name: "tokio_worker", threadEntry: false, class: null });
  assert.equal(classifyEntry(rustMain), "normal");
  const customRule = (fn) => (fn.name.startsWith("tokio_") ? "thread" : null);
  assert.equal(classifyEntry(rustMain, [customRule]), "thread");
});

test("构建变更单种子提示词不包含直接改等级指令", () => {
  const seed = buildVerifyRequestSeed([makeFn({ id: "User/main.c#sensor_task", qual: "sensor_task", file: "User/main.c", line: 64 })]);
  assert.equal(seed.kind, "question");
  assert.equal(seed.target, "User/main.c#sensor_task");
  assert.match(seed.text, /不要直接修改负责等级/);
  assert.match(seed.text, /User\/main\.c:64/);
});
