import { useEffect, useState } from "react";
import { useEditorStore } from "../../store/useEditorStore";
import { evalVisibleWhen } from "../../store/graphOps";
import { getActiveContainer } from "../../store/subgraphOps";
import {
  getHiddenFallbackParams,
  getSubgraphDefId,
  getSubgraphDefinitions,
  portColor,
  type ParamSpec,
  type ParamValue,
} from "../../types/schema";
import { ParamField } from "./ParamField";

export function InspectorPanel() {
  const graph = useEditorStore((s) => s.graph);
  const plugins = useEditorStore((s) => s.plugins);
  const activeSubgraphPath = useEditorStore((s) => s.activeSubgraphPath);
  const selectedNodeIds = useEditorStore((s) => s.selectedNodeIds);

  const setNodeParam = useEditorStore((s) => s.setNodeParam);
  const setSelectedNodeIds = useEditorStore((s) => s.setSelectedNodeIds);
  const deleteSelectedNodes = useEditorStore((s) => s.deleteSelectedNodes);
  const createSubgraphFromSelected = useEditorStore((s) => s.createSubgraphFromSelected);
  const enterSubgraph = useEditorStore((s) => s.enterSubgraph);
  const unpackSubgraph = useEditorStore((s) => s.unpackSubgraph);
  const renameSubgraph = useEditorStore((s) => s.renameSubgraph);
  const setNodeSeedOffset = useEditorStore((s) => s.setNodeSeedOffset);
  const [showAdvanced, setShowAdvanced] = useState(false);

  const selectedKey = selectedNodeIds.join(",");
  useEffect(() => {
    setShowAdvanced(false);
  }, [selectedKey]);

  if (!graph) {
    return (
      <div className="inspector">
        <div className="section-title">Inspector</div>
        <div style={{ color: "var(--muted)", fontSize: 12 }}>No graph loaded.</div>
      </div>
    );
  }

  const container = getActiveContainer(graph, activeSubgraphPath);
  const subgraphs = getSubgraphDefinitions(graph);

  if (selectedNodeIds.length > 1) {
    return (
      <div className="inspector">
        <div className="section-title">{selectedNodeIds.length} Nodes Selected</div>
        <div style={{ color: "var(--muted)", fontSize: 12, marginBottom: 10 }}>
          Group these nodes into a reusable ComfyUI-style Subgraph, drag to move
          together, or press <b>Delete</b> to remove them.
        </div>
        <div style={{ display: "flex", gap: 6, marginBottom: 12, flexWrap: "wrap" }}>
          <button
            type="button"
            className="primary"
            onClick={() => createSubgraphFromSelected()}
          >
            Convert to Subgraph (Ctrl+G)
          </button>
          <button
            type="button"
            style={{ borderColor: "rgba(255,69,58,0.5)", color: "#ff8e88" }}
            onClick={deleteSelectedNodes}
          >
            Delete ({selectedNodeIds.length})
          </button>
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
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
      </div>
    );
  }

  const nodeId = selectedNodeIds[0];
  const node = container.nodes.find((n) => n.id === nodeId);
  if (!node) {
    return (
      <div className="inspector">
        <div className="section-title">Inspector</div>
        <div style={{ color: "var(--muted)", fontSize: 12 }}>
          Select a node on the canvas to edit its parameters, or select multiple
          nodes (<code>Ctrl+click</code>) and press <code>Ctrl+G</code> to create a
          Subgraph.
        </div>
      </div>
    );
  }

  // Dedicated Subgraph Inspector when a Subgraph node is selected!
  const subDefId = getSubgraphDefId(node.generator);
  if (subDefId) {
    const def = subgraphs[subDefId];
    if (!def) {
      return (
        <div className="inspector">
          <div className="section-title">{node.id}</div>
          <div className="diag-item">Missing subgraph definition: {subDefId}</div>
        </div>
      );
    }
    return (
      <div className="inspector">
        <div className="section-title">Subgraph — {node.id}</div>
        <div style={{ display: "flex", gap: 6, marginBottom: 12, flexWrap: "wrap" }}>
          <button
            type="button"
            className="primary"
            onClick={() => enterSubgraph(def.id)}
          >
            ↳ Edit Subgraph
          </button>
          <button type="button" onClick={() => unpackSubgraph(node.id)}>
            Unpack Subgraph
          </button>
        </div>

        <div className="param-group">Subgraph Settings</div>
        <div className="param-row">
          <label>Subgraph Name</label>
          <input
            type="text"
            value={def.name}
            onChange={(e) => renameSubgraph(def.id, e.target.value)}
          />
        </div>
        <div className="param-row">
          <label>Instance Seed Offset</label>
          <input
            type="number"
            min={0}
            step={1}
            value={node.seed_offset ?? 0}
            onChange={(e) =>
              setNodeSeedOffset(node.id, parseInt(e.target.value || "0", 10))
            }
          />
        </div>

        <div className="param-group">
          Exposed Inputs ({def.inputs.length})
        </div>
        {def.inputs.length === 0 ? (
          <div style={{ color: "var(--muted)", fontSize: 11 }}>
            None — open subgraph and drag from <b>+ Expose Input</b> to add.
          </div>
        ) : (
          def.inputs.map((inp) => (
            <div key={inp.name} className="io-summary-row">
              <span
                className="io-dot"
                style={{ background: portColor(inp.type) }}
              />
              <b>{inp.name}</b>
              <span className="io-target">
                → {inp.targetNode}.{inp.targetPort}
              </span>
            </div>
          ))
        )}

        <div className="param-group">
          Exposed Outputs ({def.outputs.length})
        </div>
        {def.outputs.length === 0 ? (
          <div style={{ color: "var(--muted)", fontSize: 11 }}>
            None — open subgraph and drag to <b>+ Expose Output</b> to add.
          </div>
        ) : (
          def.outputs.map((outp) => (
            <div key={outp.name} className="io-summary-row">
              <span
                className="io-dot"
                style={{ background: portColor(outp.type) }}
              />
              <b>{outp.name}</b>
              <span className="io-target">
                ← {outp.sourceNode}.{outp.sourcePort}
              </span>
            </div>
          ))
        )}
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

  // Collect connected input ports (edges + active subgraph boundary inputs)
  // so connected inputs and their fallback parameters hide here too (ComfyUI-style).
  const connectedInputs = new Set<string>();
  for (const edge of container.edges) {
    if (edge.to.node === node.id) {
      connectedInputs.add(edge.to.port);
    }
  }
  if (activeSubgraphPath.length > 0) {
    const activeDef = subgraphs[activeSubgraphPath[activeSubgraphPath.length - 1]];
    for (const inp of activeDef?.inputs ?? []) {
      if (inp.targetNode === node.id) {
        connectedInputs.add(inp.targetPort);
      }
    }
  }
  const hiddenByFallback = getHiddenFallbackParams(manifest, connectedInputs);

  const resolved: Record<string, ParamValue> = {};
  for (const p of manifest.parameters ?? []) {
    resolved[p.id] = node.params?.[p.id] ?? p.default;
  }
  for (const inp of manifest.inputs ?? []) {
    if (inp.default_param) {
      resolved[inp.default_param.id] =
        node.params?.[inp.default_param.id] ??
        node.params?.[inp.name] ??
        inp.default_param.default;
    }
  }

  const basicGrouped = new Map<string, ParamSpec[]>();
  const advGrouped = new Map<string, ParamSpec[]>();
  let advancedCount = 0;

  for (const inp of manifest.inputs ?? []) {
    if (!inp.default_param || connectedInputs.has(inp.name)) continue;
    const grp = inp.default_param.group || "Inputs";
    const list = basicGrouped.get(grp) ?? [];
    list.push(inp.default_param);
    basicGrouped.set(grp, list);
  }
  for (const p of manifest.parameters ?? []) {
    if (connectedInputs.has(p.id) || hiddenByFallback.has(p.id)) continue;
    if (!evalVisibleWhen(p.visible_when, resolved)) continue;
    const grp = p.group || "Parameters";
    if (p.advanced) {
      const list = advGrouped.get(grp) ?? [];
      list.push(p);
      advGrouped.set(grp, list);
      advancedCount += 1;
    } else {
      const list = basicGrouped.get(grp) ?? [];
      list.push(p);
      basicGrouped.set(grp, list);
    }
  }

  return (
    <div className="inspector">
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 6,
          marginBottom: 4,
        }}
      >
        <div className="section-title" style={{ marginBottom: 0 }}>
          {node.ui?.label?.trim()
            ? `${node.ui.label.trim()} — ${manifest.name}`
            : manifest.name}
        </div>
        <button
          type="button"
          style={{ padding: "3px 7px", fontSize: 11 }}
          title="Wrap selected node(s) into a Subgraph (Ctrl+G)"
          onClick={() => createSubgraphFromSelected()}
        >
          Subgraph
        </button>
      </div>
      {connectedInputs.size > 0 && (
        <div className="connected-summary">
          <div className="param-group">Connected Inputs</div>
          <div className="connected-chips">
            {Array.from(connectedInputs)
              .sort()
              .map((port) => (
                <span key={port} className="connected-chip">
                  ← {port}
                </span>
              ))}
          </div>
        </div>
      )}
      {Array.from(basicGrouped.entries()).map(([grp, params]) => (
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
      {advancedCount > 0 && (
        <div className="inspector-adv-section">
          <button
            type="button"
            className="inspector-adv-toggle"
            onClick={() => setShowAdvanced((v) => !v)}
            aria-expanded={showAdvanced}
          >
            <span>{showAdvanced ? "▾" : "▸"} Advanced Inputs</span>
            <span className="da-adv-count">{advancedCount}</span>
          </button>
          {showAdvanced &&
            Array.from(advGrouped.entries()).map(([grp, params]) => (
              <div key={`adv:${grp}`}>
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
      )}
    </div>
  );
}
