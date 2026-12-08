/** 冻结拖动中的几何；松手后应用最新回包或执行尚未启动的最新请求。 */
export function createLayoutGate(){
  let frozen=false,pending:(()=>void)|undefined,received:(()=>void)|undefined;
  return {
    freeze:()=>{frozen=true;},
    run:(job:()=>void)=>{received=undefined;if(frozen)pending=job;else job();},
    receive:(job:()=>void)=>{if(frozen){if(!pending)received=job;}else job();},
    release:()=>{frozen=false;const next=pending??received;pending=undefined;received=undefined;next?.();}
  };
}
