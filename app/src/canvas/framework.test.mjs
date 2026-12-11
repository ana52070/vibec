import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lodForZoom } from './lod.ts';
import { blockSteps, frameworkModel, placeFramework, routeCall, variableAccess, variableAccessSteps, stepWindow, entryLabel, FRAMEWORK_VIEW, callOwners, functionSummary, hoverHighlights, orderedCallIds, BOX_WIDTH } from './frameworkModel.ts';
const fn = (id, more={}) => ({id,name:id,qual:id,file:'a.c',line:10,endLine:40,library:false,globals:[],writes:[],fields:[],status:'missing',annotation:null,...more});
const project = (functions, edges=[]) => ({functions,edges,threadMap:{roots:['main','task'],groups:{main:['main','a','b'],task:['task']},edges:[]},globals:[],classes:[],layout:{views:{}},findings:[]});

test('共享变量读边包括循环和条件头，不因带有子步骤而遗漏',()=>{
 const steps=blockSteps(fn('main'),[{kind:'loop',line:12,endLine:16,code:'for (const auto& dep : kDeps)',body:[{kind:'stmt',line:13,endLine:13,code:'print(dep);'}]},{kind:'if',line:18,endLine:20,code:'if (kDeps[0].available)',body:[{kind:'stmt',line:19,endLine:19,code:'ready = true;'}]}]);
 assert.deepEqual(variableAccessSteps(steps,'kDeps').map(a=>[a.step.id,a.read,a.write]),[['main:2',true,false],['main:8',true,false]]);
});
test('步骤以函数首行偏移取白话，嵌套步骤保留稳定 ID 和分支',()=>{
 const f=fn('a',{annotation:{blocks:{'2':'温度超限？','3':'启动报警'}}});
 const steps=blockSteps(f,[{kind:'if',line:12,endLine:16,code:'if (t > 4)',cond:'t > 4',branches:[{label:'是',blocks:[{kind:'call',line:13,endLine:13,code:'alarm();',calls:['alarm']}]}]}]);
 assert.equal(steps[0].id,'a:2'); assert.equal(steps[0].text,'温度超限？');assert.equal(steps[0].children[0].id,'a:3');assert.equal(steps[0].children[0].branch,'是');
 assert.equal(steps[0].children[0].missing,false);assert.deepEqual(steps[0].children[0].calls,['alarm']);
 assert.equal(blockSteps(f,[{kind:'loop',line:20,endLine:23,code:'while(1){}',cond:'1'}])[0].missing,true);
});
test('线程列与一层展开、过滤和焦点一跳子图均排除库函数',()=>{
 const p=project([fn('main'),fn('task'),fn('a'),fn('b'),fn('lib',{library:true})],[{from:'main',to:'a',kind:'call'},{from:'a',to:'b',kind:'call'},{from:'main',to:'lib',kind:'call'}]);
 const m=frameworkModel(p); assert.equal(m.functions.length,4);assert.deepEqual([...m.expanded].sort(),['a','main','task']);
 assert.deepEqual(frameworkModel(p,{focusIds:['a']}).functions.map(f=>f.id).sort(),['a','b','main']);
 assert.deepEqual(frameworkModel(p,{threads:['task']}).functions.map(f=>f.id),['main','a','b','task']);
});
test('布局入口置顶、容器互不重叠，持久化坐标优先',()=>{
 const m=frameworkModel(project([fn('b'),fn('main'),fn('a'),fn('task')],[{kind:'call',from:'main',to:'a'}]));
 const pos=placeFramework(m,new Map([['main',220],['a',180]]),{task:[900,100]});
 assert.ok(pos.main[0]<pos.a[0]);assert.ok(pos.a[0]>=pos.main[0]+BOX_WIDTH+40);assert.deepEqual(pos.task,[900,100]);
});

test('调用链在右侧或下方展开，递归环只保留一张卡片',()=>{
 const m=frameworkModel(project([fn('main'),fn('a'),fn('b')],[{kind:'call',from:'main',to:'a'},{kind:'call',from:'a',to:'b'},{kind:'call',from:'b',to:'a'}]));
 const pos=placeFramework(m,new Map());assert.equal(Object.keys(pos).length,3);
 assert.ok(pos.a[0]>pos.main[0]||pos.a[1]>pos.main[1]);assert.ok(pos.b[0]>pos.a[0]||pos.b[1]>pos.a[1]);
});

