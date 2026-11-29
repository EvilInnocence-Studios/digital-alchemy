import { useEffect, useMemo, useRef, useState } from "react";
import {
  Handle,
  Position,
  useUpdateNodeInternals,
  type Node,
  type NodeProps,
} from "@xyflow/react";
import {
  getHiddenFallbackParams,
  getSubgraphDefId,
  isSubgraphGenerator,
  paramTypeToPortType,
  portColor,
  type GeneratorManifest,
  type GraphNode,
  type ParamSpec,
  type ParamValue,
} from "../../types/schema";
import { evalVisibleWhen } from "../../store/graphOps";
import { useEditorStore } from "../../store/useEditorStore";
import { InlineParamWidget } from "./InlineParamWidget";

export interface DaNodeData extends Record<string, unknown> {
  graphNode: GraphNode;
  manifest?: GeneratorManifest;
  hasError: boolean;
  connectedInputs: string[];
}

export type DaFlowNode = Node<DaNodeData, "daNode">;

export function DaNodeCard({ id, data, selected }: NodeProps<DaFlowNode>) {
  const { graphNode, manifest, hasError, connectedInputs } = data;
  const enterSubgraph = useEditorStore((s) => s.enterSubgraph);
  const setNodeParam = useEditorStore((s) => s.setNodeParam);
  const setNodeLabel = useEditorStore((s) => s.setNodeLabel);
  const toggleNodeCollapsed = useEditorStore((s) => s.toggleNodeCollapsed);
  const updateNodeInternals = useUpdateNodeInternals();
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [editingLabel, setEditingLabel] = useState(false);
  const [draftLabel, setDraftLabel] = useState("");
  const labelInputRef = useRef<HTMLInputElement | null>(null);

  const inputs = manifest?.inputs ?? [];
  const outputs = manifest?.outputs ?? [];
  const params = manifest?.parameters ?? [];
  const isSub = isSubgraphGenerator(graphNode.generator);
  const defId = getSubgraphDefId(graphNode.generator);
  const collapsed = Boolean(graphNode.ui?.collapsed);

  const friendlyName = manifest ? manifest.name : graphNode.generator;
  const customLabel = graphNode.ui?.label?.trim() ?? "";
  const hasCustomLabel = customLabel.length > 0 && customLabel !== friendlyName;
  const displayLabel = hasCustomLabel ? customLabel : friendlyName;

  useEffect(() => {
    if (editingLabel && labelInputRef.current) {
      labelInputRef.current.focus();
      labelInputRef.current.select();
    }
  }, [editingLabel]);

  const startEditingLabel = (ev: React.MouseEvent) => {
    ev.stopPropagation();
    setDraftLabel(displayLabel);
    setEditingLabel(true);
  };

  const commitLabel = () => {
    const trimmed = draftLabel.trim();
    const next = trimmed.length === 0 || trimmed === friendlyName ? null : trimmed;
    if ((graphNode.ui?.label ?? null) !== next) {
      setNodeLabel(graphNode.id, next);
    }
    setEditingLabel(false);
  };

  const cancelLabel = () => {
    setEditingLabel(false);
  };

  const connectedSet = useMemo(() => new Set(connectedInputs), [connectedInputs]);

  const resolved = useMemo(() => {
    const out: Record<string, ParamValue> = {};
    for (const p of params) {
      out[p.id] = graphNode.params?.[p.id] ?? p.default;
    }
    for (const inp of inputs) {
      if (inp.default_param) {
        const dp = inp.default_param;
        out[dp.id] =
          graphNode.params?.[dp.id] ??
          graphNode.params?.[inp.name] ??
          dp.default;
      }
    }
    return out;
  }, [params, inputs, graphNode.params]);

  const hiddenByConnectedFallback = useMemo(
    () => getHiddenFallbackParams(manifest, connectedSet),
    [manifest, connectedSet],
  );

  // Visible ComfyUI-style parameter inputs:
  // - Honors `visible_when` predicates
  // - Hides parameters listed in a connected port's `fallback_params` (unless directly wired)
  // - Separates core inputs from advanced inputs (which stay hidden by default unless wired)
  const { basicParams, advancedParams } = useMemo(() => {
    const basic: ParamSpec[] = [];
    const adv: ParamSpec[] = [];
    for (const spec of params) {
      const wired = connectedSet.has(spec.id);
      if (!wired) {
        if (hiddenByConnectedFallback.has(spec.id)) continue;
        if (!evalVisibleWhen(spec.visible_when, resolved)) continue;
      }
      if (spec.advanced && !wired) {
        adv.push(spec);
      } else {
        basic.push(spec);
      }
    }
    return { basicParams: basic, advancedParams: adv };
  }, [params, connectedSet, hiddenByConnectedFallback, resolved]);

  const totalVisibleCount = basicParams.length + advancedParams.length;

  // Keep React Flow handle coordinates synchronized whenever rows or header height change.
  const layoutSig = `${collapsed ? 1 : 0}|${showAdvanced ? 1 : 0}|${hasCustomLabel ? 1 : 0}|${connectedInputs.join(",")}|${basicParams
    .map((p) => p.id)
    .join(",")}|${advancedParams.map((p) => p.id).join(",")}`;
  useEffect(() => {
    updateNodeInternals(id);
  }, [id, layoutSig, updateNodeInternals]);

  const renderParamRow = (spec: ParamSpec) => {
    const isConnected = connectedSet.has(spec.id);
    const pType = paramTypeToPortType(spec.type);
    return (
      <div
        key={spec.id}
        className={`da-widget-row${isConnected ? " connected" : ""}`}
        title={`${spec.label} (${pType})${spec.description ? ` — ${spec.description}` : ""}`}
      >
        <Handle
          type="target"
          position={Position.Left}
          id={`in:${spec.id}`}
          className="da-handle"
          style={{
            background: portColor(pType),
            left: -6,
            top: "50%",
          }}
        />
        <span className="da-widget-lbl">{spec.label}</span>
        {isConnected ? (
          <span className="da-wired-pill">wired</span>
        ) : (
          <InlineParamWidget
            spec={spec}
            value={resolved[spec.id]}
            onChange={(nextVal) => setNodeParam(graphNode.id, spec.id, nextVal)}
          />
        )}
      </div>
    );
  };

  return (
    <div
      className={`da-node-card${selected ? " selected" : ""}${hasError ? " has-error" : ""}${isSub ? " subgraph" : ""}`}
      onDoubleClick={(ev) => {
        if (defId) {
          ev.stopPropagation();
          enterSubgraph(defId);
        }
      }}
    >
      <div className="da-node-hdr">
        <div className="da-node-hdr-row">
          <div
            className="da-node-title"
            title="Double-click to rename node"
            onDoubleClick={startEditingLabel}
          >
            {editingLabel ? (
              <input
                ref={labelInputRef}
                type="text"
                className="nid-edit nodrag nopan nowheel"
                value={draftLabel}
                placeholder={friendlyName}
                onPointerDown={(ev) => ev.stopPropagation()}
                onMouseDown={(ev) => ev.stopPropagation()}
                onClick={(ev) => ev.stopPropagation()}
                onDoubleClick={(ev) => ev.stopPropagation()}
                onChange={(ev) => setDraftLabel(ev.target.value)}
                onBlur={commitLabel}
                onKeyDown={(ev) => {
                  ev.stopPropagation();
                  if (ev.key === "Enter") {
                    ev.preventDefault();
                    commitLabel();
                  } else if (ev.key === "Escape") {
                    ev.preventDefault();
                    cancelLabel();
                  }
                }}
              />
            ) : (
              <div className="nid">{displayLabel}</div>
            )}
            {hasCustomLabel && <div className="ngen">{friendlyName}</div>}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
            {isSub && defId && (
              <button
                type="button"
                className="subgraph-enter-btn nodrag nopan"
                title="Open subgraph (or double-click node)"
                onPointerDown={(ev) => ev.stopPropagation()}
                onClick={(ev) => {
                  ev.stopPropagation();
                  enterSubgraph(defId);
                }}
              >
                ↳ Edit
              </button>
            )}
            {totalVisibleCount > 0 && (
              <button
                type="button"
                className="da-collapse-btn nodrag nopan"
                title={collapsed ? "Expand on-node inputs" : "Collapse on-node inputs"}
                onPointerDown={(ev) => ev.stopPropagation()}
                onClick={(ev) => {
                  ev.stopPropagation();
                  toggleNodeCollapsed(graphNode.id);
                }}
              >
                {collapsed ? "▸" : "▾"}
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Explicit domain/complex I/O ports */}
      {(inputs.length > 0 || outputs.length > 0) && (
        <div className="da-node-ports">
          <div className="da-port-col in">
            {inputs.map((inp) => {
              const isConnected = connectedSet.has(inp.name);
              const showInlineDefault = !isConnected && Boolean(inp.default_param);
              return (
                <div
                  key={inp.name}
                  className={`da-port-row${isConnected ? " connected" : ""}${showInlineDefault ? " has-inline" : ""}`}
                  title={`${inp.name} (${inp.type}${inp.cardinality === "many" ? ", multi" : ""}${inp.required && !inp.default_param ? ", required" : ""})`}
                >
                  <Handle
                    type="target"
                    position={Position.Left}
                    id={`in:${inp.name}`}
                    className="da-handle"
                    style={{
                      background: portColor(inp.type),
                      left: -6,
                      top: "50%",
                    }}
                  />
                  <span className="da-port-lbl">{inp.name}</span>
                  {showInlineDefault && inp.default_param && (
                    <InlineParamWidget
                      spec={inp.default_param}
                      value={resolved[inp.default_param.id]}
                      onChange={(nextVal) =>
                        setNodeParam(graphNode.id, inp.default_param!.id, nextVal)
                      }
                    />
                  )}
                </div>
              );
            })}
          </div>

          <div className="da-port-col out">
            {outputs.map((outp) => (
              <div
                key={outp.name}
                className="da-port-row"
                title={`${outp.name} (${outp.type})`}
              >
                <span className="da-port-lbl">{outp.name}</span>
                <Handle
                  type="source"
                  position={Position.Right}
                  id={`out:${outp.name}`}
                  className="da-handle"
                  style={{
                    background: portColor(outp.type),
                    right: -6,
                    top: "50%",
                  }}
                />
              </div>
            ))}
          </div>
        </div>
      )}

      {/* ComfyUI-style unified parameter inputs:
          - Core inputs shown on node when unconnected, hidden when wired
          - Advanced inputs hidden by default behind the Advanced toggle (unless wired) */}
      {totalVisibleCount > 0 && (
        <div className={`da-node-widgets${collapsed ? " is-collapsed" : ""}`}>
          {basicParams
            .filter((spec) => !collapsed || connectedSet.has(spec.id))
            .map(renderParamRow)}

          {!collapsed && advancedParams.length > 0 && (
            <>
              <button
                type="button"
                className="da-adv-toggle nodrag nopan"
                onPointerDown={(ev) => ev.stopPropagation()}
                onClick={(ev) => {
                  ev.stopPropagation();
                  setShowAdvanced((v) => !v);
                }}
                aria-expanded={showAdvanced}
              >
                <span>{showAdvanced ? "▾" : "▸"} Advanced</span>
                <span className="da-adv-count">{advancedParams.length}</span>
              </button>
              {showAdvanced && advancedParams.map(renderParamRow)}
            </>
          )}
        </div>
      )}
    </div>
  );
}
