import { useEditorStore } from "../../store/useEditorStore";
import { evalVisibleWhen } from "../../store/graphOps";
import type { ParamSpec, ParamValue } from "../../types/schema";
import { ParamField } from "./ParamField";

export function InspectorPanel() {
  const graph = useEditorStore((s) => s.graph);
  const plugins = useEditorStore((s) => s.plugins);
  const selectedNodeIds = useEditorStore((s) => s.selectedNodeIds);
  const setNodeParam = useEditorStore((s) => s.setNodeParam);
  const setSelectedNodeIds = useEditorStore((s) => s.setSelectedNodeIds);
  const deleteSelectedNodes = useEditorStore((s) => s.deleteSelectedNodes);

  if (selectedNodeIds.length > 1) {
    return (
      <div className="inspector">
        <div className="section-title">{selectedNodeIds.length} Nodes Selected</div>
        <div style={{ color: "var(--muted)", fontSize: 12, marginBottom: 10 }}>
          Drag any selected node to move the group, click one below to inspect it, or
          press <b>Delete</b> to remove them.
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginBottom: 12 }}>
          {selectedNodeIds.map((id) => (
            <button
              key={id}
              type="button"
              style={{ justifyContent: "space-between" }}
              onClick={() => setSelectedNodeIds([id])}
            >
              <span>{id}</span>
              <span style={{ color: "var(--muted)", fontSize: 11 }}>Inspect</span>
            </button>
          ))}
        </div>
        <button
          type="button"
          style={{ borderColor: "rgba(255,69,58,0.5)", color: "#ff8e88" }}
          onClick={deleteSelectedNodes}
        >
          Delete Selected ({selectedNodeIds.length})
        </button>
      </div>
    );
  }

  const nodeId = selectedNodeIds[0];
  const node = graph?.nodes.find((n) => n.id === nodeId);
  if (!node) {
    return (
      <div className="inspector">
        <div className="section-title">Inspector</div>
        <div style={{ color: "var(--muted)", fontSize: 12 }}>
          Select a node on the canvas to edit its parameters.
        </div>
      </div>
    );
  }

  const manifest = plugins[node.generator];
  if (!manifest) {
    return (
      <div className="inspector">
        <div className="section-title">{node.id}</div>
        <div className="diag-item">Unknown generator: {node.generator}</div>
      </div>
    );
  }

  const resolved: Record<string, ParamValue> = {};
  for (const p of manifest.parameters ?? []) {
    resolved[p.id] = node.params?.[p.id] ?? p.default;
  }

  const grouped = new Map<string, ParamSpec[]>();
  for (const p of manifest.parameters ?? []) {
    if (!evalVisibleWhen(p.visible_when, resolved)) continue;
    const grp = p.group || "Parameters";
    const list = grouped.get(grp) ?? [];
    list.push(p);
    grouped.set(grp, list);
  }

  return (
    <div className="inspector">
      <div className="section-title">
        {node.id} — {manifest.name}
      </div>
      {Array.from(grouped.entries()).map(([grp, params]) => (
        <div key={grp}>
          <div className="param-group">{grp}</div>
          {params.map((spec) => (
            <ParamField
              key={spec.id}
              spec={spec}
              value={resolved[spec.id]}
              onChange={(nextVal) => setNodeParam(node.id, spec.id, nextVal)}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
