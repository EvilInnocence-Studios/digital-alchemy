import { useEditorStore } from "../../store/useEditorStore";
import { ExportMenu } from "./ExportMenu";
import { SeedControl } from "./SeedControl";

export function TopBar() {
  const examples = useEditorStore((s) => s.examples);
  const activeExample = useEditorStore((s) => s.activeExample);
  const graph = useEditorStore((s) => s.graph);
  const seedMode = useEditorStore((s) => s.seedMode);
  const lod = useEditorStore((s) => s.lod);
  const statusText = useEditorStore((s) => s.statusText);
  const statusKind = useEditorStore((s) => s.statusKind);
  const isRunning = useEditorStore((s) => s.isRunning);
  const canUndo = useEditorStore((s) => s.undoStack.length > 0);
  const canRedo = useEditorStore((s) => s.redoStack.length > 0);

  const loadExample = useEditorStore((s) => s.loadExample);
  const setSeed = useEditorStore((s) => s.setSeed);
  const setSeedMode = useEditorStore((s) => s.setSeedMode);
  const setLod = useEditorStore((s) => s.setLod);
  const undo = useEditorStore((s) => s.undo);
  const redo = useEditorStore((s) => s.redo);
  const runGenerate = useEditorStore((s) => s.runGenerate);
  const downloadGraphJson = useEditorStore((s) => s.downloadGraphJson);

  const exampleNames = Object.keys(examples).sort();

  return (
    <header className="topbar">
      <div className="hdr-group">
        <h1>Digital Alchemy</h1>
        <div className="hdr-sep" />
        <select
          id="exampleSelect"
          className="scene-select"
          title="Load Example Scene"
          value={activeExample}
          onChange={(e) => loadExample(e.target.value)}
        >
          {exampleNames.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        <button
          type="button"
          title="Undo (Ctrl+Z)"
          disabled={!canUndo}
          onClick={undo}
        >
          ↶
        </button>
        <button
          type="button"
          title="Redo (Ctrl+Y)"
          disabled={!canRedo}
          onClick={redo}
        >
          ↷
        </button>
      </div>

      <div className="hdr-sep" />

      <div className="hdr-group">
        <SeedControl
          seed={graph?.seed ?? 0}
          seedMode={seedMode}
          onSeedChange={setSeed}
          onSeedModeChange={setSeedMode}
        />
        <select
          id="lodSelect"
          title="Level of Detail"
          value={lod}
          onChange={(e) => setLod(parseInt(e.target.value, 10))}
        >
          <option value={0}>LOD 0 · Hero</option>
          <option value={1}>LOD 1 · Mid</option>
          <option value={2}>LOD 2 · Low</option>
        </select>
        <button
          id="runBtn"
          type="button"
          className="primary"
          disabled={!graph || isRunning}
          onClick={() => void runGenerate("glb", true)}
        >
          <svg width="12" height="12" viewBox="0 0 16 16" fill="currentColor">
            <path d="M4 2.8v10.4L13.2 8 4 2.8z" />
          </svg>
          <span>{isRunning ? "Generating..." : "Generate"}</span>
        </button>
      </div>

      <div className="spacer" />

      <div className="hdr-group">
        <ExportMenu
          disabled={!graph || isRunning}
          onExport={(fmt) => void runGenerate(fmt, false)}
          onSaveGraphJson={downloadGraphJson}
        />
        <span className={`badge${statusKind ? ` ${statusKind}` : ""}`}>
          {statusText}
        </span>
      </div>
    </header>
  );
}
