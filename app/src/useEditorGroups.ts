import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from '@tauri-apps/api/core';
import { inTauri } from "./api";
import type { EditorHandle, EditorStatus } from "./Editor";
import { initialGroups, reduceGroups, type GroupId } from "./editorGroups";

export interface CloseRequest { ids: string[]; window: boolean }
export function useEditorGroups() {
  const [state, dispatch] = useReducer(reduceGroups, undefined, initialGroups);
  const latest = useRef(state); latest.current = state;
  const [statuses, setStatuses] = useState<Record<string, EditorStatus>>({});
  const editors = useRef(new Map<string, EditorHandle>());
  const [closing, setClosing] = useState<CloseRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const pending = useRef<CloseRequest | null>(null);
  const savingRef = useRef(false);
  const saveTask = useRef<Promise<boolean> | null>(null);
  const openFile = useCallback((rel: string, line?: number) => dispatch({ type: "open", rel, line, id: crypto.randomUUID() }), []);
  const showCanvas = useCallback(() => dispatch({ type: "activate", group: 0, id: "canvas" }), []);
  const activate = (group: GroupId, id?: string) => dispatch({ type: "activate", group, id });
  const performSave = async (ids: string[]) => {
    savingRef.current = true; setSaving(true); setError("");
    try {
      for (const id of ids) {
        if (!latest.current.tabs.find(t => t.id === id)?.dirty) continue;
        if (!await editors.current.get(id)?.save()) {
          const tab = latest.current.tabs.find(t => t.id === id);
          if (tab) activate(tab.group, id);
          setError(`无法保存 ${tab?.rel ?? "文件"}，请检查编辑器中的冲突或错误后重试。`);
          return false;
        }
      }
      return true;
    } catch (e) { setError(`保存失败：${String(e)}`); return false; }
    finally { savingRef.current = false; setSaving(false); }
  };
  // 连续保存命令排队，避免上一份文件仍在刷新行标记时丢掉“全部保存”。
  const saveIds = (ids: string[]): Promise<boolean> => {
    const task = (saveTask.current ?? Promise.resolve(true)).then(() => performSave(ids));
    saveTask.current = task;
    void task.finally(() => { if (saveTask.current === task) saveTask.current = null; });
    return task;
  };
  const finishClose = async (request: CloseRequest) => {
    if (request.window) {
      try { await invoke('close_project_window'); }
      catch (e) { setError(`关闭窗口失败：${String(e)}`); return; }
    } else dispatch({ type: "close", ids: request.ids });
    pending.current = null; setClosing(null);
  };
  const requestClose = (ids: string[], window = false) => {
    if (pending.current) return;
    if (saveTask.current) {
      void saveTask.current.then(() => actions.current.requestClose(ids, window));
      return;
    }
    const request = { ids, window };
    if (latest.current.tabs.some(t => ids.includes(t.id) && t.dirty)) {
      pending.current = request; setError(""); setClosing(request);
    } else void finishClose(request);
  };
  const cancelClose = () => { if (!savingRef.current) { pending.current = null; setClosing(null); setError(""); } };
  const confirmClose = async (save: boolean) => {
    const request = pending.current;
    if (!request || savingRef.current) return;
    if (save && !await saveIds(request.ids)) return;
    await finishClose(request);
  };
  const actions = useRef({ requestClose, activate, saveIds }); actions.current = { requestClose, activate, saveIds };
  useEffect(() => {
    const beforeUnload = (e: BeforeUnloadEvent) => {
      if (latest.current.tabs.some(t => t.dirty)) { e.preventDefault(); e.returnValue = ""; }
    };
    if (!inTauri) window.addEventListener("beforeunload", beforeUnload);
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if (inTauri) getCurrentWindow().onCloseRequested(e => {
      // 同步阻止系统关闭，确认后 destroy 避免再次触发请求。
      e.preventDefault();
      actions.current.requestClose(latest.current.tabs.map(t => t.id), true);
    }).then(un => { if (disposed) un(); else unlisten = un; }).catch(e => setError(`窗口关闭保护初始化失败：${String(e)}`));
    const keydown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      if (pending.current) { if (["w", "s", "Tab", "\\"].includes(e.key)) e.preventDefault(); return; }
      const s = latest.current, id = s.active[s.current];
      if (e.key.toLowerCase() === "s" && !e.shiftKey) { e.preventDefault(); if (id && id !== "canvas" && id !== "loop" && id !== "ai") void actions.current.saveIds([id]); }
      else if (e.key.toLowerCase() === "w" && !e.shiftKey) { e.preventDefault(); if (id && id !== "canvas" && id !== "loop" && id !== "ai") actions.current.requestClose([id]); }
      else if (e.key === "Tab") {
        e.preventDefault();
        const ids = [...(s.current === 0 ? ["loop", "canvas", "ai"] : []), ...s.tabs.filter(t => t.group === s.current).map(t => t.id)];
        const next = ids[(ids.indexOf(id ?? "") + (e.shiftKey ? ids.length - 1 : 1)) % ids.length];
        if (next) {
          actions.current.activate(s.current, next);
          requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-editor-id="${next}"] .cm-content`)?.focus());
        }
      } else if (e.key === "\\") {
        e.preventDefault(); if (id !== "canvas" && id !== "loop" && id !== "ai" && id) dispatch({ type: "split", id, newId: crypto.randomUUID() });
      }
    };
    window.addEventListener("keydown", keydown, true);
    return () => { disposed = true; unlisten?.(); window.removeEventListener("beforeunload", beforeUnload); window.removeEventListener("keydown", keydown, true); };
  }, []);
  const currentTab = state.tabs.find(t => t.id === state.active[state.current]);
  return { state, dispatch, editors, statuses, setStatuses, openFile, showCanvas, activate, currentTab, saveIds, requestClose, closing, saving, error, cancelClose, confirmClose };
}
export type EditorGroups = ReturnType<typeof useEditorGroups>;
