// 右键菜单图标：16px 单色线条（stroke=currentColor），风格统一。用法：{ label: "复制", icon: MI.copy, onClick }
import type { ReactNode } from "react";

const I = (d: string): ReactNode => (
  <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d={d} />
  </svg>
);

export const MI = {
  issue: I("M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 8v8M8 12h8"),
  collapse: I("M4 8h12v12H4zM8 4h12v12M7 14h6"),
  closeRight: I("M4 4h16v16H4zM10 4v16M13 9l4 6M17 9l-4 6"),
  saveAll: I("M8 3h10l3 3v11M3 7h11l3 3v11H3zM6 7v5h7V7M6 21v-5h8v5"),
  fitView: I("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5M8 8h8v8H8z"),
  recent: I("M12 4a8 8 0 1 0 8 8 8 8 0 0 0-8-8ZM12 7v5l3 2"),
  lineEnding: I("M19 5v9H5M9 10l-4 4 4 4"),
  cut: I("M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm0 12a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM8.1 7.9 20 20M8.1 16.1 20 4"),
  copy: I("M9 9h11v11H9zM5 15H4V4h11v1"),
  paste: I("M9 4h6v3H9zM15 5h3v16H6V5h3"),
  selectAll: I("M4 4h3M10 4h4M17 4h3v3M20 10v4M20 17v3h-3M14 20h-4M7 20H4v-3M4 14v-4M4 7V4M8 9h8M8 12h8M8 15h5"),
  newFile: I("M14 3H6v18h12V7l-4-4ZM14 3v4h4M12 11v6M9 14h6"),
  newFolder: I("M3 6h6l2 2h10v11H3V6ZM12 11v5M9.5 13.5h5"),
  rename: I("M4 20h4L19 9l-4-4L4 16v4ZM13.5 6.5l4 4"),
  trash: I("M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"),
  reveal: I("M3 7V5h7l2 3h9v11H3V7ZM14 14h5M17 11l3 3-3 3"),
  terminal: I("M4 5h16v14H4zM8 10l3 2.5L8 15M13 15h4"),
  path: I("M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"),
  close: I("M6 6l12 12M18 6 6 18"),
  closeAll: I("M4 8h12v12H4zM8 4h12v12M7 11l6 6M13 11l-6 6"),
  split: I("M4 4h16v16H4zM12 4v16"),
  save: I("M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6"),
  open: I("M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"),
  code: I("m8 6-6 6 6 6m8-12 6 6-6 6"),
  logic: I("M4 5h6v4H4zM14 15h6v4h-6zM7 9v4a2 2 0 0 0 2 2h5"),
  locate: I("M12 3v3M12 18v3M3 12h3M18 12h3M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z"),
  edit: I("m15 4 5 5M3 21l2-7L17 2l5 5L10 19l-7 2Z"),
  plus: I("M12 5v14M5 12h14"),
  addChild: I("M5 4v9a3 3 0 0 0 3 3h5M16 13v6M13 16h6"),
  thread: I("M4 6h16M4 12h10M4 18h13M17 9l3 3-3 3"),
  link: I("M5 12h11M13 8l4 4-4 4M4 5v14"),
  spec: I("M6 3h9l3 3v15H6zM9 9h6M9 13h6M9 17h3"),
  ask: I("M4 5h16v11H9l-5 4V5ZM9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .8-1 1.4M12 14.5v.01"),
  note: I("M5 4h14v12l-4 4H5zM15 20v-4h4M8 9h8M8 13h5"),
  sticky: I("M4 4h16v11l-5 5H4zM15 20v-5h5"),
  answer: I("M4 5h16v11H9l-5 4V5ZM8 10h8M8 13h5"),
  check: I("M5 12l5 5L20 7"),
  library: I("M4 4h4v16H4zM10 4h4v16h-4zM16 5l3.5-1 3 15-3.5 1z"),
  refresh: I("M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"),
  back: I("M19 12H5M11 6l-6 6 6 6"),
  forward: I("M5 12h14M13 6l6 6-6 6"),
  search: I("M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14ZM20 20l-4-4"),
  git: I("M6 3v12M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM18 9a9 9 0 0 1-9 9"),
  stage: I("M12 5v14M5 12h14"),
  unstage: I("M5 12h14"),
  discard: I("M9 14 4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3"),
  eye: I("M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7ZM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z"),
  eyeOff: I("M3 3l18 18M10.6 10.6a2 2 0 0 0 2.8 2.8M9.9 5.1A10.7 10.7 0 0 1 12 5c6 0 10 7 10 7a17.6 17.6 0 0 1-3.3 4.3M6.6 6.6C4.2 8.2 2 12 2 12s4 7 10 7a9.8 9.8 0 0 0 4.6-1.1"),
};
