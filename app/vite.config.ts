import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { execFile } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

/**
 * 浏览器预览模式：`VIBEC_ROOT=<工程目录> npm run dev`，直接在浏览器里看画布（不需要 Tauri）。
 * 数据来自 `vibec map --json`，布局写入 <工程>/.vibec/layout.json。仅开发调试用。
 */
function vibecWeb(): Plugin {
  const root = process.env.VIBEC_ROOT;
  const exe = path.resolve(import.meta.dirname, "../target/debug/vibec" + (process.platform === "win32" ? ".exe" : ""));
  return {
    name: "vibec-web",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        if (!req.url?.startsWith("/__vibec/")) return next();
        if (!root) {
          res.statusCode = 400;
          return res.end("浏览器预览需要设置环境变量 VIBEC_ROOT");
        }
        const url = new URL(req.url, "http://x");
        if (url.pathname === "/__vibec/view") {
          execFile(exe, ["-C", root, "map", "--json"], { maxBuffer: 256 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/files") {
          // 与桌面端一致：全部文件类型、跳过内部目录、不跟随符号链接、最多两万项。
          const walk = async () => {
            const files: string[] = [];
            const skipped = new Set([".git", "node_modules", "target", ".vibec"]);
            const visit = async (dir: string, rel: string, top = false) => {
              let entries;
              try { entries = await fs.promises.readdir(dir, { withFileTypes: true }); }
              catch (error) { if (top) throw error; return; }
              entries.sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
              for (const entry of entries) {
                if (files.length >= 20000) return;
                if (skipped.has(entry.name) || entry.isSymbolicLink()) continue;
                const child = rel ? `${rel}/${entry.name}` : entry.name;
                if (entry.isDirectory()) await visit(path.join(dir, entry.name), child);
                else if (entry.isFile()) files.push(child);
              }
            };
            await visit(root, "", true);
            return files.sort();
          };
          walk().then((files) => {
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(JSON.stringify(files));
          }, (error) => { res.statusCode = 500; res.end(String(error)); });
        } else if (url.pathname === "/__vibec/excluded") {
          res.setHeader("content-type", "application/json; charset=utf-8");
          res.end(JSON.stringify([".git", ".vibec", ".vscode", ".idea", "build", "cmake-build-debug", "cmake-build-release", "out", "target", "node_modules", "3rdpart", "3rdparty", "3rd", "third_party", "thirdparty", "external", "vendor", "deps"]));
        } else if (url.pathname === "/__vibec/grep") {
          if (req.method !== "GET") { res.statusCode = 405; return res.end("仅支持 GET"); }
          const params = url.searchParams;
          const args = ["-C", root, "grep"];
          for (const flag of ["case", "word", "regex", "all"]) {
            if (["1", "true"].includes(params.get(flag) ?? "")) args.push(`--${flag}`);
          }
          if (params.get("include")) args.push("--include", params.get("include")!);
          const max = params.get("max");
          if (max !== null) {
            if (!/^\d+$/.test(max) || !Number.isSafeInteger(Number(max))) { res.statusCode = 400; return res.end("结果上限无效"); }
            args.push("--max-results", max);
          }
          // -- 防止以连字符开头的查询被当成 CLI 参数。
          args.push("--", params.get("q") ?? "");
          execFile(exe, args, { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/blocks") {
          execFile(exe, ["-C", root, "blocks", url.searchParams.get("id") ?? "", "--json"], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/file-meta" || url.pathname === "/__vibec/file" || url.pathname === "/__vibec/write") {
          const runFile = (args: string[], content?: string) => {
            const child = execFile(exe, ["-C", root, ...args], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
              const message = errOut || String(err);
              res.statusCode = err ? (message.includes("CONFLICT") ? 409 : 400) : 200;
              res.setHeader("content-type", url.pathname === "/__vibec/file" ? "text/plain; charset=utf-8" : "application/json; charset=utf-8");
              res.end(err ? (message.includes("CONFLICT") ? "CONFLICT" : message) : out);
            });
            // 参数校验失败时 CLI 可能提前退出，错误由完成回调返回。
            child.stdin?.on("error", () => {});
            child.stdin?.end(content ?? "");
          };
          if (url.pathname !== "/__vibec/write") {
            if (req.method !== "GET") { res.statusCode = 405; return res.end("需要 GET"); }
            const args = ["read-file"];
            if (url.pathname.endsWith("file-meta")) args.push("--json");
            const encoding = url.searchParams.get("encoding");
            if (encoding !== null) args.push("--encoding", encoding);
            args.push("--", url.searchParams.get("rel") ?? "");
            runFile(args);
          } else if (req.method !== "POST") { res.statusCode = 405; res.end("需要 POST"); }
          else {
            let body = "";
            req.setEncoding("utf8");
            req.on("data", c => { body += c; });
            req.on("end", () => {
              try {
                const { rel, content, expectedMtime, encoding } = JSON.parse(body);
                if (typeof rel !== "string" || typeof content !== "string" || (encoding != null && typeof encoding !== "string") || (expectedMtime != null && (!Number.isSafeInteger(expectedMtime) || expectedMtime < 0))) throw new Error("参数无效");
                const args = ["write-file", "--encoding", encoding ?? "utf-8"];
                if (expectedMtime != null) args.push("--expected-mtime", String(expectedMtime));
                args.push("--", rel);
                runFile(args, content);
              } catch (e) { res.statusCode = 400; res.end(String(e)); }
            });
          }
        } else if (url.pathname === "/__vibec/file-changes") {
          execFile(exe, ["-C", root, "file-changes", url.searchParams.get("rel") ?? ""], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 400 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/git-info" || url.pathname === "/__vibec/git-changes") {
          const q = (k: string) => url.searchParams.get(k);
          const args = url.pathname.endsWith("info") ? ["git-info", ...(q("ref") ? ["--ref", q("ref")!] : []), ...(q("author") ? ["--author", q("author")!] : [])] : ["changes", url.searchParams.get("target") ?? "worktree", "--json"];
          execFile(exe, ["-C", root, ...args], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/answers") {
          if (req.method !== "POST") { res.statusCode = 405; return res.end("需要 POST"); }
          let body = "";
          req.on("data", (c) => (body += c));
          req.on("end", () => {
            try {
              const { answers } = JSON.parse(body);
              if (!answers || typeof answers !== "object" || Array.isArray(answers) || Object.values(answers).some((v: any) =>
                !v || typeof v.hash !== "string" || typeof v.question !== "string" || typeof v.choice !== "string" ||
                typeof v.custom !== "boolean" || typeof v.ignored !== "boolean" || !Number.isSafeInteger(v.at) || v.at < 0)) throw new Error("回答格式无效");
              const f = path.join(root, ".vibec", "layout.json");
              const l = fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, "utf8").replace(/^\uFEFF/, "")) : { views: {} };
              l.answers = answers;
              fs.mkdirSync(path.dirname(f), { recursive: true });
              const tmp = f + ".tmp";
              fs.writeFileSync(tmp, JSON.stringify(l, null, 2));
              fs.renameSync(tmp, f);
              res.end("ok");
            } catch (e) { res.statusCode = 400; res.end(String(e)); }
          });
        } else if (url.pathname === "/__vibec/reviewed") {
          let body = "";
          req.on("data", (c) => (body += c));
          req.on("end", () => {
            const f = path.join(root, ".vibec", "layout.json");
            const l = fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, "utf8")) : { views: {} };
            l.reviewed = JSON.parse(body).reviewed;
            fs.writeFileSync(f, JSON.stringify(l, null, 2));
            res.end("ok");
          });
        } else if (url.pathname === "/__vibec/notes") {
          let body = "";
          req.on("data", (c) => (body += c));
          req.on("end", () => {
            const { notes, stickies } = JSON.parse(body);
            const f = path.join(root, ".vibec", "layout.json");
            const l = fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, "utf8")) : { views: {} };
            l.notes = Object.fromEntries(Object.entries(notes as Record<string, string>).filter(([, v]) => v.trim()));
            l.stickies = stickies;
            fs.mkdirSync(path.dirname(f), { recursive: true });
            fs.writeFileSync(f, JSON.stringify(l, null, 2));
            res.end("ok");
          });
        } else if (url.pathname === "/__vibec/layout") {
          let body = "";
          req.on("data", (c) => (body += c));
          req.on("end", () => {
            const { view, positions } = JSON.parse(body);
            const f = path.join(root, ".vibec", "layout.json");
            const l = fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, "utf8")) : { views: {} };
            if (Object.keys(positions).length) l.views[view] = positions;
            else delete l.views[view];
            fs.mkdirSync(path.dirname(f), { recursive: true });
            fs.writeFileSync(f, JSON.stringify(l, null, 2));
            res.end("ok");
          });
        } else next();
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), vibecWeb()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
