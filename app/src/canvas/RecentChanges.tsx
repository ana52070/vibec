import {useEffect,useRef,useState} from 'react';
import {api,type ChangedFn,type Commit,type Fn,type LoopState} from '../api';
type Change={commit:Commit;fn:ChangedFn};
export default function RecentChanges({fn,root,version,state,onOpen}:{fn:Fn;root:string;version:number;state?:LoopState|null;onOpen:(file:string,line:number)=>void}){
 const [changes,setChanges]=useState<Change[]>([]),[loading,setLoading]=useState(true),[error,setError]=useState(''),[selected,setSelected]=useState<Change|null>(null);
 const dialog=useRef<HTMLDialogElement>(null);
 useEffect(()=>{let live=true;setChanges([]);setLoading(true);setError('');setSelected(null);
  if(fn.hash==='draft'){setLoading(false);return;}
  void api.gitInfo().then(async info=>{
   const commits=info.commits.slice(0,12),found:Change[]=[];let cursor=0;
   const worker=async()=>{while(cursor<commits.length&&live){const commit=commits[cursor++],diff=await api.gitChanges(commit.sha),target=diff.functions.find(f=>f.id===fn.id);if(target)found.push({commit,fn:target});}};
   await Promise.all(Array.from({length:Math.min(2,commits.length)},worker));
   if(live)setChanges(found.sort((a,b)=>commits.indexOf(a.commit)-commits.indexOf(b.commit)).slice(0,3));
  }).catch(e=>{if(live)setError(String(e));}).finally(()=>{if(live)setLoading(false);});return()=>{live=false;};
 },[root,fn.id,fn.hash,state?.mainHead]);
 useEffect(()=>{if(selected)dialog.current?.showModal();},[selected]);
 const prs=state?.prs.filter(p=>p.touchedFunctions?.includes(fn.id))??[];
 return <>
  {prs.map(pr=><button className="fw-recent-row" key={pr.id} onClick={()=>window.dispatchEvent(new CustomEvent('vibec:open-pr',{detail:pr.id}))}>PR {pr.id} · {pr.title}</button>)}
  {changes.map(c=><button className="fw-recent-row" key={c.commit.sha} onClick={()=>setSelected(c)}><code>{c.commit.short}</code> {c.commit.subject}</button>)}
  {loading&&<p className="fw-ins-muted">正在查找函数最近的提交…</p>}
  {error&&<p role="alert">读取提交记录失败：{error}</p>}
  {!loading&&!error&&!changes.length&&!prs.length&&<p className="fw-ins-muted">最近 12 个提交内没有函数改动记录</p>}
  {selected&&<dialog ref={dialog} className="fw-commit-dialog" aria-label="函数提交改动" onCancel={()=>setSelected(null)}>
   <header><div><strong>{selected.commit.short} · {selected.commit.subject}</strong><p>{selected.commit.author} · {new Date(selected.commit.time*1000).toLocaleString()}</p></div><button aria-label="关闭提交改动" onClick={()=>setSelected(null)}>×</button></header>
   <div className="fw-commit-code"><section><h3>改动前</h3><pre>{selected.fn.old??'此提交新增函数'}</pre></section><section><h3>改动后</h3><pre>{selected.fn.new??'此提交删除函数'}</pre></section></div>
   <footer><button onClick={()=>{onOpen(fn.file,fn.line);setSelected(null);}}>定位当前源码</button></footer>
  </dialog>}
 </>;
}
