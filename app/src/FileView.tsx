import { forwardRef, useEffect, useMemo, useState } from 'react';
import Editor, {type EditorHandle, type EditorProps} from './Editor';
import {api} from './api';
import {breadcrumbs, parsePatch, splitRows, type DiffRow} from './fileViewModel';
import './fileBrowser.css';

const FileView=forwardRef<EditorHandle,EditorProps & {onReveal:(rel:string)=>void}>(function FileView({onReveal,...props},ref) {
  const [mode,setMode]=useState<'source'|'diff'>('source');
  const [layout,setLayout]=useState<'unified'|'split'>(()=>localStorage.getItem('vibec.diff.layout')==='split'?'split':'unified');
  const [patch,setPatch]=useState(''),[error,setError]=useState(''),[changed,setChanged]=useState(false),[deleted,setDeleted]=useState(false),[dirty,setDirty]=useState(false);
  useEffect(()=>{
    let alive=true;
    const refresh=async()=>{
      try {
        const status=await api.gitStatus();
        const files=[...status.staged,...status.unstaged].filter(c=>c.path===props.rel);
        const content=files.length ? await api.gitFilePatch(props.rel) : '';
        if(alive){setPatch(content);setChanged(files.length>0);setDeleted(files.some(c=>c.status==='D'));setError('');}
      } catch(e){if(alive)setError(String(e));}
    };
    void refresh();const timer=window.setInterval(refresh,4000);
    window.addEventListener('vibec:file-saved',refresh);
    return ()=>{alive=false;clearInterval(timer);window.removeEventListener('vibec:file-saved',refresh);};
  },[props.rel,props.version,props.project.root]);
  const rows=useMemo(()=>parsePatch(patch),[patch]);
  const pairs=useMemo(()=>splitRows(rows),[rows]);
  const diff=mode==='diff' || deleted;
  const cell=(row:DiffRow|null,side:'old'|'new')=><div className={`file-diff-cell file-diff-${row?.kind ?? 'empty'}`}><span className="file-line-number">{side==='old'?row?.oldLine:row?.newLine}</span><code>{row?.text ?? ''}</code></div>;
  return <div className="file-view">
    <div className="file-view-head"><nav className="file-breadcrumbs" aria-label="文件路径">{breadcrumbs(props.rel).map((p,i)=><span key={p.path}>{i>0 && <span className="file-path-separator" aria-hidden="true">›</span>}<button aria-current={p.directory?undefined:'page'} title={`在文件树中定位 ${p.path}`} onClick={()=>onReveal(p.path)}>{p.label}</button></span>)}</nav>
      {changed && <div className="file-segments" role="group" aria-label="文件视图"><button aria-pressed={!diff} disabled={deleted} onClick={()=>setMode('source')}>源码</button><button aria-pressed={diff} onClick={()=>setMode('diff')}>差异</button></div>}
      {diff && <div className="file-segments" role="group" aria-label="差异布局">{(['unified','split'] as const).map(value=><button key={value} aria-pressed={layout===value} onClick={()=>{setLayout(value);localStorage.setItem('vibec.diff.layout',value);}}>{value==='unified'?'行内':'并排'}</button>)}</div>}
    </div>
    <div className="file-source" style={{display:diff?'none':undefined}}><Editor {...props} ref={ref} onDirty={(rel,value)=>{setDirty(value);props.onDirty(rel,value);}}/></div>
    {diff && <section className="file-diff" aria-label={`${props.rel} ${layout==='unified'?'行内':'并排'}差异`}>
      <div className="file-diff-caption">HEAD → 已保存的工作区{dirty?' · 编辑器有未保存修改，保存后更新差异':''}{deleted?' · 文件已删除':''}</div>
      {error && <div role="alert" className="file-diff-error">{error}</div>}
      {!error && !rows.length && <div className="file-diff-caption">{patch.includes('Binary')?'二进制文件内容已变化':patch?'文件属性发生变化，无文本行差异':'没有文本差异'}</div>}
      {layout==='unified'?<div className="file-diff-unified">{rows.map((r,i)=><div key={i} className={`file-diff-row file-diff-${r.kind}`}><span className="file-line-number">{r.oldLine}</span><span className="file-line-number">{r.newLine}</span><span className="file-line-sign">{r.kind==='add'?'+':r.kind==='delete'?'−':''}</span><code>{r.text}</code></div>)}</div>:
        <div className="file-diff-split"><div className="file-diff-column-head">HEAD</div><div className="file-diff-column-head">工作区</div>{pairs.map((pair,i)=>pair.left?.kind==='hunk' || pair.left?.kind==='note'?<div key={i} className={`file-diff-wide file-diff-${pair.left.kind}`}><code>{pair.left.text}</code></div>:<div className="file-diff-pair" key={i}>{cell(pair.left,'old')}{cell(pair.right,'new')}</div>)}</div>}
    </section>}
  </div>;
});
export default FileView;
