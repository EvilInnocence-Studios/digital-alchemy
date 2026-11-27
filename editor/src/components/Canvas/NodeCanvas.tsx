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
import { isNodePortSource, portColor } from "../../types/schema";
import { DA_PLUGIN_MIME } from "../Palette/PluginPalette";
import { DaGroupNode, type DaGroupFlowNode } from "./DaGroupNode";
import { DaNodeCard, type DaFlowNode } from "./DaNodeCard";

type AnyFlowNode = DaFlowNode | DaGroupFlowNode;

const nodeTypes = {
  daNode: DaNodeCard,
  daGroup: DaGroupNode,
};

function stripPortPrefix(handleId: string | null | undefined, prefix: string): string {
  if (!handleId) return "";
  return handleId.startsWith(prefix) ? handleId.slice(prefix.length) : handleId;
}

function NodeCanvasInner() {
  const graph = useEditorStore((s) => s.graph);
  const plugins = useEditorStore((s) => s.plugins);
  const activeExample = useEditorStore((s) => s.activeExample);
  const selectedNodeIds = useEditorStore((s) => s.selectedNodeIds);
  const diagnostics = useEditorStore((s) => s.diagnostics);

  const setSelectedNodeIds = useEditorStore((s) => s.setSelectedNodeIds);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const addNode = useEditorStore((s) => s.addNode);
  const connectPorts = useEditorStore((s) => s.connectPorts);
  const removeEdge = useEditorStore((s) => s.removeEdge);
  const commitNodePositions = useEditorStore((s) => s.commitNodePositions);

  const { screenToFlowPosition, fitView } = useReactFlow();
  const [dropActive, setDropActive] = useState(false);
  const [flowNodes, setFlowNodes] = useState<AnyFlowNode[]>([]);
  const draggingPositionsRef = useRef<Record<string, { x: number; y: number }>>({});

  const errorNodeIds = useMemo(() => {
    const set = new Set<string>();
    for (const d of diagnostics) {
      if (d.severity === "error" && d.node_id) set.add(d.node_id);
    }
    return set;
  }, [diagnostics]);

  // Synchronize React Flow nodes whenever graph, plugins, selection, or diagnostics change.
  useEffect(() => {
    if (!graph) {
      setFlowNodes([]);
      return;
    }
    const selSet = new Set(selectedNodeIds);
    const groupNodes: DaGroupFlowNode[] = (graph.groups ?? []).map((g) => ({
      id: `group:${g.id}`,
      type: "daGroup",
      position: { x: g.x, y: g.y },
      style: { width: g.w, height: g.h, zIndex: -1 },
      data: { label: g.label, color: g.color },
      selectable: false,
      draggable: false,
      focusable: false,
      connectable: false,
    }));

    const dagNodes: DaFlowNode[] = graph.nodes.map((n) => ({
      id: n.id,
      type: "daNode",
      position: { x: n.ui?.x ?? 80, y: n.ui?.y ?? 80 },
      selected: selSet.has(n.id),
      data: {
        graphNode: n,
        manifest: plugins[n.generator],
        hasError: errorNodeIds.has(n.id),
      },
    }));

    setFlowNodes([...groupNodes, ...dagNodes]);
  }, [graph, plugins, selectedNodeIds, errorNodeIds]);

  // Fit newly loaded examples nicely inside the canvas.
  useEffect(() => {
    if (!activeExample) return;
    const t = setTimeout(() => {
      void fitView({ padding: 0.16, duration: 220 });
    }, 30);
    return () => clearTimeout(t);
  }, [activeExample, fitView]);

  const flowEdges: Edge[] = useMemo(() => {
    if (!graph) return [];
    const out: Edge[] = [];
    for (const e of graph.edges) {
      const from = e.from;
      if (!isNodePortSource(from)) continue;
      const srcNode = graph.nodes.find((n) => n.id === from.node);
      const srcType = srcNode
        ? plugins[srcNode.generator]?.outputs?.find((o) => o.name === from.port)?.type
        : undefined;
      const stroke = portColor(srcType);
      out.push({
        id: e.id,
        source: from.node,
        sourceHandle: `out:${from.port}`,
        target: e.to.node,
        targetHandle: `in:${e.to.port}`,
        type: "default",
        style: { stroke, strokeWidth: 2.3 },
      });
    }
    return out;
  }, [graph, plugins]);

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
        .filter((n) => !n.id.startsWith("group:"))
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
      const srcPort = stripPortPrefix(conn.sourceHandle, "out:");
      const dstPort = stripPortPrefix(conn.targetHandle, "in:");
      const srcNode = graph.nodes.find((n) => n.id === conn.source);
      const dstNode = graph.nodes.find((n) => n.id === conn.target);
      if (!srcNode || !dstNode) return false;
      const srcSpec = plugins[srcNode.generator]?.outputs?.find((o) => o.name === srcPort);
      const dstSpec = plugins[dstNode.generator]?.inputs?.find((i) => i.name === dstPort);
      if (!srcSpec || !dstSpec) return false;
      return srcSpec.type === dstSpec.type;
    },
    [graph, plugins],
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
      const manifest = plugins[pluginId];
      if (!manifest) return;
      const pos = screenToFlowPosition({ x: ev.clientX, y: ev.clientY });
      addNode(manifest, pos.x - 120, pos.y - 24);
    },
    [plugins, screenToFlowPosition, addNode],
  );

  return (
    <main
      className={`canvas-wrap${dropActive ? " drop-target" : ""}`}
      onDragOver={onDragOver}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
    >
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
          nodeColor={(n) => (n.type === "daGroup" ? "transparent" : "#3b4c6b")}
          maskColor="rgba(10, 13, 19, 0.72)"
        />
      </ReactFlow>
      <div className="canvas-hint">
        Drag plugins to add · Ctrl+click multi-select · Shift+drag box-select · Del removes · Click wire to delete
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
