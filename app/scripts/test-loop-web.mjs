// 在临时仓库中验证真实 Vite → CLI → Rust 链路；不修改项目仓库的 refs。
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import net from 'node:net';
import { spawn, spawnSync } from 'node:child_process';
const workspace=path.resolve(import.meta.dirname,'../..');
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'vibec-loop-web-'));
const root=path.join(temp,'repo'),wt=path.join(temp,'wt');fs.mkdirSync(root);
const git=(cwd,args)=>{const r=spawnSync('git',['-C',cwd,...args],{encoding:'utf8',windowsHide:true});assert.equal(r.status,0,r.stderr);return r.stdout.trim();};
git(root,['init','-b','main']);git(root,['config','user.name','测试']);git(root,['config','user.email','test@example.com']);fs.writeFileSync(path.join(root,'a.cpp'),'int f(){return 1;}\n');git(root,['add','.']);git(root,['commit','-m','初始']);
const reserve=net.createServer();await new Promise(r=>reserve.listen(0,'127.0.0.1',r));const port=reserve.address().port;await new Promise(r=>reserve.close(r));
const server=spawn(process.execPath,[path.join(workspace,'app/node_modules/vite/bin/vite.js'),'--host','127.0.0.1','--port',String(port),'--strictPort'],{cwd:path.join(workspace,'app'),env:{...process.env,VIBEC_ROOT:root},windowsHide:true,stdio:['ignore','pipe','pipe']});
let output='';server.stdout.on('data',b=>output+=b);server.stderr.on('data',b=>output+=b);
const base=`http://127.0.0.1:${port}`;
const call=async(route,data)=>{const r=await fetch(base+'/__vibec/loop/'+route,data===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});const text=await r.text();assert.equal(r.status,200,text);return JSON.parse(text);};
try {
 let ready=false;for(let i=0;i<100;i++){try{const r=await fetch(base);if(r.ok){ready=true;break;}}catch{}await new Promise(r=>setTimeout(r,100));}assert.ok(ready,output);
 let st=await call('state');assert.equal(st.isRepo,true);
 st=await call('act',{type:'create_issue',title:'浏览器链路',slug:'web'});const feat=st.issues[0].branch;
 git(root,['worktree','add','-b','pr/1-web',wt,feat]);fs.writeFileSync(path.join(wt,'a.cpp'),'int f(){return 2;}\n');git(wt,['add','.']);git(wt,['commit','-m','修改']);
 st=await call('act',{type:'submit_pr',issueId:1,branch:'pr/1-web',title:'函数返回 2',sections:{what:'返回 2',why:'验证',principle:'a.cpp:1，1 到 2',impact:'函数调用方',verify:'自动验证'}});const pr=st.prs[0];assert.equal(pr.checkFindings,0);
 const changes=await call(`changes?prId=${pr.id}`);assert.equal(changes.functions[0].name,'f');assert.ok(changes.functions[0].new.includes('return 2'));
 const beforeCanvas=await call(`canvas?prId=${pr.id}&side=before`);assert.equal(beforeCanvas.commit,pr.baseCommit);
 const afterCanvas=await call(`canvas?prId=${pr.id}&side=after`);assert.equal(afterCanvas.commit,pr.head);
 assert.notEqual(beforeCanvas.project.functions[0].hash,afterCanvas.project.functions[0].hash);
 const canvasBlocks=await call(`canvas-blocks?${new URLSearchParams({prId:pr.id,side:'after',fnId:'a.cpp#f',commit:pr.head})}`);
 assert.ok(JSON.stringify(canvasBlocks).includes('return 2'));
 const file=await call(`file?prId=${pr.id}&rel=a.cpp`);assert.ok(file.old.includes('return 1'));
 const image=await call('save-image',{issueId:1,name:'证据.png',dataBase64:'aGVsbG8='});assert.equal(await call(`image?issueId=1&name=${image}`),'data:image/png;base64,aGVsbG8=');
 const prompt=await call('prompt',{issues:[1],comments:[],extra:'附加要求'});assert.ok(prompt.includes('pr submit'));assert.ok(prompt.includes('附加要求'));
 st=await call('act',{type:'merge_pr',prId:pr.id,expectedHead:pr.head});st=await call('act',{type:'set_tutorial',issueId:1,steps:[{do:'运行',expect:'2',fail:'1',source:'user'}]});
 st=await call('act',{type:'submit_uat',issueId:1,commit:st.issues[0].featHead,tutorialHash:st.uats[0].tutorialHash,verdict:'pass',steps:[{ok:true,note:'2',images:[image]}]});assert.equal(st.uats[0].valid,true);
 git(root,['worktree','remove',wt]);st=await call('act',{type:'merge_final',issueId:1});assert.equal(st.issues[0].status,'closed');assert.equal(st.uats[0].valid,true);assert.equal(git(root,['branch','--list','feat/*','pr/*']),'');
 const rejected=await fetch(base+'/__vibec/loop/act',{method:'POST',headers:{'Content-Type':'application/json','Origin':'http://other.invalid'},body:'{}'});assert.equal(rejected.status,403);
 console.log('通过：浏览器循环接口与 PR 提交画布、真实 PR、UAT、最终合并、跨站写入保护。');
} finally {
 if (server.exitCode === null && server.signalCode === null) {
  const exited = new Promise(resolve => server.once('exit', resolve));
  server.kill();
  await exited;
 }
 fs.rmSync(temp,{recursive:true,force:true});
}
