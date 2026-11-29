import { create } from "zustand";
import {
  buildSubgraphManifest,
  getSubgraphDefId,
  getSubgraphDefinitions,
  isNodePortSource,
  portsCompatible,
  resolveInputPortSpec,
  resolveManifestForGenerator,
  type GeneratorManifest,
  type GraphDocument,
  type ParamValue,
  type SubgraphDefinition,
  type ValidationDiagnostic,
} from "../types/schema";
import type { CacheStats, ExportFormat, SeedMode } from "../types/daemon";
import {
  fetchExamples,
  fetchPlugins,
  submitAndPollJob,
  validateGraph,
} from "../api/daemonClient";
import {
  addNodeToGraph,
  connectPortsInGraph,
  deleteNodesFromGraph,
  removeEdgeFromGraph,
  updateNodeParamInGraph,
  updateNodePositionsInGraph,
} from "./graphOps";
import {
  SUBGRAPH_ADD_INPUT_HANDLE,
  SUBGRAPH_ADD_OUTPUT_HANDLE,
  SUBGRAPH_INPUTS_NODE_ID,
  SUBGRAPH_OUTPUTS_NODE_ID,
  createSubgraphFromSelection,
  flattenGraphForExecution,
  unpackSubgraphNode,
} from "./subgraphOps";

export type StatusKind = "" | "ok" | "err";

interface EditorState {
  plugins: Record<string, GeneratorManifest>;
  examples: Record<string, GraphDocument>;
  activeExample: string;
  graph: GraphDocument | null;
  activeSubgraphPath: string[];
  undoStack: GraphDocument[];
  redoStack: GraphDocument[];
  selectedNodeIds: string[];
  diagnostics: ValidationDiagnostic[];
  seedMode: SeedMode;
  lod: number;
  statusText: string;
  statusKind: StatusKind;
  isRunning: boolean;
  previewFullscreen: boolean;
  glbBuffer: ArrayBuffer | null;
  glbRevision: number;
  cacheStats: CacheStats | null;

  init: () => Promise<void>;
  loadExample: (name: string) => void;
  setSeed: (seed: number) => void;
  setSeedMode: (mode: SeedMode) => void;
  setLod: (lod: number) => void;
  setStatus: (text: string, kind?: StatusKind) => void;
  setPreviewFullscreen: (enabled: boolean) => void;

  setSelectedNodeIds: (ids: string[]) => void;
  clearSelection: () => void;

  enterSubgraph: (defId: string) => void;
  exitToBreadcrumb: (depth: number) => void;
  createSubgraphFromSelected: (name?: string) => void;
  unpackSubgraph: (nodeId: string) => void;
  renameSubgraph: (defId: string, name: string) => void;
  setNodeSeedOffset: (nodeId: string, seedOffset: number) => void;

  addNode: (manifest: GeneratorManifest, x: number, y: number) => void;
  deleteSelectedNodes: () => void;
  deleteNodesById: (ids: string[]) => void;
  connectPorts: (
    sourceNode: string,
    sourcePort: string,
    targetNode: string,
    targetPort: string,
  ) => void;
  removeEdge: (edgeId: string) => void;
  commitNodePositions: (updates: Record<string, { x: number; y: number }>) => void;
  setNodeParam: (nodeId: string, paramId: string, value: ParamValue) => void;
  setNodeLabel: (nodeId: string, label: string | null) => void;
  toggleNodeCollapsed: (nodeId: string) => void;

  undo: () => void;
  redo: () => void;
  revalidate: () => Promise<void>;
  runGenerate: (format: ExportFormat, previewInViewport: boolean) => Promise<void>;
  downloadGraphJson: () => void;
}

const MAX_HISTORY = 50;

function pushHistory(
  current: GraphDocument | null,
  stack: GraphDocument[],
): GraphDocument[] {
  if (!current) return stack;
  const next = [...stack, structuredClone(current)];
  return next.length > MAX_HISTORY ? next.slice(next.length - MAX_HISTORY) : next;
}

