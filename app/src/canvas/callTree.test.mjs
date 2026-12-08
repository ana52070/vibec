import test from 'node:test';
import assert from 'node:assert/strict';
import { buildCallForest, isSmallTool, SMALL_TOOL_MAX_PROJECT_CALLS, layoutTree, layoutForest, protectedFunctionIds, instanceCallEdge, CARD_WIDTH, CHAIN_GAP_X, CHAIN_GAP_Y, DEFAULT_CARD_HEIGHT } from './callTree.ts';
import ELK from 'elkjs/lib/elk.bundled.js';

const fn=(id,more={})=>({id,name:id,qual:id,file:'src/a.cpp',line:1,endLine:10,library:false,writes:[],globals:[],fields:[],annotation:null,...more});
const project=(functions,pairs,roots=['main'])=>({functions,edges:pairs.map(([from,to])=>({from,to,kind:'call'})),threadMap:{roots,groups:{}},globals:[],findings:[]});
const opts={protectedIds:new Set(['a','b','shared','tail','check'])};

test('PR 改动、草稿目标、共享变量使用者和需求均阻止工具收起',()=>{
 const ids=protectedFunctionIds(['pr'],[{fnId:'draft',after:'callee',meta:{targetId:'new',fnIds:['user']}}],[{fnId:'need',after:'needTarget'}]);
 assert.deepEqual([...ids].sort(),['callee','draft','need','needTarget','new','pr','user']);
});
test('手动连线设置映射到新生成的本地调用实例，而非其它树的目标主卡',()=>{
 const p=project(['main','task','a','b'].map(x=>fn(x)),[['main','a'],['task','b'],['a','b']],['main','task']);
 const forest=buildCallForest(p,opts),a=forest.nodes.find(n=>n.fn.id==='a');
 const edge=instanceCallEdge(forest,a.id,'b');assert.ok(edge);
 const b=forest.nodes.find(n=>n.id===edge.to);assert.equal(b.tree,'main');
 assert.equal(instanceCallEdge(forest,a.id,'missing'),undefined);
});

