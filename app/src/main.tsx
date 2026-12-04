import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@xyflow/react/dist/style.css";
import "./styles.css";
import "./shell.css";
import App from "./App";
import Launcher from "./Launcher";

const isLauncher = new URLSearchParams(location.search).has("launcher");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isLauncher ? <Launcher /> : <App />}
  </StrictMode>,
);
