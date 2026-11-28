import { useEffect } from "react";
import { useEditorStore } from "./store/useEditorStore";
import { TopBar } from "./components/TopBar/TopBar";
import { PluginPalette } from "./components/Palette/PluginPalette";
import { DiagnosticsPanel } from "./components/Palette/DiagnosticsPanel";
import { NodeCanvas } from "./components/Canvas/NodeCanvas";
import { Viewport3D } from "./components/Viewport/Viewport3D";
import { InspectorPanel } from "./components/Inspector/InspectorPanel";

export function App() {
  const init = useEditorStore((s) => s.init);
  const previewFullscreen = useEditorStore((s) => s.previewFullscreen);
  const setPreviewFullscreen = useEditorStore((s) => s.setPreviewFullscreen);
  const deleteSelectedNodes = useEditorStore((s) => s.deleteSelectedNodes);
  const createSubgraphFromSelected = useEditorStore((s) => s.createSubgraphFromSelected);
  const undo = useEditorStore((s) => s.undo);
  const redo = useEditorStore((s) => s.redo);

  useEffect(() => {
    void init();
  }, [init]);

  // Global keyboard shortcuts: Delete selected nodes, Undo/Redo, Esc exits full-screen preview.
  useEffect(() => {
    const onKeyDown = (ev: KeyboardEvent) => {
      const active = document.activeElement as HTMLElement | null;
      const tag = active?.tagName;
      const isTyping =
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        Boolean(active?.isContentEditable);

      if (ev.key === "Escape") {
        if (useEditorStore.getState().previewFullscreen) {
          setPreviewFullscreen(false);
        }
        return;
      }
      if (isTyping) return;

      if (ev.key === "Delete" && !useEditorStore.getState().previewFullscreen) {
        if (useEditorStore.getState().selectedNodeIds.length > 0) {
          ev.preventDefault();
          deleteSelectedNodes();
        }
        return;
      }

      if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "g") {
        if (
          !useEditorStore.getState().previewFullscreen &&
          useEditorStore.getState().selectedNodeIds.length > 0
        ) {
          ev.preventDefault();
          createSubgraphFromSelected();
        }
        return;
      }

      if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "z") {
        ev.preventDefault();
        if (ev.shiftKey) redo();
        else undo();
        return;
      }
      if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "y") {
        ev.preventDefault();
        redo();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [createSubgraphFromSelected, deleteSelectedNodes, setPreviewFullscreen, undo, redo]);

  return (
    <div className={`app${previewFullscreen ? " preview-fullscreen" : ""}`}>
      <TopBar />

      <aside className="palette">
        <PluginPalette />
        <DiagnosticsPanel />
      </aside>

      <NodeCanvas />

      <aside className="right">
        <Viewport3D />
        <InspectorPanel />
      </aside>
    </div>
  );
}
