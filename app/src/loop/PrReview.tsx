import type { LoopAction, LoopState, ProjectView } from '../api';
import type { LoopRoute } from './route';
export default function PrReview(p: { state: LoopState; prId: string; project: ProjectView | null; act: (a: LoopAction) => Promise<LoopState | null>; navigate: (r: LoopRoute) => void; onLocateFunction?: (fnId: string) => void; onOpenFile?: (rel: string, line?: number) => void }) {
  return <div className="loop-placeholder"><button onClick={() => p.navigate({ page: 'home' })}>返回循环</button><h2>PR {p.prId}</h2><p>开发中</p></div>;
}