function allManifestsMap(
  plugins: Record<string, GeneratorManifest>,
  graph: GraphDocument | null,
): Record<string, GeneratorManifest> {
  const defs = getSubgraphDefinitions(graph);
  const out: Record<string, GeneratorManifest> = { ...plugins };
  for (const def of Object.values(defs)) {
    const m = buildSubgraphManifest(def);
    out[m.id] = m;
  }
  return out;
}

function mutateActiveScope(
  graph: GraphDocument,
  activePath: string[],
  fn: (scope: GraphDocument, activeDef: SubgraphDefinition | null) => GraphDocument,
): GraphDocument {
  if (activePath.length === 0) {
    return fn(graph, null);
  }
  const defId = activePath[activePath.length - 1];
  const defs = getSubgraphDefinitions(graph);
  const def = defs[defId];
  if (!def) {
    return fn(graph, null);
  }
  const virtualDoc: GraphDocument = {
    graph_id: def.id,
    name: def.name,
    seed: graph.seed,
    nodes: def.nodes,
    edges: def.edges,
    outputs: [],
  };
  const updatedVirtual = fn(virtualDoc, def);
  const next = structuredClone(graph);
  const nextDefs = { ...getSubgraphDefinitions(next) };
  const nextDef = structuredClone(nextDefs[defId]);
  nextDef.nodes = updatedVirtual.nodes;
  nextDef.edges = updatedVirtual.edges;
  // Clean up any exposed subgraph I/O ports targeting deleted internal nodes.
  const remainingNodeIds = new Set(nextDef.nodes.map((n) => n.id));
  nextDef.inputs = nextDef.inputs.filter((inp) => remainingNodeIds.has(inp.targetNode));
  nextDef.outputs = nextDef.outputs.filter((out) => remainingNodeIds.has(out.sourceNode));
  nextDefs[defId] = nextDef;
  next.metadata = { ...(next.metadata ?? {}), subgraphs: nextDefs };
  return next;
}

