// 所有后台调用都从这里走。出错时抛出给用户看的中文。
import { invoke } from '@tauri-apps/api/core';
const call = async (...a) => {
  try {
    return await invoke(...a);
  } catch (e) {
    throw new Error(typeof e === 'string' ? e : e.message || String(e));
  }
};
export const api = new Proxy({}, { get: (_, name) => args => call(name, args) });
// 验收的照片：直接传字节，返回它在项目里的路径
export const upload = (root, id, ext, bytes) =>
  call('uat_pic', bytes, { headers: { root: encodeURIComponent(root), id: String(id), ext } });
