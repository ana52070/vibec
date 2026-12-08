import type { CallForest, ForestLayout } from './callTree';

/** 每个画布复用一个 Worker；调用方销毁时取消全部待处理请求。 */
export function createElkLayout(){
  const worker=new Worker(new URL('./elk.worker.ts',import.meta.url),{type:'module'});
  let sequence=0;
  const pending=new Map<number,{resolve:(r:ForestLayout)=>void;reject:(e:Error)=>void}>();
  worker.onmessage=({data}:{data:{id:number;result:ForestLayout;error?:string}})=>{
    const request=pending.get(data.id);if(!request)return;pending.delete(data.id);
    if(data.error)request.reject(new Error(data.error));else request.resolve(data.result);
  };
  worker.onerror=event=>{for(const p of pending.values())p.reject(new Error(event.message));pending.clear();};
  return {layout:(forest:CallForest,heights:Record<string,number>)=>new Promise<ForestLayout>((resolve,reject)=>{
    const id=++sequence;pending.set(id,{resolve,reject});worker.postMessage({id,forest,heights});
  }),dispose:()=>{worker.terminate();for(const p of pending.values())p.reject(new Error('布局已取消'));pending.clear();}};
}
