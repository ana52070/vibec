// 任务 B 的独立开发入口：?loopdev=pr:1-1 或 ?loopdev=final:1。
import { useCallback, useEffect, useState } from 'react';
import { api, type LoopAction, type LoopState } from '../api';
import PrReview from './PrReview';
import FinalPr from './FinalPr';
import PromptDrawer from './PromptDrawer';
import type { LoopRoute } from './route';
import './pages.css';

export default function LoopDev() {
  const initial = new URLSearchParams(location.search).get('loopdev') ?? '';
  const [route, setRoute] = useState<LoopRoute>(() => initial.startsWith('pr:') ? { page: 'pr', prId: initial.slice(3) } : initial.startsWith('final:') ? { page: 'final', issueId: Number(initial.slice(6)) } : { page: 'home' });
  const [state, setState] = useState<LoopState | null>(null), [error, setError] = useState(''), [prompt, setPrompt] = useState(false);
  const refresh = useCallback(async () => { try { setState(await api.loopState()); } catch (e) { setError(String(e)); } }, []);
  useEffect(() => { void refresh(); const timer = window.setInterval(() => { if (!document.hidden) void refresh(); }, 4000); return () => clearInterval(timer); }, [refresh]);
  const act = async (a: LoopAction) => { try { const s = await api.loopAct(a); setState(s); setError(s.warnings.join('\n')); return s; } catch (e) { setError(String(e)); throw e; } };
  return <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}><div className="lp-actions" style={{ margin: 0, padding: 8 }}><span className="lp-muted">循环页面开发预览</span><button onClick={() => document.documentElement.dataset.theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'}>切换主题</button><button onClick={() => setRoute({ page: 'home' })}>循环</button><button onClick={() => setPrompt(true)}>生成提示词</button></div>{error && <div role="alert" className="lp-notice is-red">{error}</div>}{state ? <><div style={{ flex: 1, minHeight: 0 }}>{route.page === 'pr' ? <PrReview state={state} prId={route.prId} project={null} act={act} navigate={setRoute} onLocateFunction={id => setError(`定位函数：${id}`)} onOpenFile={(rel, line) => setError(`打开文件：${rel}:${line ?? ''}`)}/> : route.page === 'final' ? <FinalPr state={state} issueId={route.issueId} act={act} navigate={setRoute} onOpenPrompt={() => setPrompt(true)}/> : <div className="lp-page"><div className="lp-page-head"><h1>预览工程</h1>{state.issues.map(i => <div key={i.id}><button onClick={() => setRoute({ page: 'final', issueId: i.id })}>#{i.id} {i.title}</button>{state.prs.filter(pr => pr.issueId === i.id).map(pr => <button key={pr.id} onClick={() => setRoute({ page: 'pr', prId: pr.id })}>PR {pr.id}</button>)}</div>)}</div></div>}</div><PromptDrawer state={state} open={prompt} onClose={() => setPrompt(false)} preselectIssueIds={route.page === 'final' ? [route.issueId] : undefined}/></> : <p>正在载入…</p>}</div>;
}
