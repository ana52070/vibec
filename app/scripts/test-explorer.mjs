import assert from "node:assert/strict";
import { createServer } from "vite";

const server = await createServer({ configFile: false, optimizeDeps: { noDiscovery: true, include: [] }, server: { middlewareMode: true }, appType: "custom" });
try {
  const { buildTree, visibleRows, fileCounts } = await server.ssrLoadModule("/src/ExplorerTree.ts");
  const { sidebarWidth } = await server.ssrLoadModule("/src/Resizer.tsx");
  const tree = buildTree(["z.txt", "src/z.cpp", "src/nested/A.hpp", "build/cache.bin", "a.c"]);
  assert.deepEqual(tree.map((n) => n.path), ["build", "src", "a.c", "z.txt"], "目录在前，文件按名称排序");
  assert.deepEqual(visibleRows(tree, new Set(), "a.hpp").map((r) => r.node.path), ["src", "src/nested", "src/nested/A.hpp"], "过滤自动展开祖先且忽略大小写");
  assert.equal(visibleRows(tree, new Set(), "src").length, 0, "过滤匹配文件名而非父目录名");
  assert.deepEqual(visibleRows(tree, new Set(["src"]), "").map((r) => r.node.path), ["build", "src", "src/nested", "src/z.cpp", "a.c", "z.txt"]);
  assert.deepEqual(fileCounts([{ file: "a.c", status: "stale" }, { file: "a.c", status: "missing" }, { file: "a.c", status: "fresh" }]).get("a.c"), { stale: 1, missing: 1 });
  for (const [side, min, max, fallback] of [["left", 180, 560, 240], ["right", 300, 900, 320]]) {
    assert.equal(sidebarWidth(side, "bad"), fallback);
    assert.equal(sidebarWidth(side, null), fallback);
    assert.equal(sidebarWidth(side, ""), fallback);
    assert.equal(sidebarWidth(side, -1), min);
    assert.equal(sidebarWidth(side, 10000), max);
    assert.equal(sidebarWidth(side, 400), 400);
  }
  console.log("通过：文件树排序、过滤与祖先展开、折叠、状态聚合、侧栏宽度边界及默认值");
} finally {
  await server.close();
}
