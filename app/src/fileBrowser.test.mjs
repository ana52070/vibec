import test from 'node:test';
import assert from 'node:assert/strict';
import { buildChangeTree, changeMap } from './ExplorerTree.ts';
import { breadcrumbs, parsePatch, splitRows } from './fileViewModel.ts';
import { commitIdentity, agentIdentity, gitUserDisplayName } from './ui/avatarModel.ts';

test('变更树保留删除文件与祖先，暂存和工作区同一路径只计一次', () => {
  const changes = changeMap({staged:[{path:'crates/core/a.rs',status:'M',additions:2,deletions:1}],unstaged:[{path:'crates/core/a.rs',status:'M',additions:2,deletions:1},{path:'crates/old.rs',status:'D'},{path:'new.txt',status:'U'}]});
  const tree = buildChangeTree(['crates/core/a.rs','other.txt'], changes, true);
  assert.deepEqual(tree.map(x=>x.path), ['crates','new.txt']);
  assert.equal(tree[0].changeCount, 2);
  assert.equal(tree[0].children[0].changeCount, 1);
  assert.equal(changes.size, 3);
  assert.equal(buildChangeTree(['other.txt'], changes, false).at(-1).path,'other.txt');
});
test('面包屑统一路径分隔符，文件夹目标带末尾斜线', () => {
  assert.deepEqual(breadcrumbs('crates\\core/src/lib.rs'), [{label:'crates',path:'crates/',directory:true},{label:'core',path:'crates/core/',directory:true},{label:'src',path:'crates/core/src/',directory:true},{label:'lib.rs',path:'crates/core/src/lib.rs',directory:false}]);
  assert.deepEqual(breadcrumbs(''), []);
});
test('差异解析保留 hunk、旧新行号和无尾换行，双栏补齐删除/新增', () => {
  const rows = parsePatch('diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -3,2 +3,3 @@ fn\n same\n-old\n+new\n+extra\n\\ No newline at end of file\n');
  assert.equal(rows[0].kind,'hunk');
  assert.deepEqual(rows.slice(1,5).map(x=>[x.oldLine,x.newLine]),[[3,3],[4,null],[null,4],[null,5]]);
  const split=splitRows(rows);
  assert.equal(split[2].left.text,'old'); assert.equal(split[2].right.text,'new');
  assert.equal(split[3].left,null); assert.equal(split[3].right.text,'extra');
});
test('提交身份将 vibec 统一映射为 Git 用户，真实 AI 代理与其他 Git 作者保持不变', () => {
  assert.equal(agentIdentity('vibec').icon,'vibec');
  assert.deepEqual(commitIdentity({actor:'vibec',parents:['a','b']},'codex'),{actor:'user',label:'你'});
  assert.equal(commitIdentity({actor:'user'},'codex').actor,'user');
  assert.equal(commitIdentity({actor:'codex'},null).actor,'codex');
  assert.deepEqual(commitIdentity({actor:'vibec',parents:['a','b'],subject:'同步主干最新提交进 feat/1-test'}),{actor:'user',label:'你'});
  assert.deepEqual(gitUserDisplayName('vibec', undefined, '听风吹雨'), {avatarName:'听风吹雨',displayName:'听风吹雨'});
  assert.deepEqual(gitUserDisplayName('', 'vibec', '听风吹雨'), {avatarName:'听风吹雨',displayName:'听风吹雨'});
  assert.deepEqual(gitUserDisplayName('vibec', undefined, ''), {avatarName:'',displayName:'你'});
  assert.deepEqual(gitUserDisplayName('Alice', undefined, '听风吹雨'), {avatarName:'Alice',displayName:'Alice'});
});
