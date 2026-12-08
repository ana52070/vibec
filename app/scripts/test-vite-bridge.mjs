// 浏览器预览中间件（app/vite.config.ts）里可纯测部分的单元测试：原子写 JSON 与 prompt 参数拼装。
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  HttpError,
  atomicUpdateJson,
  atomicWriteJson,
  isLocalOrigin,
  loopPromptArgs,
  readJsonFile,
  resolveRevealPath,
  serializeWrite,
  stripBom,
} from '../vite.config.ts';

const tempDir = () => fs.mkdtempSync(path.join(os.tmpdir(), 'vibec-vite-bridge-'));
const withTemp = (run) => {
  const dir = tempDir();
  try {
    return run(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
};

test('atomicWriteJson 写入正确且不留临时文件', () => {
  withTemp((dir) => {
    const file = path.join(dir, '.vibec', 'layout.json');
    atomicWriteJson(file, { views: { main: { a: [1, 2] } }, notes: { f: '备注' } });
    const text = fs.readFileSync(file, 'utf8');
    assert.ok(text.endsWith('\n'), '与 store.rs::write_json 一致，末尾换行');
    assert.deepEqual(JSON.parse(text), { views: { main: { a: [1, 2] } }, notes: { f: '备注' } });
    assert.deepEqual(fs.readdirSync(path.dirname(file)), ['layout.json'], '临时文件必须被 rename 掉');
  });
});

test('读 layout.json 兼容 UTF-8 BOM', () => {
  withTemp((dir) => {
    const file = path.join(dir, 'layout.json');
    fs.writeFileSync(file, '\uFEFF{"views":{"main":{}},"notes":{"a":"b"}}', 'utf8');
    assert.equal(stripBom('\uFEFF{}'), '{}');
    assert.deepEqual(readJsonFile(file, {}), { views: { main: {} }, notes: { a: 'b' } });
  });
});

test('文件不存在用默认值，损坏的 JSON 抛 500', () => {
  withTemp((dir) => {
    const missing = path.join(dir, 'layout.json');
    assert.deepEqual(readJsonFile(missing, { views: {} }), { views: {} });
    const broken = path.join(dir, 'broken.json');
    fs.writeFileSync(broken, '{不是 JSON', 'utf8');
    assert.throws(() => readJsonFile(broken, {}), (error) => error instanceof HttpError && error.status === 500);
  });
});

test('并发读写同一个 layout.json 串行执行且不互相覆盖', async () => {
  const dir = tempDir();
  try {
    const file = path.join(dir, '.vibec', 'layout.json');
    // BOM 也在并发场景下验证一次：首帧读到带 BOM 的旧文件仍能保留既有内容。
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, '\uFEFF{"views":{},"keep":"旧值"}\n', 'utf8');
    const keys = Array.from({ length: 24 }, (_, i) => `k${i}`);
    await Promise.all(
      keys.map((key) =>
        atomicUpdateJson(file, (layout) => {
          layout.views[key] = { x: [key.length, 0] };
        }),
      ),
    );
    const final = JSON.parse(fs.readFileSync(file, 'utf8'));
    assert.equal(final.keep, '旧值', '旧字段不能丢');
    assert.deepEqual(Object.keys(final.views).sort(), [...keys].sort(), '每个并发写入都必须落盘');
    assert.deepEqual(fs.readdirSync(path.dirname(file)), ['layout.json'], '不能残留 .tmp 文件');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('framework.v4.hidden 与其他视图并发保存互不覆盖、空对象删除且项目间隔离', async () => {
  const dirA = tempDir();
  const dirB = tempDir();
  try {
    const fileA = path.join(dirA, '.vibec', 'layout.json');
    const fileB = path.join(dirB, '.vibec', 'layout.json');
    const applyLayoutView = (file, view, positions) =>
      atomicUpdateJson(file, (layout) => {
        if (!layout.views || typeof layout.views !== 'object' || Array.isArray(layout.views)) layout.views = {};
        if (Object.keys(positions).length === 0) delete layout.views[view];
        else layout.views[view] = positions;
      });

    await Promise.all([
      applyLayoutView(fileA, 'framework.v4', { 'page:main': { positions: { 'main@root': [16, 36] }, expanded: [], expandedTools: [] } }),
      applyLayoutView(fileA, 'framework.v4.edgeSides', { 'edge:1': [2, 0] }),
      applyLayoutView(fileA, 'framework.v4.hidden', { 'src/main.c#Key_Init': true }),
      applyLayoutView(fileB, 'framework.v4.hidden', { 'src/other.c#Helper': true }),
    ]);

    const savedA = readJsonFile(fileA, {});
    const savedB = readJsonFile(fileB, {});
    assert.deepEqual(savedA.views['framework.v4.hidden'], { 'src/main.c#Key_Init': true });
    assert.deepEqual(savedA.views['framework.v4.edgeSides'], { 'edge:1': [2, 0] });
    assert.ok(savedA.views['framework.v4']['page:main']);
    assert.deepEqual(savedB.views['framework.v4.hidden'], { 'src/other.c#Helper': true });

    await applyLayoutView(fileA, 'framework.v4.hidden', {});
    const afterRestoreA = readJsonFile(fileA, {});
    assert.equal('framework.v4.hidden' in afterRestoreA.views, false);
    assert.deepEqual(afterRestoreA.views['framework.v4.edgeSides'], { 'edge:1': [2, 0] });
    assert.deepEqual(readJsonFile(fileB, {}).views['framework.v4.hidden'], { 'src/other.c#Helper': true });
  } finally {
    fs.rmSync(dirA, { recursive: true, force: true });
    fs.rmSync(dirB, { recursive: true, force: true });
  }
});

test('串行队列里前一个任务失败不影响后续任务', async () => {
  const order = [];
  const failing = serializeWrite(() => {
    order.push(1);
    throw new Error('故意失败');
  });
  const following = serializeWrite(() => {
    order.push(2);
    return 'ok';
  });
  await assert.rejects(failing, /故意失败/);
  assert.equal(await following, 'ok');
  assert.deepEqual(order, [1, 2]);
});

test('prompt 参数：includeDrafts 为 true 才追加 --include-drafts', () => {
  const base = { issues: [1, 2], comments: ['a'], extra: '附加' };
  const off = loopPromptArgs({ ...base, includeDrafts: false });
  assert.deepEqual(off, ['prompt', '--json', '--issues', '1,2', '--comments', 'a', '--extra=附加']);
  assert.ok(!off.includes('--include-drafts'));
  assert.ok(!loopPromptArgs(base).includes('--include-drafts'), '未传时按 false 处理');

  const on = loopPromptArgs({ ...base, includeDrafts: true });
  assert.deepEqual(on, ['prompt', '--json', '--issues', '1,2', '--comments', 'a', '--extra=附加', '--include-drafts']);

  const empty = loopPromptArgs({ includeDrafts: true });
  assert.deepEqual(empty, ['prompt', '--json', '--extra=', '--include-drafts']);
});

test('prompt 参数保留 annotate 并拒绝非法输入', () => {
  const annotate = { fnIds: ['a.cpp:1-3'], allMissing: false, stale: true };
  const args = loopPromptArgs({ annotate });
  assert.equal(args.at(-1), `--annotate=${JSON.stringify(annotate)}`);
  assert.throws(() => loopPromptArgs(null), (error) => error instanceof HttpError && error.status === 400);
  assert.throws(() => loopPromptArgs({ includeDrafts: 'yes' }), (error) => error.status === 400);
  assert.throws(() => loopPromptArgs({ issues: [-1] }), (error) => error.status === 400);
});

test('launcher-reveal 只接受存在的绝对目录', () => {
  withTemp((dir) => {
    assert.equal(resolveRevealPath(dir), fs.realpathSync(dir));
    assert.throws(() => resolveRevealPath(''), (error) => error.status === 400);
    assert.throws(() => resolveRevealPath('relative/dir'), (error) => error.status === 400);
    assert.throws(() => resolveRevealPath(path.join(dir, 'nope')), (error) => error.status === 400);
    const file = path.join(dir, 'a.cpp');
    fs.writeFileSync(file, 'int f();', 'utf8');
    assert.throws(() => resolveRevealPath(file), (error) => error.status === 400, '文件不算目录');
    assert.throws(() => resolveRevealPath({ path: dir }), (error) => error.status === 400, '注入对象无效');
  });
});

test('本地 Origin 校验挡住跨站写操作', () => {
  const request = (headers) => ({ headers });
  assert.equal(isLocalOrigin(request({ host: 'localhost:1420' })), true, '没有 Origin 的同源请求允许');
  assert.equal(isLocalOrigin(request({ host: 'localhost:1420', origin: 'http://localhost:1420' })), true);
  assert.equal(isLocalOrigin(request({ host: '127.0.0.1:1420', origin: 'http://127.0.0.1:1420' })), true);
  assert.equal(isLocalOrigin(request({ host: 'localhost:1420', origin: 'http://evil.invalid' })), false);
  assert.equal(isLocalOrigin(request({ host: 'localhost:1420', origin: 'https://localhost:1420' })), true);
  assert.equal(isLocalOrigin(request({ host: 'localhost:1420', origin: 'http://localhost:9999' })), false, '同机不同端口视为跨站');
});
