/** 自绘文件类型图标，随项目 MIT 许可证分发。 */
export default function FileIcon({name, directory=false, open=false}:{name:string;directory?:boolean;open?:boolean}) {
  const ext=name.split('.').pop()?.toLowerCase() ?? '';
  let color='var(--mute)', mark=<path d="M7 3h7l4 4v14H7zM14 3v5h4M10 12h5m-5 4h5"/>;
  if(directory) {
    color='#C99528';
    mark=open ? <path d="M3 9V5h6l3 3h8v3M3 10h19l-4 10H3z"/> : <path d="M3 8V5h6l3 3h9v12H3z"/>;
  } else if(['c','cc','cpp','cxx'].includes(ext)) {
    color=ext==='c'?'#478EC4':'#4270C8'; mark=<><path d="m12 2 9 5v10l-9 5-9-5V7zM14 8a5 5 0 1 0 0 8"/>{ext!=='c'&&<path d="M15 12h6m-3-3v6"/>}</>;
  } else if(['h','hpp','hh','hxx'].includes(ext)) {
    color='#9B6DC8';mark=<><path d="M5 3h14v18H5zM9 8v8m6-8v8m-6-4h6"/></>;
  } else if(['json','yaml','yml','toml','ini','conf','config','xml'].includes(ext)) {
    color='#B58A24';mark=<path d="M9 3H7v6l-3 3 3 3v6h2m6-18h2v6l3 3-3 3v6h-2M11 9h2m-2 6h2"/>;
  } else if(['md','mdx','markdown'].includes(ext)) {
    color='#4385B2';mark=<path d="M2 5h20v14H2zM5 15V9l3 3 3-3v6m6-6v6m-3-3 3 3 3-3"/>;
  } else if(name.toLowerCase()==='cmakelists.txt'||ext==='cmake') {
    color='#459985';mark=<path d="m12 2 10 19H2zM12 2v12l10 7M2 21l10-7"/>;
  } else if(['sh','bash','bat','cmd','ps1','py','js','jsx','ts','tsx','rs'].includes(ext)) {
    color=['ts','tsx'].includes(ext)?'#347FC4':'#58965B';mark=<path d="M3 4h18v16H3zM6 9l4 3-4 3m7 1h5"/>;
  } else if(['png','jpg','jpeg','gif','svg','webp','ico','bmp'].includes(ext)) {
    color='#B36A9C';mark=<><rect x="3" y="3" width="18" height="18" rx="1"/><circle cx="8" cy="8" r="2"/><path d="m3 18 6-6 4 4 4-6 4 8"/></>;
  }
  return <span className="ex-file-icon" aria-hidden="true" style={{color}}><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">{mark}</svg></span>;
}
