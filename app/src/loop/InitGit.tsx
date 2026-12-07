import { useEffect, useState } from 'react';
import { api, type InitPreview } from '../api';
import { Modal } from './PageParts';
import './pages.css';

const sizeText = (bytes: number) => bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(2)} MiB` : bytes >= 1024 ? `${(bytes / 1024).toFixed(1)} KiB` : `${bytes} B`;

type Initialize = (text: string, message: string, fingerprint: string) => Promise<boolean>;
export default function InitGit({ isRepo, hasCommits, initialize }: { isRepo: boolean; hasCommits: boolean; initialize: Initialize }) {
  const [open, setOpen] = useState(false);
  return <section className="loop-init-area"><div className="loop-init-card">
    <span className="loop-detail-kicker">开始循环 / 01</span>
    <h2>{hasCommits ? '为循环设置主干' : isRepo ? '准备第一次提交' : '为工程准备 Git'}</h2>
    {hasCommits ? <p>工程已有提交。循环需要 main 或 master 主干，请先在 Git 中设置主干分支，再刷新循环。</p> : <>
    <p>循环通过 Git 分支连接需求、AI 交付与验收。先建立初始提交，就可以新建 issue。</p>
    <p className="loop-muted">一键准备忽略规则与 main 分支，先预览文件，再确认提交。</p>
    <button className="btn-primary" onClick={() => setOpen(true)}>一键初始化 Git</button>
    </>}
  </div>{open && <InitDialog isRepo={isRepo} initialize={initialize} onClose={() => setOpen(false)} />}</section>;
}

function InitDialog({ isRepo, initialize, onClose }: { isRepo: boolean; initialize: Initialize; onClose: () => void }) {
  const [preview, setPreview] = useState<InitPreview | null>(null);
  const [draft, setDraft] = useState(''), [message, setMessage] = useState('初始工程');
  const [busy, setBusy] = useState(true), [error, setError] = useState('');
  useEffect(() => {
    let disposed = false;
    api.loopInitPreview().then(next => { if (!disposed) { setPreview(next); setDraft(next.gitignore); } })
      .catch(e => { if (!disposed) setError(String(e)); }).finally(() => { if (!disposed) setBusy(false); });
    return () => { disposed = true; };
  }, []);
  const dirty = preview !== null && preview.gitignore !== draft;
  const calculate = async () => {
    setBusy(true); setError('');
    try { const next = await api.loopInitPreview(preview ? draft : undefined); setPreview(next); setDraft(next.gitignore); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const confirm = async () => {
    if (!preview || preview.warnings.length || dirty || busy || !message.trim()) return;
    setBusy(true); setError('');
    try { if (await initialize(draft, message, preview.fingerprint)) onClose(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  return <Modal title="预览初始提交" wide onClose={() => { if (!busy) onClose(); }}>
    <div className="loop-init-dialog">
      <p>分支 <strong>main</strong>{isRepo ? ' · 当前空仓库的未出生分支将设为 main。' : ' · 确认后创建 Git 仓库。'}</p>
      {error && <p className="loop-bad" role="alert">{error}</p>}
      {!preview ? <p role="status">{busy ? '正在识别工程并计算文件…' : '预览未完成，请重新计算。'}</p> : <>
        {preview.warnings.map(w => <p key={w} className="loop-bad" role="alert">{w}</p>)}
        <div className="loop-init-grid">
          <label className="loop-init-ignore">.gitignore · {preview.appended ? '追加缺失规则（保留原文，可编辑完整内容）' : '新建（可编辑）'}
            <textarea aria-label=".gitignore 内容" rows={17} value={draft} disabled={busy} onChange={e => setDraft(e.target.value)} spellCheck={false} />
          </label>
          <section className="loop-init-files" aria-label="将提交文件">
            <h3>将提交文件</h3>
            <div className="loop-init-stats"><strong>{preview.files}<small>个文件</small></strong><strong>{sizeText(preview.bytes)}<small>总大小</small></strong></div>
            <p className="loop-muted">体积最大的前 10 个文件 · 包含 .gitignore 草稿</p>
            {dirty && <p className="loop-bad" role="status">规则已修改，请重新计算后确认。</p>}
            <ol>{preview.largest.map(file => <li key={file.path} className={file.size > 5 * 1024 * 1024 ? 'loop-bad' : ''}><span>{file.path}</span><span>{sizeText(file.size)}{file.size > 5 * 1024 * 1024 && <small>超过 5 MiB</small>}</span></li>)}</ol>
          </section>
        </div>
        <label>提交说明<input aria-label="提交说明" value={message} disabled={busy} onChange={e => setMessage(e.target.value)} /></label>
      </>}
      <div className="loop-dialog-actions"><button disabled={busy} onClick={onClose}>取消</button><button disabled={busy} onClick={() => void calculate()}>重新计算</button><button className="btn-primary" disabled={busy || !preview || !!preview.warnings.length || dirty || !!error || !message.trim()} onClick={() => void confirm()}>{busy ? '正在处理…' : '确认并创建初始提交'}</button></div>
    </div>
  </Modal>;
}
