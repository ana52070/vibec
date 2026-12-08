import type { ProjectView } from '../api';
import Framework from './Framework';
export interface MiniCanvasProps { project:ProjectView|null; focusIds:string[]; onOpenFull:(fnId:string)=>void; height?:number }
export default function MiniCanvas({project,focusIds,onOpenFull,height=280}:MiniCanvasProps){
 return project&&focusIds.length ? <Framework project={project} focusIds={focusIds} readOnly onSelect={s=>{if(s&&s.kind!=='variable')onOpenFull(s.fnId);}} height={height}/> : <div className="mini-empty">暂无关联函数</div>;
}
