import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { execFile, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import path from "node:path";

// ---------- 预览中间件的可纯测 helper（app/scripts/test-vite-bridge.mjs 直接导入） ----------

/** 带 HTTP 状态的错误：请求体问题 400，本地数据或 IO 问题 500。 */
export class HttpError extends Error {
  // 不用参数属性写法：node --test 直接导入本文件时只支持可擦除语法。
  readonly status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

/** JSON 文件里的 UTF-8 BOM 会让 JSON.parse 失败；桌面端 store.rs 同样剥离。 */
export function stripBom(text: string): string {
  return text.replace(/^\uFEFF+/, "");
}

/** 读 JSON；文件不存在用 fallback，损坏或不可读抛 500（不让异常冒到中间件外）。 */
export function readJsonFile<T>(file: string, fallback: T): T {
  let text: string;
  try {
    text = fs.readFileSync(file, "utf8");
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return fallback;
    throw new HttpError(500, `读取 ${file} 失败：${error}`);
  }
  try {
    return JSON.parse(stripBom(text)) as T;
  } catch (error) {
    throw new HttpError(500, `解析 ${file} 失败：${error}`);
  }
}

/**
 * 原子写 JSON，对齐 crate store.rs::write_json：先写 `<file>.<pid>.<rand>.tmp` 再 rename，
 * 避免 UI 读到写一半的文件；失败时清理临时文件。
 */
export function atomicWriteJson(file: string, value: unknown): void {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const serialized = JSON.stringify(value, null, 2);
  if (serialized === undefined) throw new HttpError(500, `${file} 的内容无法序列化为 JSON`);
  const text = serialized + "\n";
  const temporary = `${file}.${process.pid}.${crypto.randomBytes(4).toString("hex")}.tmp`;
  let handle: number | undefined;
  try {
    handle = fs.openSync(temporary, "w");
    fs.writeFileSync(handle, text, "utf8");
    fs.fsyncSync(handle);
    fs.closeSync(handle);
    handle = undefined;
    fs.renameSync(temporary, file);
  } catch (error) {
    try {
      fs.rmSync(temporary, { force: true });
    } catch {
      /* 清理失败不掩盖原始错误 */
    }
    throw error;
  } finally {
    if (handle !== undefined) {
      try {
        fs.closeSync(handle);
      } catch {
        /* 已经报错，关闭失败无需再抛 */
      }
    }
  }
}

// 模块级串行队列：layout.json 的读改写（layout/notes/answers）必须排队，否则并发请求互相覆盖。
let writeChain: Promise<unknown> = Promise.resolve();

/** 把任务追加到串行队列；前一个任务失败不影响后续任务。 */
export function serializeWrite<T>(job: () => T | Promise<T>): Promise<T> {
  const run = writeChain.then(job, job);
  writeChain = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

/** 队列内读改写 JSON，避免并发读旧值覆盖新值；落盘的是被就地修改的那个对象。 */
export function atomicUpdateJson(file: string, mutate: (current: Record<string, any>) => void): Promise<Record<string, any>> {
  return serializeWrite(() => {
    const current = readJsonFile<Record<string, any>>(file, { views: {} });
    if (!current || typeof current !== "object" || Array.isArray(current)) throw new HttpError(500, `${file} 不是 JSON 对象`);
    mutate(current);
    atomicWriteJson(file, current);
    return current;
  });
}

export interface PromptBody {
  issues?: number[];
  comments?: string[];
  extra?: string;
  annotate?: unknown;
  includeDrafts?: boolean;
}

/** `vibec -C <root> loop prompt` 的参数拼装；includeDrafts 才追加 `--include-drafts`。 */
export function loopPromptArgs(body: unknown): string[] {
  if (!body || typeof body !== "object" || Array.isArray(body)) throw new HttpError(400, "提示词参数无效");
  const { issues, comments, extra, annotate, includeDrafts } = body as PromptBody;
  if (issues != null && (!Array.isArray(issues) || issues.some((id) => !Number.isSafeInteger(id) || id < 0))) throw new HttpError(400, "issue 编号无效");
  if (comments != null && (!Array.isArray(comments) || comments.some((c) => typeof c !== "string"))) throw new HttpError(400, "评论内容无效");
  if (extra != null && typeof extra !== "string") throw new HttpError(400, "附加要求无效");
  if (annotate != null && (typeof annotate !== "object" || Array.isArray(annotate))) throw new HttpError(400, "补写说明参数无效");
  if (includeDrafts != null && typeof includeDrafts !== "boolean") throw new HttpError(400, "includeDrafts 必须是布尔值");
  const args = ["prompt", "--json"];
  if (issues?.length) args.push("--issues", issues.join(","));
  if (comments?.length) args.push("--comments", comments.join(","));
  args.push(`--extra=${extra ?? ""}`);
  if (annotate) args.push(`--annotate=${JSON.stringify(annotate)}`);
  if (includeDrafts === true) args.push("--include-drafts");
  return args;
}

/** 各平台的“打开目录”程序；参数始终是单个目录，不经过 shell，无法注入命令。 */
export function launcherCommand(platform: string = process.platform): string {
  if (platform === "win32") return "explorer.exe";
  if (platform === "darwin") return "open";
  return "xdg-open";
}

/** 启动页「在文件资源管理器中显示」只接受存在的绝对目录。 */
export function resolveRevealPath(input: unknown): string {
  if (typeof input !== "string" || !input.trim()) throw new HttpError(400, "需要一个目录路径");
  if (!path.isAbsolute(input)) throw new HttpError(400, `需要绝对路径：${input}`);
  const target = path.resolve(input);
  let stat: fs.Stats;
  try {
    stat = fs.statSync(target);
  } catch {
    throw new HttpError(400, `目录不存在：${input}`);
  }
  if (!stat.isDirectory()) throw new HttpError(400, `不是目录：${input}`);
  return fs.realpathSync(target);
}
/** 在系统文件管理器里打开目录（不选中子项）。 */
export function openDirectory(directory: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const child = spawn(launcherCommand(), [directory], { detached: true, stdio: "ignore", windowsHide: true });
    child.once("error", (error) => reject(new HttpError(500, `打开文件资源管理器失败：${error.message}`)));
    child.once("spawn", () => {
      child.unref();
      resolve();
    });
  });
}

const MAX_JSON_BODY = 20 * 1024 * 1024;

/** 与 vibec_core::store::default_exclude() 一致，供资源管理器跳过构建目录。 */
const DEFAULT_EXCLUDE = [".git", ".vibec", ".vscode", ".idea", "build", "cmake-build-debug", "cmake-build-release", "out", "target", "node_modules"];

/** 只允许本页发起写操作：没有 Origin（非浏览器或同源导航）或 Origin 指向本机端口。 */
export function isLocalOrigin(req: IncomingMessage): boolean {
  const origin = req.headers.origin;
  if (!origin) return true;
  const host = (req.headers.host ?? "").toLowerCase();
  try {
    const url = new URL(origin);
    if (host && url.host.toLowerCase() === host) return true;
    const local = ["localhost", "127.0.0.1", "[::1]", "::1"].includes(url.hostname);
    const port = url.port || (url.protocol === "https:" ? "443" : "80");
    return local && port === (host.split(":")[1] ?? "");
  } catch {
    return false;
  }
}

/** 读取 JSON 请求体；失败时已经写好 4xx 响应，调用方直接返回。 */
function readJsonBody(
  req: IncomingMessage,
  res: ServerResponse,
  options: { limit?: number; requireJson?: boolean } = {},
): Promise<{ ok: true; value: unknown } | { ok: false }> {
  const { limit = MAX_JSON_BODY, requireJson = true } = options;
  if (requireJson && req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") {
    res.statusCode = 415;
    res.end("需要 application/json");
    return Promise.resolve({ ok: false });
  }
  return new Promise((resolve) => {
    let body = "";
    let size = 0;
    let oversized = false;
    req.setEncoding("utf8");
    req.on("data", (chunk: string) => {
      size += Buffer.byteLength(chunk);
      if (size > limit) oversized = true;
      else body += chunk;
    });
    const fail = (status: number, message: string) => {
      res.statusCode = status;
      res.end(message);
      resolve({ ok: false });
    };
    req.on("end", () => {
      if (oversized) return fail(413, `请求超过 ${Math.round(limit / (1024 * 1024))} MiB`);
      try {
        resolve({ ok: true, value: JSON.parse(body) });
      } catch {
        fail(400, "请求 JSON 格式无效");
      }
    });
    req.on("error", () => fail(400, "请求读取失败"));
  });
}

/** 写操作公共闸门：方法、Origin、Content-Type。返回 false 表示已经响应。 */
function guardWrite(req: IncomingMessage, res: ServerResponse, options: { method?: string; requireJson?: boolean } = {}): boolean {
  const { method = "POST", requireJson = true } = options;
  if (req.method !== method) {
    res.statusCode = 405;
    res.end(`需要 ${method}`);
    return false;
  }
  if (!isLocalOrigin(req)) {
    res.statusCode = 403;
    res.end("禁止跨站文件操作");
    return false;
  }
  if (requireJson && req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") {
    res.statusCode = 415;
    res.end("需要 application/json");
    return false;
  }
  return true;
}

const layoutFile = (root: string) => path.join(root, ".vibec", "layout.json");
const statusOf = (error: unknown) => (error instanceof HttpError ? error.status : 500);
const messageOf = (error: unknown) => (error instanceof HttpError ? error.message : String(error));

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
        if (url.pathname.startsWith('/__vibec/ai/')) {
          const op = url.pathname.slice('/__vibec/ai/'.length);
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end('禁止跨站 AI 操作'); }
          const run = (body = '') => {
            const child = execFile(exe, ['ai', op], { windowsHide: true, maxBuffer: 2 << 20, encoding: 'utf8' }, (error, stdout, stderr) => {
              res.statusCode = error ? 400 : 200;
              res.setHeader('content-type', 'application/json; charset=utf-8');
              res.end(error ? stderr || 'AI 命令执行失败' : stdout);
            });
            child.stdin?.on('error', () => {}); child.stdin?.end(body);
          };
          if (req.method === 'GET' && op === 'config') return void run();
          if (req.method !== 'POST' || !['set', 'test', 'slug'].includes(op)) { res.statusCode = 405; return res.end('无效 AI 接口或方法'); }
          if (req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') { res.statusCode = 415; return res.end('需要 application/json'); }
          let body = ''; let size = 0; req.setEncoding('utf8');
          req.on('data', c => { size += Buffer.byteLength(c); if (size <= 1024 * 1024) body += c; });
          req.on('end', () => {
            if (size > 1024 * 1024) { res.statusCode = 413; return res.end('AI 参数超过 1 MiB'); }
            // 解析错误不回显输入，避免暴露 API Key。
            try { JSON.parse(body); } catch { res.statusCode = 400; return res.end('AI 参数 JSON 格式无效'); }
            run(body);
          });
          return;
        }
        if (url.pathname.startsWith('/__vibec/loop/')) {
          const op = url.pathname.slice('/__vibec/loop/'.length);
          const run = (args: string[], body?: string) => {
            const child = execFile(exe, ['-C', root, 'loop', ...args], { windowsHide: true, maxBuffer: 64 << 20, encoding: 'utf8' }, (error, stdout, stderr) => {
              res.statusCode = error ? 400 : 200;
              res.setHeader('content-type', 'application/json; charset=utf-8');
              res.end(error ? stderr || String(error) : stdout);
            });
            child.stdin?.on('error', () => {}); child.stdin?.end(body ?? '');
          };
          if (req.method === 'GET') {
            const q = (k: string) => url.searchParams.get(k) ?? '';
            if (op === 'state') return void run(['state', '--json']);
            if (op === 'canvas') return void run(['canvas', '--', q('prId'), q('side')]);
            if (op === 'canvas-blocks') return void run(['canvas-blocks', '--', q('prId'), q('side'), q('fnId'), q('commit')]);
            if (op === 'changes') return void run(['changes', '--json', '--', q('prId')]);
            if (op === 'file') return void run(['file', '--json', '--', q('prId'), q('rel')]);
            if (op === 'image') return void run(['image', '--json', '--', q('issueId'), q('name')]);
          }
          if (req.method !== 'POST' || !['act', 'prompt', 'save-image', 'init-preview', 'init-repo'].includes(op)) { res.statusCode = 405; return res.end('无效方法或循环接口'); }
          if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) { res.statusCode = 403; return res.end('禁止跨站循环操作'); }
          if (req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') { res.statusCode = 415; return res.end('需要 application/json'); }
          let body = ''; let size = 0; let oversized = false; req.setEncoding('utf8');
          req.on('data', c => { size += Buffer.byteLength(c); if (size > 20 * 1024 * 1024) { oversized = true; } else { body += c; } });
          req.on('end', () => {
            if (oversized) { res.statusCode = 413; return res.end('请求超过 20 MiB'); }
            try {
              const v = JSON.parse(body);
              if (op === 'act') run(['act', '--json'], body);
              else if (op === 'init-preview' || op === 'init-repo') run([op, '--json'], body);
              else if (op === 'prompt') run(loopPromptArgs(v));
              else run(['save-image', '--json', String(v.issueId)], JSON.stringify({ name: v.name, dataBase64: v.dataBase64 }));
            } catch (e) {
              res.statusCode = e instanceof HttpError ? e.status : 400;
              res.end(String(e instanceof HttpError ? e.message : e));
            }
          });
          return;
        }
        if (url.pathname === "/__vibec/launcher-reveal") {
          // 启动页「在文件资源管理器中显示」：只打开已存在的目录，参数不经过 shell。
          if (!guardWrite(req, res)) return;
          void readJsonBody(req, res, { limit: 64 * 1024 }).then(async (parsed) => {
            if (!parsed.ok) return;
            try {
              const body = parsed.value as { path?: unknown };
              const directory = resolveRevealPath(body?.path);
              await openDirectory(directory);
              res.setHeader("content-type", "application/json; charset=utf-8");
              res.end("null");
            } catch (error) {
              res.statusCode = error instanceof HttpError ? error.status : 500;
              res.setHeader("content-type", "text/plain; charset=utf-8");
              res.end(error instanceof HttpError ? error.message : String(error));
            }
          });
          return;
        }
        if (url.pathname === "/__vibec/project-notes") {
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
            if (!isLocalOrigin(req)) { res.statusCode = 403; return res.end('禁止跨站文件操作'); }
            try { const file = notesPath(); res.end(JSON.stringify(fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '')); }
            catch (e) { res.statusCode = 400; res.end(String(e)); }
          } else if (req.method === 'POST') {
            if (!guardWrite(req, res)) return;
            void readJsonBody(req, res).then((parsed) => {
              if (!parsed.ok) return;
              try {
                const { content } = (parsed.value ?? {}) as { content?: unknown };
                if (typeof content !== 'string') throw new HttpError(400, '参数无效');
                fs.writeFileSync(notesPath(), content, { encoding: 'utf8' });
                res.end('null');
              } catch (e) { res.statusCode = e instanceof HttpError ? e.status : 500; res.end(e instanceof HttpError ? e.message : String(e)); }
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
          // 配置缺失或损坏都回退默认值，与桌面端 excluded_dirs 一致。
          let exclude: unknown;
          try {
            exclude = readJsonFile<{ exclude?: unknown } | null>(path.join(root, ".vibec", "config.json"), null)?.exclude;
          } catch {
            exclude = undefined;
          }
          res.end(JSON.stringify(Array.isArray(exclude) ? exclude : DEFAULT_EXCLUDE));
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
            if (!isLocalOrigin(req)) { res.statusCode = 403; return res.end("禁止跨站文件操作"); }
            const args = ["read-file"];
            if (url.pathname.endsWith("file-meta")) args.push("--json");
            const encoding = url.searchParams.get("encoding");
            if (encoding !== null) args.push("--encoding", encoding);
            args.push("--", url.searchParams.get("rel") ?? "");
            runFile(args);
          } else if (!guardWrite(req, res)) return;
          else {
            void readJsonBody(req, res).then((parsed) => {
              if (!parsed.ok) return;
              try {
                const { rel, content, expectedMtime, encoding } = (parsed.value ?? {}) as { rel?: unknown; content?: unknown; expectedMtime?: unknown; encoding?: unknown };
                if (typeof rel !== "string" || typeof content !== "string" || (encoding != null && typeof encoding !== "string") || (expectedMtime != null && (!Number.isSafeInteger(expectedMtime) || (expectedMtime as number) < 0))) throw new HttpError(400, "参数无效");
                const args = ["write-file", "--encoding", (encoding as string | undefined) ?? "utf-8"];
                if (expectedMtime != null) args.push("--expected-mtime", String(expectedMtime));
                args.push("--", rel);
                runFile(args, content);
              } catch (e) { res.statusCode = statusOf(e); res.end(messageOf(e)); }
            });
          }
        } else if (url.pathname === "/__vibec/file-changes") {
          execFile(exe, ["-C", root, "file-changes", url.searchParams.get("rel") ?? ""], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 400 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/git-file-patch") {
          const rel = url.searchParams.get("rel");
          if (req.method !== "GET" || !rel) { res.statusCode = 400; return res.end("需要文件路径"); }
          execFile(exe, ["-C", root, "git-file-patch", "--", rel], {maxBuffer: 64 << 20, windowsHide:true}, (err,out,stderr)=>{
            res.statusCode=err?400:200; res.setHeader("content-type","application/json; charset=utf-8"); res.end(err?stderr || String(err):out);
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
        } else if (url.pathname === "/__vibec/git-info" || url.pathname === "/__vibec/git-changes") {
          const q = (k: string) => url.searchParams.get(k);
          const args = url.pathname.endsWith("info") ? ["git-info", ...(q("ref") ? ["--ref", q("ref")!] : []), ...(q("author") ? ["--author", q("author")!] : [])] : ["changes", url.searchParams.get("target") ?? "worktree", "--json"];
          execFile(exe, ["-C", root, ...args], { maxBuffer: 64 << 20 }, (err, out, errOut) => {
            res.statusCode = err ? 500 : 200;
            res.setHeader("content-type", "application/json; charset=utf-8");
            res.end(err ? errOut || String(err) : out);
          });
        } else if (url.pathname === "/__vibec/answers") {
          if (!guardWrite(req, res)) return;
          void readJsonBody(req, res).then((parsed) => {
            if (!parsed.ok) return;
            try {
              const { answers } = (parsed.value ?? {}) as { answers?: any };
              if (!answers || typeof answers !== "object" || Array.isArray(answers) || Object.values(answers).some((v: any) =>
                !v || typeof v.hash !== "string" || typeof v.question !== "string" || typeof v.choice !== "string" ||
                typeof v.custom !== "boolean" || typeof v.ignored !== "boolean" || !Number.isSafeInteger(v.at) || v.at < 0)) throw new HttpError(400, "回答格式无效");
              // 与 layout/notes 共用串行队列，避免并发读改写互相覆盖。
              void atomicUpdateJson(layoutFile(root), (l) => { l.answers = answers; }).then(
                () => res.end("ok"),
                (error: unknown) => { res.statusCode = statusOf(error); res.end(messageOf(error)); },
              );
            } catch (e) { res.statusCode = statusOf(e); res.end(messageOf(e)); }
          });
        } else if (url.pathname === "/__vibec/notes") {
          // 前端 api.ts 的 saveNotes/saveLayout 不带 Content-Type，这里只强制 POST 与本地 Origin。
          if (!guardWrite(req, res, { requireJson: false })) return;
          void readJsonBody(req, res, { requireJson: false }).then((parsed) => {
            if (!parsed.ok) return;
            try {
              const { notes, stickies } = (parsed.value ?? {}) as { notes?: unknown; stickies?: unknown };
              if (!notes || typeof notes !== "object" || Array.isArray(notes) || Object.values(notes).some((v) => typeof v !== "string")) throw new HttpError(400, "备注格式无效");
              if (!Array.isArray(stickies)) throw new HttpError(400, "便签格式无效");
              void atomicUpdateJson(layoutFile(root), (l) => {
                l.notes = Object.fromEntries(Object.entries(notes as Record<string, string>).filter(([, v]) => v.trim()));
                l.stickies = stickies;
              }).then(
                () => res.end("ok"),
                (error: unknown) => { res.statusCode = statusOf(error); res.end(messageOf(error)); },
              );
            } catch (e) { res.statusCode = statusOf(e); res.end(messageOf(e)); }
          });
        } else if (url.pathname === "/__vibec/layout") {
          if (!guardWrite(req, res, { requireJson: false })) return;
          void readJsonBody(req, res, { requireJson: false }).then((parsed) => {
            if (!parsed.ok) return;
            try {
              const { view, positions } = (parsed.value ?? {}) as { view?: unknown; positions?: unknown };
              if (typeof view !== "string" || !view) throw new HttpError(400, "视图标识无效");
              if (!positions || typeof positions !== "object" || Array.isArray(positions)) throw new HttpError(400, "布局参数无效");
              void atomicUpdateJson(layoutFile(root), (l) => {
                if (!l.views || typeof l.views !== "object" || Array.isArray(l.views)) l.views = {};
                if (Object.keys(positions as object).length) l.views[view] = positions;
                else delete l.views[view];
              }).then(
                () => res.end("ok"),
                (error: unknown) => { res.statusCode = statusOf(error); res.end(messageOf(error)); },
              );
            } catch (e) { res.statusCode = statusOf(e); res.end(messageOf(e)); }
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
