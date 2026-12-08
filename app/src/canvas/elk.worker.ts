import ELK from 'elkjs/lib/elk.bundled.js';
import { layoutForest, type CallForest } from './callTree';

const elk=new ELK();
self.onmessage=async(event:MessageEvent<{id:number;forest:CallForest;heights:Record<string,number>}>)=>{
  const {id,forest,heights}=event.data;
  try{self.postMessage({id,result:await layoutForest(elk,forest,heights)});}
  catch(error){self.postMessage({id,error:String(error)});}
};