test('小工具只收起无项目调用且无共享写入的非入口叶子，PR、草稿、needs 保留独立卡',()=>{
 const p=project([fn('main'),fn('leaf'),fn('writer',{writes:['state']}),fn('library',{library:true})],[['main','leaf'],['leaf','library']]);
 assert.equal(SMALL_TOOL_MAX_PROJECT_CALLS,0);
 assert.equal(isSmallTool(p.functions[1],p,new Set()),true);
 for(const id of ['main','writer','library'])assert.equal(isSmallTool(p.functions.find(f=>f.id===id),p,new Set()),false);
 assert.equal(isSmallTool(p.functions[1],p,new Set(['leaf'])),false);
 p.edges.push({from:'leaf',to:'writer',kind:'call'});
 assert.equal(isSmallTool(p.functions[1],p,new Set()),false);
});
test('折叠工具保留调用顺序，展开后按调用顺序进入顺序链，收回后删除边',()=>{
 const p=project([fn('main'),fn('step1'),fn('toolA'),fn('step2')],[['main','step1'],['main','toolA'],['main','step2']]);
 const folded=buildCallForest(p,{protectedIds:new Set(['step1','step2']),callOrder:{main:['step1','toolA','step2']}});
 assert.equal(folded.nodes.length,3);
 assert.deepEqual(folded.nodes[0].tools.map(f=>f.id),['toolA']);
 assert.deepEqual(folded.edges.map(e=>`${e.kind}:${e.from.split('@')[0]}->${e.to.split('@')[0]}`),['call:main->step1','then:step1->step2']);
 const expanded=buildCallForest(p,{protectedIds:new Set(['step1','step2']),expandedTools:new Set(['toolA']),callOrder:{main:['step1','toolA','step2']}});
 assert.equal(expanded.nodes.length,4);
 assert.deepEqual(expanded.edges.map(e=>`${e.kind}:${e.from.split('@')[0]}->${e.to.split('@')[0]}`),['call:main->step1','then:step1->toolA','then:toolA->step2']);
 assert.equal(buildCallForest(p).edges.length,0);
});
test('共用函数每个调用位置独立建卡，引用卡不重复子树，所有边留在所属树',()=>{
 const p=project(['main','task','a','shared','tail'].map(x=>fn(x)),[['main','a'],['a','shared'],['shared','tail'],['task','shared']],['main','task']);
 const forest=buildCallForest(p,opts),copies=forest.nodes.filter(n=>n.fn.id==='shared');
 assert.equal(copies.length,2);assert.equal(copies[0].reference,false);assert.equal(copies[1].reference,true);
 assert.equal(copies[1].primaryId,copies[0].id);
 assert.equal(forest.edges.filter(e=>e.from===copies[1].id).length,0);
 const byId=new Map(forest.nodes.map(n=>[n.id,n]));
 for(const edge of forest.edges)assert.equal(byId.get(edge.from).tree,byId.get(edge.to).tree);
 assert.equal(forest.nodes.filter(n=>n.fn.id==='tail').length,1);
});
test('同一调用者内多次调用同一函数只保留首次出现的一张卡，不同调用者才生成引用卡',()=>{
 const p=project(['main','a','b','check'].map(x=>fn(x)),[['main','a'],['main','check'],['main','check'],['main','b'],['a','check']]);
 const forest=buildCallForest(p,{...opts,callOrder:{main:['check','a','check','b','check']}});
 assert.deepEqual(forest.nodes.filter(n=>n.tree==='main').map(n=>n.fn.id),['main','check','a','check','b']);
 const checks=forest.nodes.filter(n=>n.fn.id==='check');
 assert.equal(checks.length,2);
 assert.equal(checks[0].reference,false);
 assert.equal(checks[1].reference,true);
 assert.equal(checks[1].primaryId,checks[0].id);
 assert.equal(forest.edges.filter(e=>e.from===forest.nodes[0].id&&e.to===checks[0].id&&e.kind==='call').length,1);
});
test('同一调用者内重复调用去重保留首次顺序且调用顺序优先于 edges 顺序',()=>{
 const p=project(['main','a','b'].map(x=>fn(x)),[['main','a'],['main','b']]);
 const forest=buildCallForest(p,{...opts,callOrder:{main:['b','a','b']}});
 assert.deepEqual(forest.nodes.slice(1).map(n=>n.fn.id),['b','a']);
 assert.equal(new Set(forest.nodes.map(n=>n.id)).size,3);
 assert.equal(forest.nodes.at(-1).reference,false);
});
test('插入无关兄弟不改变已有调用实例身份和手动布局键',()=>{
 const p=project(['main','a','b'].map(x=>fn(x)),[['main','a'],['main','b']]);
 const first=buildCallForest(p,{...opts,callOrder:{main:['a','b','a']}});
 const reordered=buildCallForest(p,{...opts,callOrder:{main:['b','a','a']}});
 assert.deepEqual(first.nodes.filter(n=>n.fn.id==='a').map(n=>n.id),reordered.nodes.filter(n=>n.fn.id==='a').map(n=>n.id));
});
test('递归用本地引用终止，孤立函数与多个入口均有自己的树',()=>{
 const p=project(['main','a','b','orphan'].map(x=>fn(x)),[['main','a'],['a','b'],['b','a']]);
 const forest=buildCallForest(p,opts);
 assert.equal(forest.nodes.filter(n=>n.fn.id==='a').length,2);
 assert.equal(forest.nodes.filter(n=>n.fn.id==='a'&&n.reference).length,1);
 assert.equal(forest.trees.length,2);
});
test('筛选和缩略图可见函数不会因工具折叠消失',()=>{
 const p=project(['main','a','b','outside'].map(x=>fn(x)),[['main','a'],['a','b'],['b','outside']]);
 const forest=buildCallForest(p,{visibleIds:new Set(['main','a','b']),protectedIds:new Set(['b'])});
 assert.deepEqual([...new Set(forest.nodes.map(n=>n.fn.id))].sort(),['a','b','main']);
});
test('顺序链连线语义：F→首子一条 call 边，兄弟间为 then 边，无跨树边',()=>{
 const p=project(
  ['main','first','second','third','sub1','sub2','task','t1'].map(x=>fn(x)),
  [['main','third'],['main','first'],['main','second'],['second','sub1'],['second','sub2'],['task','t1'],['task','sub1']],
  ['main','task'],
 );
 const forest=buildCallForest(p,{
  protectedIds:new Set(['first','second','third','sub1','sub2','t1']),
  callOrder:{main:['first','second','third'],second:['sub1','sub2']},
 });
 const mainId=forest.nodes.find(n=>n.fn.id==='main').id;
 const mainOut=forest.edges.filter(e=>e.from===mainId);
 assert.equal(mainOut.length,1);
 assert.equal(mainOut[0].kind,'call');
 assert.equal(forest.nodes.find(n=>n.id===mainOut[0].to).fn.id,'first');
 const thenEdges=forest.edges.filter(e=>e.kind==='then'&&e.parent===mainId);
 assert.deepEqual(thenEdges.map(e=>[forest.nodes.find(n=>n.id===e.from).fn.id,forest.nodes.find(n=>n.id===e.to).fn.id]),[['first','second'],['second','third']]);
 const treeOf=new Map(forest.nodes.map(n=>[n.id,n.tree]));
 for(const edge of forest.edges)assert.equal(treeOf.get(edge.from),treeOf.get(edge.to));
});
test('确定性 tidy-tree：兄弟按调用顺序自上而下、首子顶对齐、子树不重叠、多树装箱比例协调且路由正交',async()=>{
 const p=project(
  ['main','b','a','b1','b2','b3','b2a','b2b','shared','task','t1','t2','isr','i1'].map(x=>fn(x)),
  [['main','a'],['main','b'],['b','b1'],['b','b2'],['b','b3'],['b2','b2a'],['b2','b2b'],['a','shared'],['task','shared'],['task','t1'],['task','t2'],['isr','i1']],
  ['main','task','isr'],
 );
 const allIds=new Set(p.functions.map(f=>f.id));
 const forest=buildCallForest(p,{protectedIds:allIds,callOrder:{main:['b','a'],b:['b1','b2','b3'],b2:['b2a','b2b']}});
 const treeLayout=layoutTree(forest,'main',{});
 const mainNode=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='main');
 const bNode=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='b');
 const aNode=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='a');
 const b1Node=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='b1');
 const b2bNode=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='b2b');
 const b3Node=forest.nodes.find(n=>n.tree==='main'&&n.fn.id==='b3');
 // 首子 b 与 main 顶部对齐，置于右侧
 assert.equal(treeLayout.positions[bNode.id][0],treeLayout.positions[mainNode.id][0]+CARD_WIDTH+CHAIN_GAP_X);
 assert.equal(treeLayout.positions[bNode.id][1],treeLayout.positions[mainNode.id][1]);
 // b 的首子 b1 与 b 顶部对齐，置于 b 右侧
 assert.equal(treeLayout.positions[b1Node.id][0],treeLayout.positions[bNode.id][0]+CARD_WIDTH+CHAIN_GAP_X);
 assert.equal(treeLayout.positions[b1Node.id][1],treeLayout.positions[bNode.id][1]);
 // 兄弟 a 与 b 同列，且位于 b 整棵子树下方（包括 b2b 和 b3）
 assert.equal(treeLayout.positions[aNode.id][0],treeLayout.positions[bNode.id][0]);
 assert.ok(treeLayout.positions[aNode.id][1]>=treeLayout.positions[b3Node.id][1]+DEFAULT_CARD_HEIGHT+CHAIN_GAP_Y);
 assert.ok(treeLayout.positions[aNode.id][1]>=treeLayout.positions[b2bNode.id][1]+DEFAULT_CARD_HEIGHT+CHAIN_GAP_Y);

 // 完整多树装箱 + 路由验证
 const result=await layoutForest(new ELK(),forest,{});
 for(let i=0;i<forest.nodes.length;i++)for(let j=i+1;j<forest.nodes.length;j++){
  const pa=result.positions[forest.nodes[i].id],pb=result.positions[forest.nodes[j].id];
  assert.ok(pa[0]+CARD_WIDTH<=pb[0]||pb[0]+CARD_WIDTH<=pa[0]||pa[1]+DEFAULT_CARD_HEIGHT<=pb[1]||pb[1]+DEFAULT_CARD_HEIGHT<=pa[1]);
 }
 for(let i=0;i<result.trees.length;i++)for(let j=i+1;j<result.trees.length;j++){
  const t1=result.trees[i],t2=result.trees[j];
  assert.ok(t1.x+t1.width+64<=t2.x||t2.x+t2.width+64<=t1.x||t1.y+t1.height+64<=t2.y||t2.y+t2.height+64<=t1.y);
 }
 const maxX=Math.max(...result.trees.map(t=>t.x+t.width)),maxY=Math.max(...result.trees.map(t=>t.y+t.height));
 assert.ok(maxX/maxY>0.6&&maxX/maxY<3.0,`aspect=${(maxX/maxY).toFixed(2)}`);
 for(const points of Object.values(result.routes))for(let i=1;i<points.length;i++)assert.ok(points[i].x===points[i-1].x||points[i].y===points[i-1].y);
 assert.equal(Object.keys(result.routes).length,forest.edges.length);
});
test('唯一函数卡片模式共享函数只出现一次，引用连线仍指向主卡且布局不重叠',async()=>{
 const {buildCallForest,layoutForest}=await import('./callTree.ts');
 const functions=['main','a','b','shared'].map(id=>({id,name:id,library:false,writes:[],globals:[],threadEntry:false}));
 const p={functions,edges:[['main','a'],['main','b'],['a','shared'],['b','shared']].map(([from,to])=>({from,to,kind:'call'})),threadMap:{roots:['main'],groups:{main:functions.map(f=>f.id)}}};
 const g=buildCallForest(p,{protectedIds:new Set(functions.map(f=>f.id)),uniqueFunctions:true});
 assert.equal(g.nodes.length,4);assert.equal(new Set(g.nodes.map(n=>n.fn.id)).size,4);
 const target=g.nodes.find(n=>n.fn.id==='shared');assert.equal(g.edges.filter(e=>e.to===target.id).length,2);
 g.nodes.find(n=>n.fn.id==='main').width=700;
 const laid=await layoutForest(null,g,{});const main=g.nodes.find(n=>n.fn.id==='main'),a=g.nodes.find(n=>n.fn.id==='a');
 assert.ok(laid.positions[a.id][0]>=laid.positions[main.id][0]+700);
});
