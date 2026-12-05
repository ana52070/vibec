import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import { createServer } from 'vite';

const base = await fs.mkdtemp(path.join(os.tmpdir(), 'vibec-menu-test-'));
const root = path.join(base, 'project');
let vite, server;
try {
  await fs.mkdir(path.join(root, '.vibec'), { recursive: true });
  await fs.mkdir(path.join(root, '.git'));
  await fs.mkdir(path.join(base, 'outside'));
  await fs.symlink(path.join(base, 'outside'), path.join(root, 'linked'), 'junction');
  await fs.symlink(path.join(root, '.git'), path.join(root, 'internal'), 'junction');
  process.env.VIBEC_ROOT = root;
  const { default: config } = await import('../vite.config.ts');
  vite = await createServer({ ...config, configFile: false, cacheDir: path.join(base, 'cache'), optimizeDeps: { noDiscovery: true, include: [] }, server: { middlewareMode: true }, appType: 'custom' });
  server = http.createServer(vite.middlewares);
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const url = `http://127.0.0.1:${server.address().port}/__vibec/`;
  const call = (op, data) => fetch(url + 'fs-' + op, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) });
  assert.equal((await fetch(url + 'fs-create-file', { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body: JSON.stringify({ rel: 'cross-origin' }) })).status, 415);
  assert.equal((await fetch(url + 'fs-create-file', { method: 'POST', headers: { 'Content-Type': 'application/json', Origin: 'https://other.example' }, body: JSON.stringify({ rel: 'cross-origin' }) })).status, 403);
  assert.equal((await call('create-dir', { rel: 'empty' })).status, 200, '应能创建空目录');
  assert.deepEqual(await (await fetch(url + 'dirs')).json(), ['empty/']);
  assert.equal((await call('create-file', { rel: 'empty/a.c' })).status, 200);
  assert.equal((await call('create-file', { rel: 'empty/a.c' })).status, 400);
  for (const rel of ['../escape', '.git/config', '.vibec/a', 'linked/a', 'internal/a', 'CON', 'bad.', 'a:b', '']) {
    assert.equal((await call('create-file', { rel })).status, 400, rel);
  }
  assert.equal((await call('rename', { from: 'empty', to: 'renamed' })).status, 200);
  assert.equal(await fs.readFile(path.join(root, 'renamed/a.c'), 'utf8'), '');
  assert.equal((await call('rename', { from: 'renamed', to: '.git' })).status, 400);
  assert.equal((await call('reveal', { rel: '' })).status, 200);
  assert.equal((await call('delete', { rel: 'renamed' })).status, 200);
  assert.deepEqual(await (await fetch(url + 'files')).json(), []);
  console.log('通过：空目录、创建、重名、非法路径、链接越界、内部目录、改名和回收站删除');
} finally {
  if (server) await new Promise(resolve => server.close(resolve));
  if (vite) await vite.close();
  await fs.rm(base, { recursive: true, force: true });
}
