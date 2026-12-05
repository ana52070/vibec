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
        } else if (url.pathname.startsWith("/__vibec/fs-")) {
          if (req.method !== "POST") { res.statusCode = 405; return res.end("需要 POST"); }
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end("禁止跨站文件操作"); }
          if (req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") { res.statusCode = 415; return res.end("需要 application/json"); }
          const checked = (rel: unknown, creating = false, allowRoot = false) => {
            if (typeof rel !== "string") throw new Error("参数无效");
            const base = fs.realpathSync(root);
            if (allowRoot && rel === "") return base;
            const parts = rel.split("/");
            if (!rel || path.isAbsolute(rel) || rel.includes("\\") || parts.some(s => !s || s === "." || s === ".." || /[<>:\"|?*\x00-\x1f]/.test(s) || /[ .]$/.test(s) || /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(s) || /^(\.git|\.vibec)$/i.test(s))) throw new Error("路径或名称无效，禁止操作 .git 和 .vibec");
            const target = path.join(base, rel);
            if (creating && fs.existsSync(target)) throw new Error("目标已存在");
            const actual = creating ? path.join(fs.realpathSync(path.dirname(target)), path.basename(target)) : fs.realpathSync(target);
            const relative = path.relative(base, actual);
            if (!relative || relative.split(path.sep).includes("..") || path.isAbsolute(relative) || relative.split(path.sep).some(s => /^(\.git|\.vibec)$/i.test(s))) throw new Error("路径越界或目标为内部目录");
            let cursor = base;
            for (const part of parts) {
              cursor = path.join(cursor, part);
              if (fs.existsSync(cursor) && fs.lstatSync(cursor).isSymbolicLink()) throw new Error("不允许操作符号链接");
            }
            return actual;
          };
          let body = "";
          req.on("data", c => { body += c; });
          req.on("end", async () => {
            try {
              const data = JSON.parse(body);
              const op = url.pathname.slice("/__vibec/fs-".length);
              if (op === "create-file") await fs.promises.writeFile(checked(data.rel, true), "", { flag: "wx" });
              else if (op === "create-dir") await fs.promises.mkdir(checked(data.rel, true));
              else if (op === "rename") await fs.promises.rename(checked(data.from), checked(data.to, true));
              else if (op === "delete") {
                const target = checked(data.rel);
                // 预览也进入系统回收站；参数经环境变量传递，避免命令插值。
                const script = "Add-Type -AssemblyName Microsoft.VisualBasic; $p=$env:VIBEC_TRASH_PATH; if(Test-Path -LiteralPath $p -PathType Container){[Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p,'OnlyErrorDialogs','SendToRecycleBin')}else{[Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p,'OnlyErrorDialogs','SendToRecycleBin')}";
                await new Promise<void>((resolve, reject) => execFile("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], { windowsHide: true, env: { ...process.env, VIBEC_TRASH_PATH: target } }, error => error ? reject(error) : resolve()));
              } else if (op === "reveal") checked(data.rel, false, true);
              else throw new Error("未知文件操作");
              res.setHeader("content-type", "application/json; charset=utf-8"); res.end("null");
            } catch (error) { res.statusCode = 400; res.end(String(error)); }
          });
        } else if (url.pathname === "/__vibec/dirs") {
          const dirs: string[] = [];
          const visit = (dir: string, rel: string) => {
            for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
              if (dirs.length >= 20000) return;
              if ([".git", ".vibec", "node_modules", "target"].includes(e.name.toLowerCase()) || e.isSymbolicLink() || !e.isDirectory()) continue;
              const child = rel ? `${rel}/${e.name}` : e.name;
              dirs.push(child + "/"); try { visit(path.join(dir, e.name), child); } catch { /* 子目录不可读时保留可见项 */ }
            }
          };
          try { visit(root, ""); res.setHeader("content-type", "application/json; charset=utf-8"); res.end(JSON.stringify(dirs.sort())); }
          catch (error) { res.statusCode = 400; res.end(String(error)); }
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
