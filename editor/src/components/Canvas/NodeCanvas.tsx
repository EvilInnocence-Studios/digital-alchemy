import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Background,
  BackgroundVariant,
  Controls,
  MiniMap,
  ReactFlow,
  ReactFlowProvider,
  applyNodeChanges,
  useReactFlow,
  type Connection,
  type Edge,
  type NodeChange,
  type OnNodeDrag,
  type OnSelectionChangeParams,
} from "@xyflow/react";
import { useEditorStore } from "../../store/useEditorStore";
import {
  getSubgraphDefinitions,
  isNodePortSource,
  portColor,
  portsCompatible,
  resolveInputPortSpec,
  resolveManifestForGenerator,
} from "../../types/schema";
import {
  SUBGRAPH_ADD_INPUT_HANDLE,
  SUBGRAPH_ADD_OUTPUT_HANDLE,
  SUBGRAPH_INPUTS_NODE_ID,
  SUBGRAPH_OUTPUTS_NODE_ID,
  getActiveContainer,
} from "../../store/subgraphOps";
import { DA_PLUGIN_MIME } from "../Palette/PluginPalette";
import { DaGroupNode, type DaGroupFlowNode } from "./DaGroupNode";
import { DaNodeCard, type DaFlowNode } from "./DaNodeCard";
import {
  DaSubgraphIoNode,
  type DaSubgraphIoFlowNode,
} from "./DaSubgraphIoNode";

type AnyFlowNode = DaFlowNode | DaGroupFlowNode | DaSubgraphIoFlowNode;

const nodeTypes = {
  daNode: DaNodeCard,
  daGroup: DaGroupNode,
  daSubgraphIo: DaSubgraphIoNode,
};

function stripPortPrefix(handleId: string | null | undefined, prefix: string): string {
  if (!handleId) return "";
  return handleId.startsWith(prefix) ? handleId.slice(prefix.length) : handleId;
}

