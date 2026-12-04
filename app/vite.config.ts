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
        } else if (url.pathname === "/__vibec/blocks") {
          execFile(exe, ["-C", root, "blocks", url.searchParams.get("id") ?? "", "--json"], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/file-meta" || url.pathname === "/__vibec/write") {
          // realpath 同时拦住上级路径、相邻前缀目录与工程外符号链接。
          const checked = (rel: string) => {
            if (path.isAbsolute(rel) || rel.includes("\\")) throw new Error("路径越界");
            const base = fs.realpathSync(root);
            const f = fs.realpathSync(path.resolve(base, rel));
            const relative = path.relative(base, f);
            if (relative.startsWith("..") || path.isAbsolute(relative)) throw new Error("路径越界");
            if (!fs.statSync(f).isFile()) throw new Error("目标不是文件");
            return f;
          };
          const fail = (e: unknown) => { res.statusCode = String(e).includes("CONFLICT") ? 409 : 400; res.end(String(e).includes("CONFLICT") ? "CONFLICT" : String(e)); };
          if (url.pathname.endsWith("file-meta")) {
            try {
              const f = checked(url.searchParams.get("rel") ?? "");
              res.setHeader("content-type", "application/json; charset=utf-8");
              const mtime = Math.floor(fs.statSync(f).mtimeMs);
              const text = fs.readFileSync(f, "utf8");
              if (Math.floor(fs.statSync(f).mtimeMs) !== mtime) throw new Error("文件正在变化，请重试");
              res.end(JSON.stringify({ text, mtime }));
            } catch (e) { fail(e); }
          } else if (req.method !== "POST") { res.statusCode = 405; res.end("需要 POST"); }
          else {
            let body = "";
            req.on("data", (c) => { body += c; });
            req.on("end", () => {
              try {
                const { rel, content, expectedMtime } = JSON.parse(body);
                if (typeof rel !== "string" || typeof content !== "string" || (expectedMtime != null && (!Number.isSafeInteger(expectedMtime) || expectedMtime < 0))) throw new Error("参数无效");
                const f = checked(rel);
                if (expectedMtime != null && expectedMtime !== Math.floor(fs.statSync(f).mtimeMs)) throw new Error("CONFLICT");
                fs.writeFileSync(f, content, "utf8");
                res.setHeader("content-type", "application/json");
                res.end(JSON.stringify(Math.floor(fs.statSync(f).mtimeMs)));
              } catch (e) { fail(e); }
            });
          }
        } else if (url.pathname === "/__vibec/file-changes") {
          execFile(exe, ["-C", root, "file-changes", url.searchParams.get("rel") ?? ""], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 400 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/file") {
          const rel = url.searchParams.get("rel") ?? "";
          const p = path.resolve(root, rel);
          if (!p.startsWith(path.resolve(root))) return res.end("路径越界");
          res.setHeader("content-type", "text/plain; charset=utf-8");
          res.end(fs.readFileSync(p));
        } else if (url.pathname === "/__vibec/git-info" || url.pathname === "/__vibec/git-changes") {
          const q = (k: string) => url.searchParams.get(k);
          const args = url.pathname.endsWith("info") ? ["git-info", ...(q("ref") ? ["--ref", q("ref")!] : []), ...(q("author") ? ["--author", q("author")!] : [])] : ["changes", url.searchParams.get("target") ?? "worktree", "--json"];
          execFile(exe, ["-C", root, ...args], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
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
