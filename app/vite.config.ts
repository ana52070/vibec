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
        if (url.pathname === '/__vibec/flow' || url.pathname === '/__vibec/flow-prompt') {
          const isPrompt = url.pathname.endsWith('flow-prompt');
          const runFlow = (body?: string) => {
            const args = isPrompt ? ['-C', root, 'flow', 'prompt', '--json'] : body === undefined ? ['-C', root, 'flow', 'state', '--json'] : ['-C', root, 'flow', 'act', '--json'];
            const child = execFile(exe, args, { windowsHide: true, maxBuffer: 64 << 20, encoding: 'utf8' }, (error, out, stderr) => {
              res.statusCode = error ? 400 : 200;
              res.setHeader('content-type', 'application/json; charset=utf-8');
              res.end(error ? (stderr || String(error)) : out);
            });
            child.stdin?.on('error', () => {});
            child.stdin?.end(body ?? '');
          };
          if (!isPrompt && req.method === 'GET') return void runFlow();
          if (req.method !== 'POST') { res.statusCode = 405; return res.end('需要 GET 或 POST'); }
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end('禁止跨站写入'); }
          if (req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') { res.statusCode = 415; return res.end('需要 application/json'); }
          let body = ''; req.setEncoding('utf8');
          req.on('data', c => { body += c; });
          req.on('end', () => runFlow(body));
          return;
        }
        if (url.pathname === '/__vibec/requests') {
          const run = (body?: string) => {
            const child = execFile(exe, ['-C', root, 'requests', '--all', '--json', ...(body === undefined ? [] : ['--merge'])], { windowsHide: true, maxBuffer: 64 << 20, encoding: 'utf8' }, (error, out, stderr) => {
              res.statusCode = error ? 400 : 200;
              res.setHeader('content-type', 'application/json; charset=utf-8');
              res.end(error ? stderr || String(error) : out);
            });
            child.stdin?.on('error', () => {});
            child.stdin?.end(body ?? '');
          };
          if (req.method === 'GET') return void run();
          if (req.method !== 'POST') { res.statusCode = 405; return res.end('需要 GET 或 POST'); }
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end('禁止跨站写入变更单'); }
          if (req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') { res.statusCode = 415; return res.end('需要 application/json'); }
          let body = ''; req.setEncoding('utf8');
          req.on('data', c => { body += c; });
          req.on('end', () => run(body));
          return;
        }
        if (url.pathname === "/__vibec/project-notes") {
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end("禁止跨站文件操作"); }
          const notesPath = () => {
            const base = fs.realpathSync(root), directory = path.join(base, '.vibec');
            if (!fs.existsSync(directory)) fs.mkdirSync(directory);
            if (fs.realpathSync(directory) !== directory) throw new Error('笔记目录不能是符号链接');
            const file = path.join(directory, 'notes.md');
            if (fs.lstatSync(file, { throwIfNoEntry: false }) && fs.realpathSync(file) !== file) throw new Error('笔记文件不能是符号链接');
            return file;
          };
          res.setHeader('content-type', 'application/json; charset=utf-8');
          if (req.method === 'GET') {
            try { const file = notesPath(); res.end(JSON.stringify(fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '')); }
            catch (e) { res.statusCode = 400; res.end(String(e)); }
          } else if (req.method === 'POST') {
            let body = ''; req.setEncoding('utf8');
            req.on('data', c => { body += c; });
            req.on('end', () => {
              try { const { content } = JSON.parse(body); if (typeof content !== 'string') throw new Error('参数无效'); fs.writeFileSync(notesPath(), content, 'utf8'); res.end('null'); }
              catch (e) { res.statusCode = 400; res.end(String(e)); }
            });
          } else { res.statusCode = 405; res.end('需要 GET 或 POST'); }
        } else if (url.pathname === "/__vibec/symbols") {
          const args = ["-C", root, "symbols", "--json", "--prefix", url.searchParams.get("prefix") ?? "", "--limit", "100"];
          execFile(exe, args, { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/view") {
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
              if (op === "set-library") {
                checked(data.rel);
                if (typeof data.library !== "boolean") throw new Error("库标记必须是布尔值");
                await new Promise<void>((resolve, reject) => execFile(exe, ["-C", root, "scope", "--json", data.library ? "--set-library" : "--unset-library", data.rel], { windowsHide: true }, error => error ? reject(error) : resolve()));
              }
              else if (op === "create-file") await fs.promises.writeFile(checked(data.rel, true), "", { flag: "wx" });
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
          const configPath = path.join(root, ".vibec/config.json");
          const config = fs.existsSync(configPath) ? JSON.parse(fs.readFileSync(configPath, "utf8").replace(/^\uFEFF/, "")) : {};
          res.end(JSON.stringify(config.exclude ?? [".git", ".vibec", ".vscode", ".idea", "build", "cmake-build-debug", "cmake-build-release", "out", "target", "node_modules"]));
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
        } else if (["/__vibec/git-status", "/__vibec/git-stage", "/__vibec/git-unstage", "/__vibec/git-commit"].includes(url.pathname)) {
          const op = url.pathname.slice("/__vibec/git-".length);
          const runGit = (args: string[]) => execFile(exe, ["-C", root, ...args], { maxBuffer: 64 << 20, windowsHide: true }, (err, out, errOut) => {
            res.statusCode = err ? 400 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : op === "status" ? out : JSON.stringify(op === "commit" ? out.trim() : null));
          });
          if (op === "status") {
            if (req.method !== "GET") { res.statusCode = 405; return res.end("需要 GET"); }
            runGit(["git-status", "--json"]);
          } else {
            if (req.method !== "POST") { res.statusCode = 405; return res.end("需要 POST"); }
            if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end("禁止跨站 Git 操作"); }
            if (req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") { res.statusCode = 415; return res.end("需要 application/json"); }
            let body = "";
            req.setEncoding("utf8");
            req.on("data", c => { body += c; });
            req.on("end", () => {
              try {
                const data = JSON.parse(body);
                if (op === "commit") {
                  if (typeof data.message !== "string") throw new Error("提交说明无效");
                  runGit(["commit", `--message=${data.message}`]);
                } else {
                  if (!Array.isArray(data.paths) || !data.paths.length || data.paths.some((p: unknown) => typeof p !== "string")) throw new Error("文件路径无效");
                  runGit([op, "--", ...data.paths]);
                }
              } catch (e) { res.statusCode = 400; res.end(String(e)); }
            });
          }
        } else if (url.pathname === "/__vibec/review-info" || url.pathname === "/__vibec/review-mark") {
          const mark = url.pathname.endsWith("mark");
          if (mark && req.method !== "POST") { res.statusCode = 405; return res.end("需要 POST"); }
          if (mark && req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end("禁止跨站审阅操作"); }
          execFile(exe, ["-C", root, "review", mark ? "--mark" : "--info", "--json"], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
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
        } else if (url.pathname === "/__vibec/ownership") {
          res.setHeader("content-type", "application/json; charset=utf-8");
          if (req.method === "GET") {
            execFile(exe, ["-C", root, "owner", "--store", "--json"], { maxBuffer: 64 << 20, windowsHide: true }, (err, out, errOut) => {
              res.statusCode = err ? 500 : 200;
              res.end(err ? errOut || String(err) : out);
            });
            return;
          }
          if (req.method !== "POST") { res.statusCode = 405; return res.end("需要 GET 或 POST"); }
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end("禁止跨站写入负责清单"); }
          if (req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") { res.statusCode = 415; return res.end("需要 application/json"); }
          let body = "";
          req.setEncoding("utf8");
          req.on("data", (c) => { body += c; });
          req.on("end", () => {
            try {
              const { fnId, level, hash, note, command } = JSON.parse(body);
              if (typeof fnId !== "string" || !fnId.trim() || !Number.isSafeInteger(level) || level < 0 || level > 3 || typeof hash !== "string" || !hash.trim()) {
                throw new Error("负责状态参数无效");
              }
              if (note != null && typeof note !== "string") throw new Error("验证记录格式无效");
              if (command != null && typeof command !== "string") throw new Error("关联命令格式无效");
              const args = ["-C", root, "owner", "--json", "set", `--hash=${hash}`, `--note=${note ?? ""}`, ...(command ? [`--command=${command}`] : []), "--", fnId, String(level)];
              execFile(exe, args, { maxBuffer: 64 << 20, windowsHide: true }, (err, out, errOut) => {
                res.statusCode = err ? 400 : 200;
                res.end(err ? errOut || String(err) : out);
              });
            } catch (e) { res.statusCode = 400; res.end(String(e)); }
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
  // 各工作树独立缓存，避免共享 node_modules 时预览依赖版本相互覆盖。
  cacheDir: path.resolve(import.meta.dirname, "../target/vite-cache"),
  plugins: [react(), vibecWeb()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
