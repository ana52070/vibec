import test from 'node:test';
import assert from 'node:assert/strict';
import {draftNeeds, applyStepDrafts, reconcileColors, draftLocations} from './draftModel.ts';
const step=(id,text)=>({id,fnId:'src/a.c#f',text,offset:1,block:{line:2,kind:'stmt',code:'x++;'},children:[],calls:[],missing:false});
test('草稿生成需求保留稳定锚点、原文和新文',()=>{
 const d={id:'n1',kind:'modify',fnId:'src/a.c#f',stepKey:'src/a.c#f:1',before:'旧',after:'新',index:0};
 assert.deepEqual(draftNeeds([d])[0],{id:'n1',kind:'modify',fnId:d.fnId,stepKey:d.stepKey,before:'旧',after:'新',text:'f 第 1 步：「旧」→「新」'});
});
test('嵌套草稿改写、新增、删除与调整顺序保留原始 Block',()=>{
 const a=step('a','甲'), b=step('b','乙');
 const out=applyStepDrafts([a,b],[{id:'d1',kind:'modify',stepKey:'a',after:'改甲'},{id:'d2',kind:'move',stepKey:'b',index:0},{id:'d3',kind:'add',stepKey:'a',after:'加一步'}]);
 assert.deepEqual(out.map(s=>s.text),['乙','改甲','加一步']);assert.equal(out[1].block,a.block);assert.equal(out[1].before,'甲');assert.equal(out[2].draftKind,'add');
 assert.equal(applyStepDrafts([a],[{id:'d',kind:'delete',stepKey:'a'}])[0].draftKind,'delete');
});
test('位置变化保留草稿，新增容器不误报失位',()=>{
 assert.deepEqual(draftLocations([{id:'d',kind:'modify',fnId:'f',stepKey:'gone'},{id:'n',kind:'new_fn'}],[]),['d']);
});
test('对账映射按需求状态染色，缺失优先于已实现，多改标黄',()=>{
 const needs=[{id:'1',fnId:'f'},{id:'2',fnId:'f'},{id:'3',fnId:'g'}];
 assert.deepEqual(reconcileColors(needs,{items:[{needId:'1',status:'ok'},{needId:'2',status:'missing'},{needId:'3',status:'claimed_unverified'}],extra:['h']}),{f:'missing',g:'claimed_unverified',h:'extra'});
});

test('函数底部新增只插入根层，不复制到每个嵌套分支',()=>{
 const s=step('root','循环');s.children=[step('child','读取')];
 const out=applyStepDrafts([s],[{id:'tail',kind:'add',fnId:'src/a.c#f',after:'最后处理'}]);
 assert.deepEqual(out.map(s=>s.id),['root','tail']);assert.deepEqual(out[0].children.map(s=>s.id),['child']);
});

test('新容器独立于库函数，草稿调用和变量关系保留真实源码',async()=>{
 const {projectWithDrafts}=await import('./draftModel.ts');
 const p={functions:[{id:'lib.c#first',library:true,file:'lib.c'},{id:'src/a.c#f',name:'f',library:false,file:'src/a.c',globals:[],writes:[]}],globals:[],edges:[],threadMap:{roots:['src/a.c#f'],groups:{'src/a.c#f':['src/a.c#f']}}};
 const next=projectWithDrafts(p,[{id:'n',kind:'new_thread',name:'alarm_task',meta:{targetId:'src/a.c#alarm_task',file:'src/a.c'}},{id:'v',kind:'new_var',name:'g_new',meta:{fnIds:['src/a.c#f'],access:'write'}}]);
 assert.equal(next.functions.at(-1).library,false);assert.equal(next.functions.at(-1).file,'src/a.c');assert.ok(next.threadMap.roots.includes('src/a.c#alarm_task'));assert.deepEqual(next.functions[1].writes,['g_new']);assert.deepEqual(p.functions[1].writes,[]);
});

test('已提交需求重建移动位置和共享变量名称及关系',async()=>{
 const {needsToDrafts}=await import('./draftModel.ts');
 const ds=[{id:'m',kind:'move',fnId:'f',stepKey:'s',before:'步骤',index:0},{id:'v',kind:'new_var',fnId:'src/a.c#f',name:'g_new',meta:{fnIds:['src/a.c#f'],access:'write'}},{id:'d',kind:'del_var',name:'g_old'}];
 const rebuilt=needsToDrafts(draftNeeds(ds));assert.equal(rebuilt[0].index,0);assert.equal(rebuilt[1].name,'g_new');assert.equal(rebuilt[1].meta.access,'write');assert.equal(rebuilt[2].name,'g_old');
});
