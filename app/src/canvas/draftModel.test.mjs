import test from 'node:test';
import assert from 'node:assert/strict';
import * as calls from './draftModel.ts';
test('手动调用草稿去重、拒绝自身、可撤销且需求往返保留目标',()=>{
 const p={functions:[{id:'a#A',name:'A'},{id:'a#B',name:'B'}],edges:[]};
 const d=calls.callDraft(p,[],'a#A','a#B','bottom','top','call-1');
 assert.equal(d.kind,'add_call');assert.equal(d.fnId,'a#A');assert.equal(d.after,'a#B');
 assert.equal(calls.callDraft(p,[d],'a#A','a#B'),null);
 assert.equal(calls.callDraft({...p,edges:[{from:'a#A',to:'a#B',kind:'call'}]},[],'a#A','a#B'),null);
 assert.equal(calls.callDraft(p,[],'a#A','a#A'),null);
 assert.equal(calls.callDraft(p,[],'a#A','missing'),null);
 const need=calls.draftNeeds([d])[0];assert.equal(need.text,'让 A 调用 B');
 const restored=calls.needsToDrafts([need])[0];assert.equal(restored.fnId,'a#A');assert.equal(restored.after,'a#B');
 assert.ok(calls.callDraft(p,[],'a#A','a#B'));
});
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
test('自由卡片需求往返保留文字、尺寸、步骤锚点及附近函数',()=>{
 const ds=[{id:'card',kind:'free_card',text:'异常时记录日志',x:20,y:30,w:280,h:180},{id:'link',kind:'free_link',from:'card',to:'src/a.c#f:2'}];
 const p={functions:[{id:'src/a.c#f',name:'f',file:'src/a.c',line:10,endLine:30}],layout:{views:{}}};
 const ns=calls.draftNeeds(ds,p,{'src/a.c#f':[0,0]});
 assert.ok(ns[0].text.includes('异常时记录日志'));assert.ok(ns[0].text.includes('src/a.c:12'));assert.ok(ns[0].text.includes('附近函数'));
 const restored=calls.needsToDrafts(ns);assert.equal(restored[0].x,20);assert.equal(restored[0].text,'异常时记录日志');assert.equal(restored[1].to,'src/a.c#f:2');
});
test('issue 关闭后自由卡片转入归档，其他开放 issue 的卡片继续显示',()=>{
 const need=id=>({id,kind:'free_card',text:id,canvas:{id,kind:'free_card',text:id,x:0,y:0,w:280,h:160}});
 const out=calls.issueDrafts([{status:'closed',needs:[need('closed')]},{status:'cancelled',needs:[need('cancelled')]},{status:'in_progress',needs:[need('active')]}]);
 assert.deepEqual(out.pending.map(d=>d.id),['active']);assert.deepEqual(out.archived.map(d=>d.id),['closed','cancelled']);
});
