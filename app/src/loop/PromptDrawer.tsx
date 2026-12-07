import type { LoopState } from '../api';
export default function PromptDrawer(p: { state: LoopState; open: boolean; onClose: () => void; preselectIssueIds?: number[] }) {
  return p.open ? <div className="loop-drawer" role="dialog" aria-modal="true" aria-label="生成提示词"><button onClick={p.onClose}>关闭</button><h2>生成提示词</h2><p>开发中</p></div> : null;
}