export const useEditorStore = create<EditorState>((set, get) => ({
  plugins: {},
  examples: {},
  activeExample: "",
  graph: null,
  activeSubgraphPath: [],
  undoStack: [],
  redoStack: [],
  selectedNodeIds: [],
  diagnostics: [],
  seedMode: "randomize",
  lod: 0,
  statusText: "Connecting...",
  statusKind: "",
  isRunning: false,
  previewFullscreen: false,
  glbBuffer: null,
  glbRevision: 0,
  cacheStats: null,

  init: async () => {
    try {
      const [plugins, examples] = await Promise.all([
        fetchPlugins(),
        fetchExamples(),
      ]);
      const names = Object.keys(examples).sort();
      const initial = examples["hillside-cottage.dagraph.json"]
        ? "hillside-cottage.dagraph.json"
        : names[0] ?? "";
      set({
        plugins,
        examples,
        statusText: `Connected (${Object.keys(plugins).length} plugins)`,
        statusKind: "ok",
      });
      if (initial) {
        get().loadExample(initial);
      }
    } catch (err) {
      set({
        statusText: `Init failed: ${err instanceof Error ? err.message : String(err)}`,
        statusKind: "err",
      });
    }
  },

  loadExample: (name) => {
    const ex = get().examples[name];
    if (!ex) return;
    const cloned = structuredClone(ex);
    const firstId = cloned.nodes[0]?.id;
    set({
      activeExample: name,
      graph: cloned,
      activeSubgraphPath: [],
      undoStack: [],
      redoStack: [],
      selectedNodeIds: firstId ? [firstId] : [],
    });
    void get().revalidate();
  },

  setSeed: (seed) => {
    const { graph } = get();
    if (!graph) return;
    const clamped = Number.isNaN(seed) || seed < 0 ? 0 : Math.floor(seed);
    set({ graph: { ...graph, seed: clamped } });
  },

  setSeedMode: (seedMode) => set({ seedMode }),
  setLod: (lod) => set({ lod }),
  setStatus: (statusText, statusKind = "") => set({ statusText, statusKind }),
  setPreviewFullscreen: (previewFullscreen) => set({ previewFullscreen }),

  setSelectedNodeIds: (selectedNodeIds) => set({ selectedNodeIds }),
  clearSelection: () => set({ selectedNodeIds: [] }),

  enterSubgraph: (defId) => {
    const { graph, activeSubgraphPath } = get();
    if (!graph) return;
    const defs = getSubgraphDefinitions(graph);
    if (!defs[defId]) return;
    if (activeSubgraphPath.includes(defId)) return;
    set({
      activeSubgraphPath: [...activeSubgraphPath, defId],
      selectedNodeIds: [],
      statusText: `Editing subgraph '${defs[defId].name}'`,
      statusKind: "",
    });
  },

  exitToBreadcrumb: (depth) => {
    const { activeSubgraphPath } = get();
    const clamped = Math.max(0, Math.min(depth, activeSubgraphPath.length));
    set({
      activeSubgraphPath: activeSubgraphPath.slice(0, clamped),
      selectedNodeIds: [],
    });
  },

  createSubgraphFromSelected: (name) => {
    const { graph, activeSubgraphPath, selectedNodeIds, plugins, undoStack } = get();
    if (!graph || selectedNodeIds.length === 0) return;
    const res = createSubgraphFromSelection(
      graph,
      activeSubgraphPath,
      selectedNodeIds,
      plugins,
      name,
    );
    if (!res) return;
    set({
      graph: res.graph,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      selectedNodeIds: [res.subgraphNodeId],
      statusText: `Created subgraph '${res.defId}' (double-click to edit)`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  unpackSubgraph: (nodeId) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;
    const res = unpackSubgraphNode(graph, activeSubgraphPath, nodeId);
    if (!res) return;
    set({
      graph: res.graph,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      selectedNodeIds: res.unpackedIds,
      statusText: `Unpacked subgraph (${res.unpackedIds.length} nodes)`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  renameSubgraph: (defId, name) => {
    const { graph, undoStack } = get();
    if (!graph) return;
    const next = structuredClone(graph);
    const defs = { ...getSubgraphDefinitions(next) };
    if (!defs[defId]) return;
    defs[defId] = { ...defs[defId], name };
    next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
  },

  setNodeSeedOffset: (nodeId, seedOffset) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;
    const val = Number.isNaN(seedOffset) || seedOffset < 0 ? 0 : Math.floor(seedOffset);
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) => {
      const cloned = structuredClone(scope);
      const target = cloned.nodes.find((n) => n.id === nodeId);
      if (target) target.seed_offset = val;
      return cloned;
    });
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
  },

  addNode: (manifest, x, y) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;
    // Prevent direct self-recursion when dragging a subgraph into itself.
    const draggedDefId = getSubgraphDefId(manifest.id);
    if (draggedDefId && activeSubgraphPath.includes(draggedDefId)) {
      set({
        statusText: "Cannot nest a subgraph inside itself",
        statusKind: "err",
      });
      return;
    }

    let createdId = "";
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) => {
      const res = addNodeToGraph(scope, manifest, x, y);
      createdId = res.nodeId;
      return res.graph;
    });
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      selectedNodeIds: createdId ? [createdId] : [],
      statusText: `Added ${createdId}`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  deleteSelectedNodes: () => {
    get().deleteNodesById(get().selectedNodeIds);
  },

  deleteNodesById: (ids) => {
    const { graph, activeSubgraphPath, undoStack, selectedNodeIds } = get();
    const filtered = ids.filter(
      (id) => id !== SUBGRAPH_INPUTS_NODE_ID && id !== SUBGRAPH_OUTPUTS_NODE_ID,
    );
    if (!graph || filtered.length === 0) return;
    const idSet = new Set(filtered);
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) =>
      deleteNodesFromGraph(scope, idSet),
    );
    const remainingSel = selectedNodeIds.filter((id) => !idSet.has(id));
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      selectedNodeIds: remainingSel,
      statusText: `Deleted ${idSet.size} node${idSet.size === 1 ? "" : "s"}`,
      statusKind: "",
    });
    void get().revalidate();
  },

  connectPorts: (sourceNode, sourcePort, targetNode, targetPort) => {
    const { graph, activeSubgraphPath, plugins, undoStack } = get();
    if (!graph) return;

    // Special ComfyUI-style Subgraph Inputs / Outputs virtual boundary node wiring!
    if (
      activeSubgraphPath.length > 0 &&
      (sourceNode === SUBGRAPH_INPUTS_NODE_ID || targetNode === SUBGRAPH_OUTPUTS_NODE_ID)
    ) {
      const defId = activeSubgraphPath[activeSubgraphPath.length - 1];
      const next = structuredClone(graph);
      const defs = { ...getSubgraphDefinitions(next) };
      const def = defs[defId];
      if (!def) return;

      if (sourceNode === SUBGRAPH_INPUTS_NODE_ID) {
        const innerNode = def.nodes.find((n) => n.id === targetNode);
        const manifest = innerNode
          ? resolveManifestForGenerator(innerNode.generator, plugins, defs)
          : undefined;
        const inSpec = resolveInputPortSpec(manifest, targetPort);
        if (!inSpec) return;

        if (sourcePort === SUBGRAPH_ADD_INPUT_HANDLE) {
          let name = targetPort;
          let idx = 2;
          while (def.inputs.some((i) => i.name === name)) {
            name = `${targetPort}_${idx++}`;
          }
          def.inputs.push({
            name,
            type: inSpec.type,
            targetNode,
            targetPort,
            cardinality: inSpec.cardinality ?? "single",
          });
          next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
          set({
            graph: next,
            undoStack: pushHistory(graph, undoStack),
            redoStack: [],
            statusText: `Exposed subgraph input '${name}' (${inSpec.type})`,
            statusKind: "ok",
          });
          void get().revalidate();
          return;
        }
        // Rebind existing exposed input to the newly wired inner target port.
        const existing = def.inputs.find((i) => i.name === sourcePort);
        if (existing && portsCompatible(existing.type, inSpec.type)) {
          existing.targetNode = targetNode;
          existing.targetPort = targetPort;
          next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
          set({
            graph: next,
            undoStack: pushHistory(graph, undoStack),
            redoStack: [],
            statusText: `Rebound subgraph input '${existing.name}' -> ${targetNode}.${targetPort}`,
            statusKind: "ok",
          });
          void get().revalidate();
        }
        return;
      }

      if (targetNode === SUBGRAPH_OUTPUTS_NODE_ID) {
        const innerNode = def.nodes.find((n) => n.id === sourceNode);
        const manifest = innerNode
          ? resolveManifestForGenerator(innerNode.generator, plugins, defs)
          : undefined;
        const outSpec = manifest?.outputs?.find((o) => o.name === sourcePort);
        if (!outSpec) return;

        if (targetPort === SUBGRAPH_ADD_OUTPUT_HANDLE) {
          let name = sourcePort;
          let idx = 2;
          while (def.outputs.some((o) => o.name === name)) {
            name = `${sourcePort}_${idx++}`;
          }
          def.outputs.push({
            name,
            type: outSpec.type,
            sourceNode,
            sourcePort,
          });
          next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
          set({
            graph: next,
            undoStack: pushHistory(graph, undoStack),
            redoStack: [],
            statusText: `Exposed subgraph output '${name}' (${outSpec.type})`,
            statusKind: "ok",
          });
          void get().revalidate();
          return;
        }
        const existing = def.outputs.find((o) => o.name === targetPort);
        if (existing && portsCompatible(outSpec.type, existing.type)) {
          existing.sourceNode = sourceNode;
          existing.sourcePort = sourcePort;
          next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
          set({
            graph: next,
            undoStack: pushHistory(graph, undoStack),
            redoStack: [],
            statusText: `Rebound subgraph output '${existing.name}' <- ${sourceNode}.${sourcePort}`,
            statusKind: "ok",
          });
          void get().revalidate();
        }
        return;
      }
    }

    const manifests = allManifestsMap(plugins, graph);
    let changed = false;
    let reason: string | undefined;
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) => {
      const res = connectPortsInGraph(
        scope,
        manifests,
        sourceNode,
        sourcePort,
        targetNode,
        targetPort,
      );
      changed = res.changed;
      reason = res.reason;
      return res.graph;
    });
    if (!changed) {
      if (reason) set({ statusText: reason, statusKind: "err" });
      return;
    }
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      statusText: `Connected ${sourceNode}.${sourcePort} -> ${targetNode}.${targetPort}`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  removeEdge: (edgeId) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;

    // Removing a virtual subgraph I/O wire removes that exposed boundary port!
    if (
      activeSubgraphPath.length > 0 &&
      (edgeId.startsWith("sub_in:") || edgeId.startsWith("sub_out:"))
    ) {
      const defId = activeSubgraphPath[activeSubgraphPath.length - 1];
      const next = structuredClone(graph);
      const defs = { ...getSubgraphDefinitions(next) };
      const def = defs[defId];
      if (!def) return;
      if (edgeId.startsWith("sub_in:")) {
        const portName = edgeId.slice("sub_in:".length);
        def.inputs = def.inputs.filter((i) => i.name !== portName);
      } else {
        const portName = edgeId.slice("sub_out:".length);
        def.outputs = def.outputs.filter((o) => o.name !== portName);
      }
      next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
      set({
        graph: next,
        undoStack: pushHistory(graph, undoStack),
        redoStack: [],
        statusText: "Removed exposed subgraph port",
        statusKind: "",
      });
      void get().revalidate();
      return;
    }

    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) =>
      removeEdgeFromGraph(scope, edgeId),
    );
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
    void get().revalidate();
  },

  commitNodePositions: (updates) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph || Object.keys(updates).length === 0) return;

    // Separate virtual Subgraph Inputs/Outputs position drags from regular nodes.
    const nodeUpdates: Record<string, { x: number; y: number }> = {};
    let inputsPos: { x: number; y: number } | undefined;
    let outputsPos: { x: number; y: number } | undefined;
    for (const [id, pos] of Object.entries(updates)) {
      if (id === SUBGRAPH_INPUTS_NODE_ID) inputsPos = pos;
      else if (id === SUBGRAPH_OUTPUTS_NODE_ID) outputsPos = pos;
      else nodeUpdates[id] = pos;
    }

    let next = graph;
    if (Object.keys(nodeUpdates).length > 0) {
      next = mutateActiveScope(next, activeSubgraphPath, (scope) =>
        updateNodePositionsInGraph(scope, nodeUpdates),
      );
    }
    if ((inputsPos || outputsPos) && activeSubgraphPath.length > 0) {
      const defId = activeSubgraphPath[activeSubgraphPath.length - 1];
      next = structuredClone(next);
      const defs = { ...getSubgraphDefinitions(next) };
      const def = defs[defId];
      if (def) {
        def.ioUi = {
          inputsPos: inputsPos
            ? { x: Math.round(inputsPos.x), y: Math.round(inputsPos.y) }
            : def.ioUi?.inputsPos ?? { x: 20, y: 120 },
          outputsPos: outputsPos
            ? { x: Math.round(outputsPos.x), y: Math.round(outputsPos.y) }
            : def.ioUi?.outputsPos ?? { x: 760, y: 120 },
        };
        next.metadata = { ...(next.metadata ?? {}), subgraphs: defs };
      }
    }
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
  },

  setNodeParam: (nodeId, paramId, value) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) =>
      updateNodeParamInGraph(scope, nodeId, paramId, value),
    );
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
    void get().revalidate();
  },

  setNodeLabel: (nodeId, label) => {
    const { graph, activeSubgraphPath, undoStack } = get();
    if (!graph) return;
    const cleaned = label?.trim() || null;
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) => {
      const cloned = structuredClone(scope);
      const target = cloned.nodes.find((n) => n.id === nodeId);
      if (target) {
        target.ui = {
          ...(target.ui ?? { x: 80, y: 80, width: 268, collapsed: false }),
          label: cleaned,
        };
      }
      return cloned;
    });
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
  },

  toggleNodeCollapsed: (nodeId) => {
    const { graph, activeSubgraphPath } = get();
    if (!graph) return;
    const next = mutateActiveScope(graph, activeSubgraphPath, (scope) => {
      const cloned = structuredClone(scope);
      const target = cloned.nodes.find((n) => n.id === nodeId);
      if (target) {
        target.ui = {
          ...(target.ui ?? { x: 80, y: 80, width: 268, collapsed: false }),
          collapsed: !target.ui?.collapsed,
        };
      }
      return cloned;
    });
    set({ graph: next });
  },

  undo: () => {
    const { graph, undoStack, redoStack, activeSubgraphPath } = get();
    if (undoStack.length === 0) return;
    const prev = undoStack[undoStack.length - 1];
    const nextUndo = undoStack.slice(0, -1);
    const defs = getSubgraphDefinitions(prev);
    const validPath = activeSubgraphPath.filter((id) => Boolean(defs[id]));
    set({
      graph: prev,
      activeSubgraphPath: validPath,
      undoStack: nextUndo,
      redoStack: graph ? [...redoStack, structuredClone(graph)] : redoStack,
      selectedNodeIds: [],
      statusText: "Undo",
      statusKind: "",
    });
    void get().revalidate();
  },

  redo: () => {
    const { graph, undoStack, redoStack, activeSubgraphPath } = get();
    if (redoStack.length === 0) return;
    const restored = redoStack[redoStack.length - 1];
    const nextRedo = redoStack.slice(0, -1);
    const defs = getSubgraphDefinitions(restored);
    const validPath = activeSubgraphPath.filter((id) => Boolean(defs[id]));
    set({
      graph: restored,
      activeSubgraphPath: validPath,
      undoStack: graph ? [...undoStack, structuredClone(graph)] : undoStack,
      redoStack: nextRedo,
      selectedNodeIds: [],
      statusText: "Redo",
      statusKind: "",
    });
    void get().revalidate();
  },

  revalidate: async () => {
    const { graph } = get();
    if (!graph) return;
    try {
      const executable = flattenGraphForExecution(graph);
      const diagnostics = await validateGraph(executable);
      set({ diagnostics });
    } catch (err) {
      set({
        statusText: `Validate error: ${err instanceof Error ? err.message : String(err)}`,
        statusKind: "err",
      });
    }
  },

  runGenerate: async (format, previewInViewport) => {
    const state = get();
    if (!state.graph || state.isRunning) return;

    let seedVal = Number.isFinite(state.graph.seed)
      ? Math.max(0, state.graph.seed)
      : 0;
    if (previewInViewport) {
      if (state.seedMode === "increment") {
        seedVal = (seedVal + 1) % 1_000_000;
      } else if (state.seedMode === "randomize") {
        if (window.crypto?.getRandomValues) {
          const arr = new Uint32Array(1);
          window.crypto.getRandomValues(arr);
          seedVal = arr[0] % 1_000_000;
        } else {
          seedVal = Math.floor(Math.random() * 1_000_000);
        }
      }
    }

    const updatedGraph: GraphDocument = { ...state.graph, seed: seedVal };
    const executable = flattenGraphForExecution(updatedGraph);
    set({
      graph: updatedGraph,
      isRunning: true,
      statusText: `Running (${format})...`,
      statusKind: "",
    });

    try {
      const { record, artifact } = await submitAndPollJob(
        executable,
        state.lod,
        format,
        (stage, progress) => {
          set({
            statusText: `${stage} (${Math.round(progress * 100)}%)`,
            statusKind: "",
          });
        },
      );

      set({
        isRunning: false,
        cacheStats: {
          nodesExecuted: record.nodes_executed ?? 0,
          cacheHits: record.cache_hits ?? 0,
          l2CacheHits: record.l2_cache_hits ?? 0,
        },
        statusText: `Ready (${record.content_hash?.slice(0, 10) ?? "ok"})`,
        statusKind: "ok",
      });

      if (previewInViewport && format === "glb") {
        set((s) => ({
          glbBuffer: artifact,
          glbRevision: s.glbRevision + 1,
        }));
      } else {
        const blob = new Blob([artifact]);
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `${updatedGraph.graph_id}.${format}`;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 5000);
      }
    } catch (err) {
      set({
        isRunning: false,
        statusText: `Failed: ${err instanceof Error ? err.message : String(err)}`,
        statusKind: "err",
      });
    }
  },

  downloadGraphJson: () => {
    const { graph } = get();
    if (!graph) return;
    // Also check no dangling host_binding assumptions; saves full GraphDocument including metadata.subgraphs!
    const clean = structuredClone(graph);
    clean.edges = clean.edges.filter((e) => e.from && (isNodePortSource(e.from) || "host_binding" in e.from));
    const blob = new Blob([JSON.stringify(clean, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${clean.graph_id}.dagraph.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  },
}));
