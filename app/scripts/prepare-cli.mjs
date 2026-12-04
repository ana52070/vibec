// 把 vibec CLI 放到 src-tauri/binaries/ 下，供 Tauri 作为 externalBin 打进安装包（装好后与 vibec-app.exe 同目录，名为 vibec.exe）。
// 用法：node scripts/prepare-cli.mjs [--release]
//   不带参数（tauri dev 前）：已有就跳过，没有才编译 debug 版
//   --release（tauri build 前）：总是重新编译 release 版
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "../..");
const release = process.argv.includes("--release");
const triple = execSync("rustc -vV").toString().match(/host: (\S+)/)[1];
const ext = process.platform === "win32" ? ".exe" : "";
const dst = path.join(root, "app/src-tauri/binaries", `vibec-${triple}${ext}`);

if (!release && fs.existsSync(dst)) process.exit(0);
const profile = release ? "release" : "debug";
execSync(`cargo build -p vibec ${release ? "--release" : ""}`, { cwd: root, stdio: "inherit" });
fs.mkdirSync(path.dirname(dst), { recursive: true });
fs.copyFileSync(path.join(root, "target", profile, `vibec${ext}`), dst);
console.log(`CLI → ${path.relative(root, dst)}`);
