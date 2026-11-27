import { create } from "zustand";
import type {
  GeneratorManifest,
  GraphDocument,
  ParamValue,
  ValidationDiagnostic,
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

export type StatusKind = "" | "ok" | "err";

interface EditorState {
  plugins: Record<string, GeneratorManifest>;
  examples: Record<string, GraphDocument>;
  activeExample: string;
  graph: GraphDocument | null;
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

export const useEditorStore = create<EditorState>((set, get) => ({
  plugins: {},
  examples: {},
  activeExample: "",
  graph: null,
  undoStack: [],
  redoStack: [],
  selectedNodeIds: [],
  diagnostics: [],
  seedMode: "fixed",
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

  addNode: (manifest, x, y) => {
    const { graph, undoStack } = get();
    if (!graph) return;
    const { graph: next, nodeId } = addNodeToGraph(graph, manifest, x, y);
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      selectedNodeIds: [nodeId],
      statusText: `Added ${nodeId}`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  deleteSelectedNodes: () => {
    const { selectedNodeIds } = get();
    get().deleteNodesById(selectedNodeIds);
  },

  deleteNodesById: (ids) => {
    const { graph, undoStack, selectedNodeIds } = get();
    if (!graph || ids.length === 0) return;
    const idSet = new Set(ids);
    const next = deleteNodesFromGraph(graph, idSet);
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
    const { graph, plugins, undoStack } = get();
    if (!graph) return;
    const res = connectPortsInGraph(
      graph,
      plugins,
      sourceNode,
      sourcePort,
      targetNode,
      targetPort,
    );
    if (!res.changed) {
      if (res.reason) {
        set({ statusText: res.reason, statusKind: "err" });
      }
      return;
    }
    set({
      graph: res.graph,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
      statusText: `Connected ${sourceNode}.${sourcePort} -> ${targetNode}.${targetPort}`,
      statusKind: "ok",
    });
    void get().revalidate();
  },

  removeEdge: (edgeId) => {
    const { graph, undoStack } = get();
    if (!graph) return;
    const next = removeEdgeFromGraph(graph, edgeId);
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
    void get().revalidate();
  },

  commitNodePositions: (updates) => {
    const { graph, undoStack } = get();
    if (!graph || Object.keys(updates).length === 0) return;
    const next = updateNodePositionsInGraph(graph, updates);
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
  },

  setNodeParam: (nodeId, paramId, value) => {
    const { graph, undoStack } = get();
    if (!graph) return;
    const next = updateNodeParamInGraph(graph, nodeId, paramId, value);
    set({
      graph: next,
      undoStack: pushHistory(graph, undoStack),
      redoStack: [],
    });
    void get().revalidate();
  },

  undo: () => {
    const { graph, undoStack, redoStack } = get();
    if (undoStack.length === 0) return;
    const prev = undoStack[undoStack.length - 1];
    const nextUndo = undoStack.slice(0, -1);
    set({
      graph: prev,
      undoStack: nextUndo,
      redoStack: graph ? [...redoStack, structuredClone(graph)] : redoStack,
      selectedNodeIds: [],
      statusText: "Undo",
      statusKind: "",
    });
    void get().revalidate();
  },

  redo: () => {
    const { graph, undoStack, redoStack } = get();
    if (redoStack.length === 0) return;
    const restored = redoStack[redoStack.length - 1];
    const nextRedo = redoStack.slice(0, -1);
    set({
      graph: restored,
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
      const diagnostics = await validateGraph(graph);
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

    let seedVal = Number.isFinite(state.graph.seed) ? Math.max(0, state.graph.seed) : 0;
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

    const runGraph: GraphDocument = { ...state.graph, seed: seedVal };
    set({
      graph: runGraph,
      isRunning: true,
      statusText: `Running (${format})...`,
      statusKind: "",
    });

    try {
      const { record, artifact } = await submitAndPollJob(
        runGraph,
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
        a.download = `${runGraph.graph_id}.${format}`;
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
    const blob = new Blob([JSON.stringify(graph, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${graph.graph_id}.dagraph.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  },
}));
