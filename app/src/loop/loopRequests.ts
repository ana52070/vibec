/** 同一窗口共用协作请求队列，避免状态轮询与用户动作争用 StoreLock。 */
export function createLoopRequests<T>(){
 let tail:Promise<unknown>=Promise.resolve(),reading:Promise<T>|null=null;
 function run<R>(operation:()=>Promise<R>):Promise<R>{const task=tail.then(operation);tail=task.catch(()=>{});return task;}
 function read(operation:()=>Promise<T>):Promise<T>{if(reading)return reading;const task=run(operation);reading=task;void task.finally(()=>{if(reading===task)reading=null;}).catch(()=>{});return task;}
 function mutate<R>(operation:()=>Promise<R>):Promise<R>{reading=null;return run(operation);}
 return {run,read,mutate};
}
