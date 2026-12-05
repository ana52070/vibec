import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./styles.css";
import "./shell.css";
import App from "./App";
import Launcher from "./Launcher";

const isLauncher = new URLSearchParams(location.search).has("launcher");

// 桌面应用不弹浏览器自带右键菜单；输入框里保留（方便复制粘贴），各处自定义菜单用 ContextMenu.tsx
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest("input, textarea")) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isLauncher ? <Launcher /> : <App />}
  </StrictMode>,
);
