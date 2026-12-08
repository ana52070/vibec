import { createContext, useContext, useState, type CSSProperties } from 'react';
import { useSettings } from '../settings';
import { userIdentity, validAvatar } from './avatarModel';
export const UserNameContext = createContext('');
export default function UserAvatar({name,size=32}: {name?:string;size?:number}) {
  const context = useContext(UserNameContext), settings = useSettings();
  const [failed,setFailed] = useState('');
  const actualName = name ?? context, identity = userIdentity(actualName);
  const image = name && context && name !== context ? '' : settings['appearance.avatar'];
  return <span role="img" aria-label={actualName || '你'} title={actualName || '你'} className="ui-avatar ui-user-avatar" style={{'--avatar-size':`${size}px`,'--user-avatar-bg':identity.background} as CSSProperties}>
    {image && validAvatar(image) && failed !== image ? <img src={image} alt="" onError={()=>setFailed(image)}/> : identity.initial}
  </span>;
}
export async function prepareAvatar(file: File): Promise<string> {
  if (file.size > 512 * 1024) throw new Error('头像图片大小不能超过 512KB');
  if (!['image/png','image/jpeg','image/webp'].includes(file.type)) throw new Error('请选择 PNG、JPEG 或 WebP 图片');
  const url = URL.createObjectURL(file);
  try {
    const image = new Image(); image.src = url; await image.decode();
    const canvas = document.createElement('canvas'); canvas.width = canvas.height = 128;
    const ctx = canvas.getContext('2d'); if (!ctx) throw new Error('当前环境无法处理图片');
    const edge = Math.min(image.naturalWidth,image.naturalHeight);
    ctx.drawImage(image,(image.naturalWidth-edge)/2,(image.naturalHeight-edge)/2,edge,edge,0,0,128,128);
    const result = canvas.toDataURL('image/png');
    if (!validAvatar(result)) throw new Error('处理后的头像超过大小限制');
    return result;
  } finally { URL.revokeObjectURL(url); }
}
