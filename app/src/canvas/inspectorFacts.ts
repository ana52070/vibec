/** 按签名的括号层级提取完整声明；截断的签名不补猜。 */
export function signatureFacts(signature: string, name: string): {returns?:string; parameters:string[]} {
 const result: {returns?:string; parameters:string[]} = {parameters:[]};
 const escaped=name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&'),match=new RegExp(`\\b${escaped}\\s*\\(`).exec(signature);
 if(!match)return result;
 const at=match.index,start=at+match[0].length;
 const parts:string[]=[],stack:string[]=[];let cursor=start,quote='',closed=-1;
 for(let i=start;i<signature.length;i++){
  const c=signature[i];
  if(quote){if(c==='\\')i++;else if(c===quote)quote='';continue;}
  if(c==='"'||c==="'"){quote=c;continue;}
  if('(<[{'.includes(c)){stack.push(c);continue;}
  if(c===')'&&!stack.length){parts.push(signature.slice(cursor,i).trim());
   result.parameters=parts.filter(p=>p&&p!=='void');closed=i;break;}
  if(')>]}'.includes(c)){if('(<[{'.indexOf(stack.pop()??'!')!==')>]}'.indexOf(c))return result;continue;}
  if(c===','&&!stack.length){parts.push(signature.slice(cursor,i).trim());cursor=i+1;}
 }
 if(closed<0||quote||stack.length)return {parameters:[]};
 const prefix=signature.slice(0,at).replace(/\b(?:static|inline|virtual|constexpr|extern|explicit)\s*/g,'').replace(/(?:[\w<>]+::)+$/,'').trim();
 const trailing=/->\s*(.+?)(?:\s+requires\b.*)?$/.exec(signature.slice(closed+1));
 if(trailing){result.returns=trailing[1].trim();return result;}
 if(prefix)result.returns=prefix;
 return result;
}