function NodeCanvasInner() {
  const graph = useEditorStore((s) => s.graph);
  const plugins = useEditorStore((s) => s.plugins);
  const activeExample = useEditorStore((s) => s.activeExample);
  const activeSubgraphPath = useEditorStore((s) => s.activeSubgraphPath);
  const selectedNodeIds = useEditorStore((s) => s.selectedNodeIds);
  const diagnostics = useEditorStore((s) => s.diagnostics);

  const setSelectedNodeIds = useEditorStore((s) => s.setSelectedNodeIds);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const exitToBreadcrumb = useEditorStore((s) => s.exitToBreadcrumb);
  const addNode = useEditorStore((s) => s.addNode);
  const connectPorts = useEditorStore((s) => s.connectPorts);
  const removeEdge = useEditorStore((s) => s.removeEdge);
  const commitNodePositions = useEditorStore((s) => s.commitNodePositions);

  const { screenToFlowPosition, fitView } = useReactFlow();
  const [dropActive, setDropActive] = useState(false);
  const [flowNodes, setFlowNodes] = useState<AnyFlowNode[]>([]);
  const draggingPositionsRef = useRef<Record<string, { x: number; y: number }>>({});

  const subgraphs = useMemo(() => getSubgraphDefinitions(graph), [graph]);
  const activeDefId =
    activeSubgraphPath.length > 0
      ? activeSubgraphPath[activeSubgraphPath.length - 1]
      : null;
  const activeDef = activeDefId ? subgraphs[activeDefId] : null;

  const errorNodeIds = useMemo(() => {
    const set = new Set<string>();
    for (const d of diagnostics) {
      if (d.severity === "error" && d.node_id) {
        set.add(d.node_id);
        // Also highlight parent subgraph node if an internal flattened node errored.
        const rootPrefix = d.node_id.split("__")[0];
        if (rootPrefix) set.add(rootPrefix);
      }
    }
    return set;
  }, [diagnostics]);

  // Synchronize React Flow nodes for either Root Graph or active Subgraph!
  useEffect(() => {
    if (!graph) {
      setFlowNodes([]);
      return;
    }
    const selSet = new Set(selectedNodeIds);
    const container = getActiveContainer(graph, activeSubgraphPath);

    const groupNodes: DaGroupFlowNode[] =
      activeSubgraphPath.length === 0
        ? (graph.groups ?? []).map((g) => ({
            id: `group:${g.id}`,
            type: "daGroup",
            position: { x: g.x, y: g.y },
            style: { width: g.w, height: g.h, zIndex: -1 },
            data: { label: g.label, color: g.color },
            selectable: false,
            draggable: false,
            focusable: false,
            connectable: false,
          }))
        : [];

    const ioNodes: DaSubgraphIoFlowNode[] = activeDef
      ? [
          {
            id: SUBGRAPH_INPUTS_NODE_ID,
            type: "daSubgraphIo",
            position: activeDef.ioUi?.inputsPos ?? { x: 20, y: 120 },
            selectable: false,
            data: {
              kind: "inputs",
              ports: activeDef.inputs.map((i) => ({ name: i.name, type: i.type })),
            },
          },
          {
            id: SUBGRAPH_OUTPUTS_NODE_ID,
            type: "daSubgraphIo",
            position: activeDef.ioUi?.outputsPos ?? { x: 760, y: 120 },
            selectable: false,
            data: {
              kind: "outputs",
              ports: activeDef.outputs.map((o) => ({ name: o.name, type: o.type })),
            },
          },
        ]
      : [];

    // Track connected input ports per node (edges + subgraph boundary inputs).
    const connectedByNode = new Map<string, Set<string>>();
    const markConnected = (nodeId: string, portName: string) => {
      let set = connectedByNode.get(nodeId);
      if (!set) {
        set = new Set<string>();
        connectedByNode.set(nodeId, set);
      }
      set.add(portName);
    };
    for (const edge of container.edges) {
      markConnected(edge.to.node, edge.to.port);
    }
    if (activeDef) {
      for (const inp of activeDef.inputs) {
        markConnected(inp.targetNode, inp.targetPort);
      }
    }

    const dagNodes: DaFlowNode[] = container.nodes.map((n) => ({
      id: n.id,
      type: "daNode",
      position: { x: n.ui?.x ?? 80, y: n.ui?.y ?? 80 },
      selected: selSet.has(n.id),
      data: {
        graphNode: n,
        manifest: resolveManifestForGenerator(n.generator, plugins, subgraphs),
        hasError: errorNodeIds.has(n.id),
        connectedInputs: Array.from(connectedByNode.get(n.id) ?? []).sort(),
      },
    }));

    setFlowNodes([...groupNodes, ...ioNodes, ...dagNodes]);
  }, [graph, plugins, subgraphs, activeSubgraphPath, activeDef, selectedNodeIds, errorNodeIds]);

  // Fit newly loaded examples or subgraph transitions nicely inside the canvas.
  const scopeKey = `${activeExample}::${activeSubgraphPath.join("/")}`;
  useEffect(() => {
    if (!activeExample) return;
    const t = setTimeout(() => {
      void fitView({ padding: 0.16, duration: 200 });
    }, 35);
    return () => clearTimeout(t);
  }, [scopeKey, activeExample, fitView]);

  const flowEdges: Edge[] = useMemo(() => {
    if (!graph) return [];
    const container = getActiveContainer(graph, activeSubgraphPath);
    const out: Edge[] = [];

    for (const e of container.edges) {
      const from = e.from;
      if (!isNodePortSource(from)) continue;
      const srcNode = container.nodes.find((n) => n.id === from.node);
      const srcManifest = srcNode
        ? resolveManifestForGenerator(srcNode.generator, plugins, subgraphs)
        : undefined;
      const srcType = srcManifest?.outputs?.find((o) => o.name === from.port)?.type;
      out.push({
        id: e.id,
        source: from.node,
        sourceHandle: `out:${from.port}`,
        target: e.to.node,
        targetHandle: `in:${e.to.port}`,
        type: "default",
        style: { stroke: portColor(srcType), strokeWidth: 2.3 },
      });
    }

    // Add visual boundary wires inside an active subgraph connecting Subgraph Inputs/Outputs.
    if (activeDef) {
      for (const inp of activeDef.inputs) {
        out.push({
          id: `sub_in:${inp.name}`,
          source: SUBGRAPH_INPUTS_NODE_ID,
          sourceHandle: `out:${inp.name}`,
          target: inp.targetNode,
          targetHandle: `in:${inp.targetPort}`,
          type: "default",
          style: {
            stroke: portColor(inp.type),
            strokeWidth: 2.3,
            strokeDasharray: "6 3",
          },
        });
      }
      for (const outp of activeDef.outputs) {
        out.push({
          id: `sub_out:${outp.name}`,
          source: outp.sourceNode,
          sourceHandle: `out:${outp.sourcePort}`,
          target: SUBGRAPH_OUTPUTS_NODE_ID,
          targetHandle: `in:${outp.name}`,
          type: "default",
          style: {
            stroke: portColor(outp.type),
            strokeWidth: 2.3,
            strokeDasharray: "6 3",
          },
        });
      }
    }

    return out;
  }, [graph, plugins, subgraphs, activeSubgraphPath, activeDef]);

  const onNodesChange = useCallback(
    (changes: NodeChange<AnyFlowNode>[]) => {
      setFlowNodes((prev) => applyNodeChanges(changes, prev));
      for (const ch of changes) {
        if (ch.type === "position" && ch.position && !ch.id.startsWith("group:")) {
          draggingPositionsRef.current[ch.id] = ch.position;
        }
      }
    },
    [],
  );

  const onNodeDragStop: OnNodeDrag<AnyFlowNode> = useCallback(
    (_ev, _node, nodes) => {
      const updates: Record<string, { x: number; y: number }> = {
        ...draggingPositionsRef.current,
      };
      for (const n of nodes) {
        if (!n.id.startsWith("group:")) {
          updates[n.id] = n.position;
        }
      }
      draggingPositionsRef.current = {};
      if (Object.keys(updates).length > 0) {
        commitNodePositions(updates);
      }
    },
    [commitNodePositions],
  );

  const onSelectionChange = useCallback(
    ({ nodes }: OnSelectionChangeParams) => {
      const ids = nodes
        .filter(
          (n) =>
            !n.id.startsWith("group:") &&
            n.id !== SUBGRAPH_INPUTS_NODE_ID &&
            n.id !== SUBGRAPH_OUTPUTS_NODE_ID,
        )
        .map((n) => n.id);
      const current = useEditorStore.getState().selectedNodeIds;
      const same =
        ids.length === current.length &&
        ids.every((id, i) => current[i] === id);
      if (!same) {
        setSelectedNodeIds(ids);
      }
    },
    [setSelectedNodeIds],
  );

  const isValidConnection = useCallback(
    (conn: Edge | Connection) => {
      if (!graph || !conn.source || !conn.target || conn.source === conn.target) {
        return false;
      }
      const container = getActiveContainer(graph, activeSubgraphPath);
      const srcPort = stripPortPrefix(conn.sourceHandle, "out:");
      const dstPort = stripPortPrefix(conn.targetHandle, "in:");

      // Allow exposing any inner port onto Subgraph Inputs / Subgraph Outputs!
      if (conn.source === SUBGRAPH_INPUTS_NODE_ID) {
        if (conn.target === SUBGRAPH_OUTPUTS_NODE_ID) return false;
        if (srcPort === SUBGRAPH_ADD_INPUT_HANDLE) return true;
        const exposed = activeDef?.inputs.find((i) => i.name === srcPort);
        const dstNode = container.nodes.find((n) => n.id === conn.target);
        const dstSpec = dstNode
          ? resolveInputPortSpec(
              resolveManifestForGenerator(dstNode.generator, plugins, subgraphs),
              dstPort,
            )
          : undefined;
        return Boolean(exposed && dstSpec && portsCompatible(exposed.type, dstSpec.type));
      }
      if (conn.target === SUBGRAPH_OUTPUTS_NODE_ID) {
        if (dstPort === SUBGRAPH_ADD_OUTPUT_HANDLE) return true;
        const exposed = activeDef?.outputs.find((o) => o.name === dstPort);
        const srcNode = container.nodes.find((n) => n.id === conn.source);
        const srcSpec = srcNode
          ? resolveManifestForGenerator(srcNode.generator, plugins, subgraphs)?.outputs?.find(
              (o) => o.name === srcPort,
            )
          : undefined;
        return Boolean(exposed && srcSpec && portsCompatible(srcSpec.type, exposed.type));
      }

      const srcNode = container.nodes.find((n) => n.id === conn.source);
      const dstNode = container.nodes.find((n) => n.id === conn.target);
      if (!srcNode || !dstNode) return false;
      const srcSpec = resolveManifestForGenerator(srcNode.generator, plugins, subgraphs)?.outputs?.find(
        (o) => o.name === srcPort,
      );
      const dstSpec = resolveInputPortSpec(
        resolveManifestForGenerator(dstNode.generator, plugins, subgraphs),
        dstPort,
      );
      if (!srcSpec || !dstSpec) return false;
      return portsCompatible(srcSpec.type, dstSpec.type);
    },
    [graph, plugins, subgraphs, activeSubgraphPath, activeDef],
  );

  const onConnect = useCallback(
    (conn: Connection) => {
      if (!conn.source || !conn.target) return;
      const srcPort = stripPortPrefix(conn.sourceHandle, "out:");
      const dstPort = stripPortPrefix(conn.targetHandle, "in:");
      connectPorts(conn.source, srcPort, conn.target, dstPort);
    },
    [connectPorts],
  );

  const onEdgeClick = useCallback(
    (_ev: React.MouseEvent, edge: Edge) => {
      removeEdge(edge.id);
    },
    [removeEdge],
  );

  const onDragOver = useCallback((ev: React.DragEvent) => {
    if (ev.dataTransfer.types.includes(DA_PLUGIN_MIME)) {
      ev.preventDefault();
      ev.dataTransfer.dropEffect = "copy";
      setDropActive(true);
    }
  }, []);

  const onDragLeave = useCallback(() => {
    setDropActive(false);
  }, []);

  const onDrop = useCallback(
    (ev: React.DragEvent) => {
      ev.preventDefault();
      setDropActive(false);
      const pluginId = ev.dataTransfer.getData(DA_PLUGIN_MIME);
      if (!pluginId) return;
      const manifest = resolveManifestForGenerator(pluginId, plugins, subgraphs);
      if (!manifest) return;
      const pos = screenToFlowPosition({ x: ev.clientX, y: ev.clientY });
      addNode(manifest, pos.x - 120, pos.y - 24);
    },
    [plugins, subgraphs, screenToFlowPosition, addNode],
  );

  return (
    <main
      className={`canvas-wrap${dropActive ? " drop-target" : ""}`}
      onDragOver={onDragOver}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
    >
      {activeSubgraphPath.length > 0 && (
        <div className="canvas-breadcrumbs">
          <button
            type="button"
            className="crumb-back"
            onClick={() => exitToBreadcrumb(activeSubgraphPath.length - 1)}
          >
            ← Back
          </button>
          <button
            type="button"
            className="crumb-link"
            onClick={() => exitToBreadcrumb(0)}
          >
            {graph?.name || "Root Graph"}
          </button>
          {activeSubgraphPath.map((defId, idx) => {
            const label = subgraphs[defId]?.name ?? defId;
            const isLast = idx === activeSubgraphPath.length - 1;
            return (
              <span key={defId} className="crumb-seg">
                <span className="crumb-sep">›</span>
                <button
                  type="button"
                  className={`crumb-link${isLast ? " active" : ""}`}
                  onClick={() => exitToBreadcrumb(idx + 1)}
                >
                  {label}
                </button>
              </span>
            );
          })}
        </div>
      )}

      <ReactFlow
        nodes={flowNodes}
        edges={flowEdges}
        nodeTypes={nodeTypes}
        onNodesChange={onNodesChange}
        onNodeDragStop={onNodeDragStop}
        onSelectionChange={onSelectionChange}
        onConnect={onConnect}
        isValidConnection={isValidConnection}
        onEdgeClick={onEdgeClick}
        onPaneClick={clearSelection}
        panOnDrag
        zoomOnScroll
        selectionOnDrag={false}
        selectionKeyCode="Shift"
        multiSelectionKeyCode={["Control", "Meta"]}
        deleteKeyCode={null}
        minZoom={0.2}
        maxZoom={2.5}
        proOptions={{ hideAttribution: true }}
        colorMode="dark"
      >
        <Background
          variant={BackgroundVariant.Dots}
          gap={22}
          size={1.2}
          color="#273144"
        />
        <Controls showInteractive={false} />
        <MiniMap
          pannable
          zoomable
          nodeColor={(n) =>
            n.type === "daGroup"
              ? "transparent"
              : n.type === "daSubgraphIo"
                ? "#7c5cff"
                : "#3b4c6b"
          }
          maskColor="rgba(10, 13, 19, 0.72)"
        />
      </ReactFlow>
      <div className="canvas-hint">
        Drag nodes from folders · Ctrl+click multi-select · Ctrl+G create subgraph · Del removes · Click wire to delete
      </div>
    </main>
  );
}

export function NodeCanvas() {
  return (
    <ReactFlowProvider>
      <NodeCanvasInner />
    </ReactFlowProvider>
  );
}
