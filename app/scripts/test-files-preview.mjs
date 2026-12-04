import assert from "node:assert/strict";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import http from "node:http";
import { createServer } from "vite";

const base = await fs.mkdtemp(path.join(os.tmpdir(), "vibec-preview-test-"));
const root = path.join(base, "project");
let vite;
let server;
try {
  for (const rel of ["README.md", "src/a.cpp", "3rdpart/lib.h", "build/log.txt", ".git/config", "src/node_modules/a.js", "target/a.exe", ".vibec/layout.json"]) {
    const file = path.join(root, rel);
    await fs.mkdir(path.dirname(file), { recursive: true });
    await fs.writeFile(file, "");
  }
  const outside = path.join(base, "outside");
  await fs.mkdir(outside);
  await fs.writeFile(path.join(outside, "private.txt"), "");
  await fs.symlink(outside, path.join(root, "linked"), "junction");
  process.env.VIBEC_ROOT = root;
  const { default: config } = await import("../vite.config.ts");
  vite = await createServer({ ...config, configFile: false, cacheDir: path.join(base, "cache"), optimizeDeps: { noDiscovery: true, include: [] }, server: { middlewareMode: true }, appType: "custom" });
  server = http.createServer(vite.middlewares);
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const url = `http://127.0.0.1:${server.address().port}/__vibec/`;
  const files = await (await fetch(url + "files")).json();
  assert.deepEqual(files, ["3rdpart/lib.h", "README.md", "build/log.txt", "src/a.cpp"]);
  const source = await fs.readFile(new URL("../../crates/vibec-core/src/store.rs", import.meta.url), "utf8");
  const expected = [...source.match(/pub fn default_exclude\(\)[\s\S]*?\[([\s\S]*?)\]/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(await (await fetch(url + "excluded")).json(), expected);
  console.log("通过：预览列出所有文件类型、保留第三方/构建目录、跳过内部目录与 junction，排除目录与 core 一致");
} finally {
  if (server) await new Promise((resolve) => server.close(resolve));
  if (vite) await vite.close();
  // base 来自本测试专属的 mkdtemp，清理范围限定在该临时目录。
  await fs.rm(base, { recursive: true, force: true });
}
