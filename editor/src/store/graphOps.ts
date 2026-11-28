import type {
  GeneratorManifest,
  GraphDocument,
  GraphNode,
  ParamValue,
  VisibleWhen,
} from "../types/schema";
import {
  isNodePortSource,
  portsCompatible,
  resolveInputPortSpec,
} from "../types/schema";

export function evalVisibleWhen(
  vw: VisibleWhen | null | undefined,
  resolved: Record<string, ParamValue>,
): boolean {
  if (!vw) return true;
  const val = resolved[vw.param];
  if (val === undefined) return true;
  if (vw.eq !== undefined && vw.eq !== null && val !== vw.eq) return false;
  if (vw.ne !== undefined && vw.ne !== null && val === vw.ne) return false;
  if (vw.in !== undefined && vw.in !== null && !vw.in.includes(val)) return false;
  if (vw.gt !== undefined && vw.gt !== null && !(Number(val) > vw.gt)) return false;
  if (vw.lt !== undefined && vw.lt !== null && !(Number(val) < vw.lt)) return false;
  return true;
}

export function generateUniqueNodeId(
  graph: GraphDocument,
  category: string,
): string {
  const leaf = category.split("/").filter(Boolean).pop() ?? category;
  const prefix = leaf.toLowerCase().replace(/[^a-z0-9]+/g, "_") || "node";
  let idx = graph.nodes.length + 1;
  while (graph.nodes.some((n) => n.id === `${prefix}_${idx}`)) {
    idx += 1;
  }
  return `${prefix}_${idx}`;
}

export function addNodeToGraph(
  graph: GraphDocument,
  manifest: GeneratorManifest,
  x: number,
  y: number,
): { graph: GraphDocument; nodeId: string } {
  const next = structuredClone(graph);
  const nodeId = generateUniqueNodeId(next, manifest.category);
  const params: Record<string, ParamValue> = {};
  for (const p of manifest.parameters ?? []) {
    params[p.id] = structuredClone(p.default);
  }
  const node: GraphNode = {
    id: nodeId,
    generator: manifest.id,
    version_req: "^0.1",
    enabled: true,
    seed_offset: (next.nodes.length + 1) * 10,
    params,
    ui: { x: Math.round(x), y: Math.round(y), width: 240, collapsed: false },
  };
  next.nodes.push(node);
  if ((manifest.outputs ?? []).some((o) => o.name === "scene")) {
    next.outputs = next.outputs ?? [];
    next.outputs.push({
      node: nodeId,
      port: "scene",
      layer: manifest.category.toLowerCase(),
    });
  }
  return { graph: next, nodeId };
}

export function deleteNodesFromGraph(
  graph: GraphDocument,
  idsToDelete: Set<string>,
): GraphDocument {
  if (idsToDelete.size === 0) return graph;
  const next = structuredClone(graph);
  next.nodes = next.nodes.filter((n) => !idsToDelete.has(n.id));
  next.edges = next.edges.filter((e) => {
    const fromMatches = isNodePortSource(e.from) && idsToDelete.has(e.from.node);
    const toMatches = idsToDelete.has(e.to.node);
    return !fromMatches && !toMatches;
  });
  next.outputs = (next.outputs ?? []).filter((o) => !idsToDelete.has(o.node));
  if (next.exposed_parameters) {
    next.exposed_parameters = next.exposed_parameters.filter((ep) => {
      if (idsToDelete.has(ep.target_node)) return false;
      for (const delId of idsToDelete) {
        if (ep.target_node.startsWith(`${delId}__`)) return false;
      }
      return true;
    });
  }
  return next;
}

export function connectPortsInGraph(
  graph: GraphDocument,
  plugins: Record<string, GeneratorManifest>,
  sourceNodeId: string,
  sourcePort: string,
  targetNodeId: string,
  targetPort: string,
): { graph: GraphDocument; changed: boolean; reason?: string } {
  if (sourceNodeId === targetNodeId) {
    return { graph, changed: false, reason: "Cannot connect a node to itself" };
  }
  const srcNode = graph.nodes.find((n) => n.id === sourceNodeId);
  const dstNode = graph.nodes.find((n) => n.id === targetNodeId);
  if (!srcNode || !dstNode) {
    return { graph, changed: false, reason: "Node not found" };
  }
  const srcSpec = plugins[srcNode.generator]?.outputs?.find(
    (o) => o.name === sourcePort,
  );
  const dstSpec = resolveInputPortSpec(plugins[dstNode.generator], targetPort);
  if (srcSpec && dstSpec && !portsCompatible(srcSpec.type, dstSpec.type)) {
    return {
      graph,
      changed: false,
      reason: `Port type mismatch (${srcSpec.type} -> ${dstSpec.type})`,
    };
  }

  const exists = graph.edges.some(
    (e) =>
      isNodePortSource(e.from) &&
      e.from.node === sourceNodeId &&
      e.from.port === sourcePort &&
      e.to.node === targetNodeId &&
      e.to.port === targetPort,
  );
  if (exists) {
    return { graph, changed: false };
  }

  const next = structuredClone(graph);
  const cardinality = dstSpec?.cardinality ?? "single";
  if (cardinality !== "many") {
    next.edges = next.edges.filter(
      (e) => !(e.to.node === targetNodeId && e.to.port === targetPort),
    );
  }
  next.edges.push({
    id: `e_${Date.now()}_${Math.floor(Math.random() * 10000)}`,
    from: { node: sourceNodeId, port: sourcePort },
    to: { node: targetNodeId, port: targetPort },
  });
  return { graph: next, changed: true };
}

export function removeEdgeFromGraph(
  graph: GraphDocument,
  edgeId: string,
): GraphDocument {
  const next = structuredClone(graph);
  next.edges = next.edges.filter((e) => e.id !== edgeId);
  return next;
}

export function updateNodePositionsInGraph(
  graph: GraphDocument,
  updates: Record<string, { x: number; y: number }>,
): GraphDocument {
  const next = structuredClone(graph);
  for (const node of next.nodes) {
    const pos = updates[node.id];
    if (pos) {
      node.ui = {
        ...(node.ui ?? { x: pos.x, y: pos.y, width: 240, collapsed: false }),
        x: Math.round(pos.x),
        y: Math.round(pos.y),
      };
    }
  }
  return next;
}

export function updateNodeParamInGraph(
  graph: GraphDocument,
  nodeId: string,
  paramId: string,
  value: ParamValue,
): GraphDocument {
  const next = structuredClone(graph);
  const target = next.nodes.find((n) => n.id === nodeId);
  if (target) {
    target.params = { ...(target.params ?? {}), [paramId]: value };
  }
  return next;
}
