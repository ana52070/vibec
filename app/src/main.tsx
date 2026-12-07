import "./theme.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./styles.css";
import "./shell.css";
import { ComposerProvider } from "./composer/ComposerContext";
import App from "./App";
import Launcher from "./Launcher";
import Settings from './SettingsWindow';
import { SettingsEffects } from './settings';
import LoopDev from './loop/LoopDev';

const isLauncher = new URLSearchParams(location.search).has("launcher");
const isSettings = new URLSearchParams(location.search).has('settings');

// 桌面应用不弹浏览器自带右键菜单；输入框里保留（方便复制粘贴），各处自定义菜单用 ContextMenu.tsx
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest("input, textarea")) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ComposerProvider>
    <SettingsEffects />
    {import.meta.env.DEV && new URLSearchParams(location.search).has('loopdev') ? <LoopDev /> : isSettings ? <Settings /> : isLauncher ? <Launcher /> : <App />}
    </ComposerProvider>
  </StrictMode>,
);
