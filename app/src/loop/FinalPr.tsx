import type { LoopAction, LoopState } from '../api';
import type { LoopRoute } from './route';
export default function FinalPr(p: { state: LoopState; issueId: number; act: (a: LoopAction) => Promise<LoopState | null>; navigate: (r: LoopRoute) => void; onOpenPrompt: () => void }) {
  return <div className="loop-placeholder"><button onClick={() => p.navigate({ page: 'home' })}>返回循环</button><h2>#{p.issueId} 最终 PR</h2><p>开发中</p></div>;
}
