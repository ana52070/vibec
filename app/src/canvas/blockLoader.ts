import type { Block } from '../api';
/** 各画布实例共享限流队列，相同工程/函数版本的请求合并。失败允许重试。 */
export function createBlockLoader(load:(id:string)=>Promise<Block[]>, limit=4) {
  const cache=new Map<string,Promise<Block[]>>(), queue:(()=>void)[]=[];let running=0;
  const pump=()=>{while(running<limit&&queue.length){running++;queue.shift()!();}};
  return (key:string,id:string):Promise<Block[]>=>{
    const existing=cache.get(key);if(existing)return existing;
    const result=new Promise<Block[]>((resolve,reject)=>{queue.push(()=>{load(id).then(resolve,reject).finally(()=>{running--;pump();});});});
    cache.set(key,result);result.catch(()=>cache.delete(key));pump();return result;
  };
}
