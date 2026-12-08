// 使用现有 Vite 工具链执行纯匹配逻辑，避免引入测试依赖。
const assert = require("node:assert/strict");
const vm = require("node:vm");
const path = require("node:path");
async function load(name) {
  const { rolldown } = await import("rolldown");
  const file = path.join(__dirname, "../src", name);
  const bundle = await rolldown({ input: file, external: ["react", "react/jsx-runtime", "./api"], plugins: [{ name: "测试上下文入口", transform(code, id) { if (name === "QuickOpen.tsx" && id.replaceAll("\\", "/") === file.replaceAll("\\", "/")) return code + '\nexport { ComposerProvider } from "./composer/ComposerContext";\n'; } }] });
  const { output } = await bundle.generate({ format: "cjs" });
  await bundle.close();
  const module = { exports: {} };
  vm.runInNewContext(output[0].code, { module, exports: module.exports, require: id => id === "./api" ? ({ shortName: f => f.name.startsWith("<") ? f.name.slice(1, -1) : f.name + "()" }) : require(id), window: {} }, { filename: file });
  return module.exports;
}
async function main() {
  const quick = await load("QuickOpen.tsx");
  const { fuzzyMatch, parseQuickQuery, rankQuickOpen } = quick;
  assert.equal(fuzzyMatch("abc", "acb"), null);
  assert.ok(fuzzyMatch("main.cpp", "mcp"));
  assert.ok(fuzzyMatch("main", "mai").score > fuzzyMatch("m_a_i_n", "mai").score);
  assert.deepEqual(JSON.parse(JSON.stringify(parseQuickQuery("@预置位:120"))), { query: "预置位", functionsOnly: true, line: 120 });
  assert.equal(parseQuickQuery("main.cpp:0").line, undefined);
  const project = { functions: [{ id: "f", name: "setPreset", qual: "Camera::setPreset", file: "camera.cpp", line: 10, annotation: { summary: "保存预置位" } }] };
  assert.equal(rankQuickOpen(["src/main.cpp", "main/header.h"], project, "main")[0].rel, "src/main.cpp");
  assert.equal(rankQuickOpen([], project, "预置位")[0].id, "f");
  assert.equal(rankQuickOpen([], project, "预置位")[0].summaryIndices.length, 3);
  assert.equal(rankQuickOpen(["src/main.cpp"], { functions: [] }, "src")[0].detailIndices.length, 3);
  assert.equal(rankQuickOpen(["setPreset.cpp"], project, "@set").length, 1);
  const panel = await load("SearchPanel.tsx");
  const { searchExpression } = panel;
  assert.ok(searchExpression("foo", false, true, false).test("中文 foo"));
  assert.equal(searchExpression("foo", false, true, false).test("food"), false);
  assert.ok(searchExpression("[", false, false, false).test("["));
  assert.throws(() => searchExpression("[", false, false, true));
  assert.throws(() => searchExpression("(?=foo)", false, false, true));
  assert.throws(() => searchExpression("(?<x>foo)\\k<x>", false, false, true));
  const React = require("react");
  const { renderToStaticMarkup } = require("react-dom/server");
  const props = { project: { ...project, root: "fixture" }, onOpenFn: () => {}, onOpenFile: () => {} };
  assert.match(renderToStaticMarkup(React.createElement(panel.SearchPanel, { ...props, initialQuery: "预置位" })), /setPreset/);
  assert.match(renderToStaticMarkup(React.createElement(quick.ComposerProvider, null, React.createElement(quick.QuickOpen, { ...props, open: true, files: [], onClose: () => {} }))), /role="dialog"/);
  assert.equal(renderToStaticMarkup(React.createElement(quick.ComposerProvider, null, React.createElement(quick.QuickOpen, { ...props, open: false, files: [], onClose: () => {} }))), "");
  console.log("搜索组件：16 项匹配断言、3 项服务端渲染断言通过");
}
main().catch(e => { console.error(e); process.exitCode = 1; });