test('长函数默认六步，折叠计数对应隐藏顶层步骤，展开保留全部',()=>{
 const steps=blockSteps(fn('main'),Array.from({length:11},(_,i)=>({kind:'stmt',line:10+i,endLine:10+i,code:`step${i}();`})));
 const folded=stepWindow(steps,false);assert.equal(folded.steps.length,6);assert.equal(folded.hidden,5);
 assert.equal(stepWindow(steps,true).steps.length,11);assert.equal(stepWindow(steps,true).hidden,0);
 assert.equal(stepWindow(steps.slice(0,6),false).hidden,0);
});
test('筛选线程不改变函数的世界坐标，拖动不会串到另一线程列',()=>{
 const p=project([fn('main'),fn('task')]);
 assert.deepEqual(placeFramework(frameworkModel(p,{threads:['task']}),new Map()).task,placeFramework(frameworkModel(p),new Map()).task);
});
test('直角路由绕开中间容器，所有线段保持水平或竖直',()=>{
 const box={x:180,y:0,width:100,height:160};const ps=routeCall({x:100,y:40},{x:400,y:40},[box],1,-1,0);
 assert.deepEqual(ps[0],{x:100,y:40});assert.deepEqual(ps.at(-1),{x:400,y:40});
 for(let i=1;i<ps.length;i++){const a=ps[i-1],b=ps[i];assert.ok(a.x===b.x||a.y===b.y);assert.ok(!(a.y===b.y && a.y>0&&a.y<160&&Math.max(a.x,b.x)>180&&Math.min(a.x,b.x)<280));assert.ok(!(a.x===b.x && a.x>180&&a.x<280&&Math.max(a.y,b.y)>0&&Math.min(a.y,b.y)<160));}
});
test('展开步骤连向右侧目标时保持水平，不绕到目标底部',()=>{
 const points=routeCall({x:400,y:250},{x:900,y:280},[],650,{x:1,y:0},{x:-1,y:0});
 assert.ok(points.every(p=>p.y===250||p.y===280));
 assert.equal(Math.max(...points.map(p=>p.y)),280);
});
test('LOD zoom thresholds & thread color preservation',()=>{
 const caller={id:'caller',x:0,y:0,width:224,height:120};
 const target={id:'target',x:300,y:0,width:224,height:120};
 const ps=routeCall({x:224,y:60},{x:300,y:60},[caller,target],262,{x:1,y:0},{x:-1,y:0},0,false,['caller','target']);
 assert.ok(ps.every(p=>p.y===60));
 assert.equal(lodForZoom(0.10),'minimal');
 assert.equal(lodForZoom(0.22),'compact');
 assert.equal(lodForZoom(0.35),'full');
 assert.equal(lodForZoom(0.65),'full');
 const css=readFileSync(new URL('./framework.css',import.meta.url),'utf8');
 assert.equal(/\.framework\.lod-(?:minimal|compact)[^{]*\.fw-box[^{]*\{[^}]*background\s*:/.test(css),false);
 assert.equal(/\.framework\.lod-(?:minimal|compact)[^{]*\.fw-box[^{]*\{[^}]*border-color\s*:/.test(css),false);
});
test('步骤读写依据代码标识符和赋值，复合赋值同时读写，字符串不冒充变量',()=>{
 assert.deepEqual(variableAccess('g += 1;', 'g'),{read:true,write:true});
 assert.deepEqual(variableAccess('g = value;', 'g'),{read:false,write:true});
 assert.deepEqual(variableAccess('printf("g"); longer_g();', 'g'),{read:false,write:false});
 assert.deepEqual(variableAccess('x = g;', 'g'),{read:true,write:false});
});

test('一句话作用保留首句，按中英文宽度截断且不拆分字符',()=>{
 assert.equal(functionSummary('初始化设备。然后启动任务。'),'初始化设备。');
 assert.equal(functionSummary('Load devices. Start tasks.'),'Load devices.');
 assert.equal(functionSummary(''), '缺说明');
 assert.equal(functionSummary('串口支持 T? 回报温度。随后休眠。'),'串口支持 T? 回报温度。');
 assert.equal(functionSummary('测'.repeat(40)), '测'.repeat(30)+'…');
 assert.equal(functionSummary('a'.repeat(80)), 'a'.repeat(60)+'…');
});
test('展开卡片按高度避让，收起后恢复自动布局',()=>{
 const p=project([fn('main'),...Array.from({length:5},(_,i)=>fn('f'+i))],Array.from({length:5},(_,i)=>({kind:'call',from:'main',to:'f'+i})));
 const m=frameworkModel(p),small=placeFramework(m,new Map()),large=placeFramework(m,new Map([['f0',600]]));
 for(const f of m.functions){if(f.id==='f0')continue;const [x,y]=large[f.id],[u,v]=large.f0;assert.ok(x+BOX_WIDTH+20<=u||u+BOX_WIDTH+20<=x||y+72+20<=v||v+600+20<=y);}
 assert.deepEqual(placeFramework(m,new Map()),small);
});

test('悬停高亮只包含直接调用邻居',()=>{
 const edges=[{kind:'call',from:'a',to:'b'},{kind:'call',from:'c',to:'a'},{kind:'call',from:'b',to:'d'},{kind:'read',from:'a',to:'g:x'},{kind:'call',from:'a',to:'a'}];
 assert.deepEqual([...hoverHighlights(edges,'a')].sort(),['a','b','c']);
 assert.deepEqual([...hoverHighlights(edges,null)],[]);
});

test('保存坐标作为锚点优先保留，自动卡片避开后出现的锚点',()=>{
 const m=frameworkModel(project([fn('main'),fn('a')],[{kind:'call',from:'main',to:'a'}]));
 const pos=placeFramework(m,new Map(),{a:[32,54]});
 assert.deepEqual(pos.a,[32,54]);assert.ok(pos.main[0]>=32+BOX_WIDTH+20||pos.main[1]>=54+72+20);
});
test('八套固定线程色循环，主入口蓝色，中断保留橙色',()=>{
 const fs=[fn('main'),...Array.from({length:9},(_,i)=>fn('task'+i)),fn('USART_IRQHandler')],p=project(fs);
 p.threadMap.roots=fs.map(f=>f.id);p.threadMap.groups=Object.fromEntries(fs.map(f=>[f.id,[f.id]]));
 const m=frameworkModel(p);assert.deepEqual(m.colors.get('main'),['var(--fw-t0-bg)','var(--fw-t0-border)']);
 assert.deepEqual(m.colors.get('USART_IRQHandler'),['var(--fw-t4-bg)','var(--fw-t4-border)']);
 assert.ok(new Set(fs.map(f=>m.colors.get(f.id)[0])).size===8);
 assert.notDeepEqual(m.colors.get('task3'),m.colors.get('USART_IRQHandler'));
});

test('大工程的密集障碍使用有界直角路由，避免网格搜索阻塞交互',()=>{
 const boxes=Array.from({length:613},(_,i)=>({x:180,y:i*180,width:100,height:160}));
 const start=performance.now(),points=routeCall({x:100,y:40},{x:400,y:40},boxes,250,1,-1);
 assert.ok(performance.now()-start<500);
 for(let i=1;i<points.length;i++)assert.ok(points[i].x===points[i-1].x||points[i].y===points[i-1].y);
 assert.ok(points.some(p=>p.y<0));
});

test('同名 main 用文件路径区分，旧布局坐标不进入新版视图',()=>{
 const fs=[fn('m1',{name:'main',file:'src/main.cpp'}),fn('m2',{name:'main',file:'tests/test_feature_flags.cpp'})];
 assert.equal(entryLabel(fs[1],fs),'main · tests/test_feature_flags.cpp');
 const p=project(fs);p.layout.views.framework={m1:[9000,9000]};p.layout.views['framework.v3']={m1:{positions:{m1:[8000,8000]},expanded:[],expandedTools:[]}};
 assert.equal(FRAMEWORK_VIEW,'framework.v4');
 assert.equal(p.layout.views[FRAMEWORK_VIEW],undefined);
 const pos=placeFramework(frameworkModel(p),new Map(),p.layout.views[FRAMEWORK_VIEW]);assert.ok(pos.m1[0]<1000);
});

test('共用函数的主连线属于 DFS 首个实际到达的调用者',()=>{
 const p=project([fn('main'),fn('a'),fn('shared')],[{kind:'call',from:'main',to:'a'},{kind:'call',from:'main',to:'shared'},{kind:'call',from:'a',to:'shared'}]);
 const owners=callOwners(frameworkModel(p));assert.equal(owners.get('shared'),'a');assert.equal(owners.get('a'),'main');assert.equal(owners.has('main'),false);
});

test('详情页调用列表按函数内首次调用行号排序并去重，支持嵌套分支与未加载回退',()=>{
 const p=project(
  [fn('main'),fn('parseAppArguments'),fn('loadConfigFile'),fn('printStartupBanner'),fn('extra')],
  [
   {kind:'call',from:'main',to:'printStartupBanner'},
   {kind:'call',from:'main',to:'extra'},
   {kind:'call',from:'main',to:'loadConfigFile'},
   {kind:'call',from:'main',to:'parseAppArguments'},
  ],
 );
 const steps=blockSteps(fn('main'),[
  {kind:'call',line:12,endLine:12,code:'parseAppArguments();',calls:['parseAppArguments']},
  {kind:'if',line:14,endLine:18,code:'if (ok)',cond:'ok',branches:[
   {label:'是',blocks:[{kind:'call',line:15,endLine:15,code:'loadConfigFile();',calls:['loadConfigFile']}]},
  ]},
  {kind:'call',line:20,endLine:20,code:'printStartupBanner();',calls:['printStartupBanner']},
  {kind:'call',line:22,endLine:22,code:'parseAppArguments();',calls:['parseAppArguments']},
 ]);
 assert.deepEqual(orderedCallIds('main',steps,p),['parseAppArguments','loadConfigFile','printStartupBanner','extra']);
 assert.deepEqual(orderedCallIds('main',[],p),['printStartupBanner','extra','loadConfigFile','parseAppArguments']);
});
