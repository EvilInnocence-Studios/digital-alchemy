import { useEditorStore } from "../../store/useEditorStore";

export function DiagnosticsPanel() {
  const diagnostics = useEditorStore((s) => s.diagnostics);
  const graph = useEditorStore((s) => s.graph);

  return (
    <div>
      <div className="section-title">Diagnostics</div>
      {!graph ? (
        <span style={{ color: "var(--muted)", fontSize: 11 }}>No graph loaded.</span>
      ) : diagnostics.length === 0 ? (
        <span style={{ color: "var(--ok)", fontSize: 11 }}>Graph is valid.</span>
      ) : (
        diagnostics.map((d, idx) => (
          <div
            key={`${d.code}_${idx}`}
            className={`diag-item${d.severity === "warning" ? " warning" : ""}`}
          >
            <b>{d.code}</b>: {d.message}
          </div>
        ))
      )}
    </div>
  );
}
