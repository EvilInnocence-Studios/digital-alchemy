import {
  SUBGRAPH_GENERATOR_PREFIX,
  getSubgraphDefId,
  getSubgraphDefinitions,
  isNodePortSource,
  resolveInputPortSpec,
  resolveManifestForGenerator,
  type GeneratorManifest,
  type GraphDocument,
  type GraphEdge,
  type GraphNode,
  type GraphOutput,
  type SubgraphDefinition,
  type SubgraphInputPort,
  type SubgraphOutputPort,
} from "../types/schema";

export const SUBGRAPH_INPUTS_NODE_ID = "__subgraph_inputs__";
export const SUBGRAPH_OUTPUTS_NODE_ID = "__subgraph_outputs__";
export const SUBGRAPH_ADD_INPUT_HANDLE = "__add_input__";
export const SUBGRAPH_ADD_OUTPUT_HANDLE = "__add_output__";

export interface NodeContainer {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export function getActiveContainer(
  graph: GraphDocument,
  path: string[],
): NodeContainer {
  if (path.length === 0) {
    return { nodes: graph.nodes, edges: graph.edges };
  }
  const defs = getSubgraphDefinitions(graph);
  const def = defs[path[path.length - 1]];
  if (!def) {
    return { nodes: graph.nodes, edges: graph.edges };
  }
  return { nodes: def.nodes, edges: def.edges };
}

function withSubgraphs(
  graph: GraphDocument,
  defs: Record<string, SubgraphDefinition>,
): GraphDocument {
  graph.metadata = { ...(graph.metadata ?? {}), subgraphs: defs };
  return graph;
}

function uniquePortName(existing: Set<string>, base: string): string {
  if (!existing.has(base)) {
    existing.add(base);
    return base;
  }
  let i = 2;
  while (existing.has(`${base}_${i}`)) i += 1;
  const name = `${base}_${i}`;
  existing.add(name);
  return name;
}

function uniqueNodeId(nodes: GraphNode[], prefix: string): string {
  const clean = prefix.toLowerCase().replace(/[^a-z0-9]+/g, "_") || "node";
  let idx = nodes.length + 1;
  while (nodes.some((n) => n.id === `${clean}_${idx}`)) idx += 1;
  return `${clean}_${idx}`;
}

/**
 * Collapses the selected nodes in the currently active graph level (root or nested subgraph)
 * into a reusable ComfyUI-style SubgraphDefinition and replaces them with a single subgraph node.
 */
export function createSubgraphFromSelection(
  graph: GraphDocument,
  activePath: string[],
  selectedIds: string[],
  plugins: Record<string, GeneratorManifest>,
  customName?: string,
): { graph: GraphDocument; subgraphNodeId: string; defId: string } | null {
  const selSet = new Set(selectedIds);
  if (selSet.size === 0) return null;

  const next = structuredClone(graph);
  const defs = { ...getSubgraphDefinitions(next) };
  const activeDefId = activePath.length > 0 ? activePath[activePath.length - 1] : null;
  const container: NodeContainer = activeDefId && defs[activeDefId]
    ? defs[activeDefId]
    : next;

  const selectedNodes = container.nodes.filter((n) => selSet.has(n.id));
  if (selectedNodes.length === 0) return null;

  // Compute centroid so the collapsed subgraph node lands cleanly where the selection sat,
  // and normalize inner node coordinates nicely inside the subgraph editor.
  let sumX = 0;
  let sumY = 0;
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  for (const n of selectedNodes) {
    const x = n.ui?.x ?? 80;
    const y = n.ui?.y ?? 80;
    sumX += x;
    sumY += y;
    minX = Math.min(minX, x);
    maxX = Math.max(maxX, x);
    minY = Math.min(minY, y);
    maxY = Math.max(maxY, y);
  }
  const centroidX = Math.round(sumX / selectedNodes.length);
  const centroidY = Math.round(sumY / selectedNodes.length);

  let defIdx = Object.keys(defs).length + 1;
  while (defs[`subgraph_${defIdx}`]) defIdx += 1;
  const defId = `subgraph_${defIdx}`;
  const defName = customName?.trim() || `Subgraph ${defIdx}`;
  const subgraphNodeId = uniqueNodeId(
    container.nodes.filter((n) => !selSet.has(n.id)),
    "subgraph",
  );

  const internalEdges: GraphEdge[] = [];
  const remainingEdges: GraphEdge[] = [];
  const inputs: SubgraphInputPort[] = [];
  const outputs: SubgraphOutputPort[] = [];
  const usedInNames = new Set<string>();
  const usedOutNames = new Set<string>();
  const inputKeyMap = new Map<string, string>(); // targetNode:targetPort -> exposed input name
  const outputKeyMap = new Map<string, string>(); // sourceNode:sourcePort -> exposed output name

  const getPortSpec = (
    nodeId: string,
    portName: string,
    dir: "in" | "out",
  ): { type: string; cardinality?: "single" | "many" } => {
    const n = selectedNodes.find((item) => item.id === nodeId);
    const m = n ? resolveManifestForGenerator(n.generator, plugins, defs) : undefined;
    if (dir === "in") {
      const spec = resolveInputPortSpec(m, portName);
      return { type: spec?.type ?? "SceneIR", cardinality: spec?.cardinality ?? "single" };
    }
    const spec = m?.outputs?.find((o) => o.name === portName);
    return { type: spec?.type ?? "SceneIR" };
  };

  for (const edge of container.edges) {
    const fromInside = isNodePortSource(edge.from) && selSet.has(edge.from.node);
    const toInside = selSet.has(edge.to.node);

    if (fromInside && toInside) {
      internalEdges.push(edge);
    } else if (!fromInside && toInside) {
      const key = `${edge.to.node}:${edge.to.port}`;
      let exposedName = inputKeyMap.get(key);
      if (!exposedName) {
        const spec = getPortSpec(edge.to.node, edge.to.port, "in");
        exposedName = uniquePortName(usedInNames, edge.to.port);
        inputKeyMap.set(key, exposedName);
        inputs.push({
          name: exposedName,
          type: spec.type,
          targetNode: edge.to.node,
          targetPort: edge.to.port,
          cardinality: spec.cardinality,
        });
      }
      remainingEdges.push({
        ...edge,
        to: { node: subgraphNodeId, port: exposedName },
      });
    } else if (fromInside && !toInside && isNodePortSource(edge.from)) {
      const key = `${edge.from.node}:${edge.from.port}`;
      let exposedName = outputKeyMap.get(key);
      if (!exposedName) {
        const spec = getPortSpec(edge.from.node, edge.from.port, "out");
        exposedName = uniquePortName(usedOutNames, edge.from.port);
        outputKeyMap.set(key, exposedName);
        outputs.push({
          name: exposedName,
          type: spec.type,
          sourceNode: edge.from.node,
          sourcePort: edge.from.port,
        });
      }
      remainingEdges.push({
        ...edge,
        from: { node: subgraphNodeId, port: exposedName },
      });
    } else {
      remainingEdges.push(edge);
    }
  }

  // Rewire exposed_parameters targeting any collapsed node (including nested subgraphs).
  if (next.exposed_parameters && next.exposed_parameters.length > 0) {
    next.exposed_parameters = next.exposed_parameters.map((ep) => {
      if (selSet.has(ep.target_node)) {
        return { ...ep, target_node: `${subgraphNodeId}__${ep.target_node}` };
      }
      // Also handle already-prefixed target_node inside a selected nested subgraph node.
      for (const sid of selSet) {
        if (ep.target_node.startsWith(`${sid}__`)) {
          return { ...ep, target_node: `${subgraphNodeId}__${ep.target_node}` };
        }
      }
      return ep;
    });
  }

  // Rewire graph.outputs (if creating at root level) or parent subgraph outputs (if nested!).
  if (!activeDefId) {
    const nextOutputs: GraphOutput[] = [];
    for (const out of next.outputs ?? []) {
      if (selSet.has(out.node)) {
        const key = `${out.node}:${out.port}`;
        let exposedName = outputKeyMap.get(key);
        if (!exposedName) {
          const spec = getPortSpec(out.node, out.port, "out");
          exposedName = uniquePortName(usedOutNames, out.port);
          outputKeyMap.set(key, exposedName);
          outputs.push({
            name: exposedName,
            type: spec.type,
            sourceNode: out.node,
            sourcePort: out.port,
          });
        }
        nextOutputs.push({ ...out, node: subgraphNodeId, port: exposedName });
      } else {
        nextOutputs.push(out);
      }
    }
    next.outputs = nextOutputs;
  } else if (defs[activeDefId]) {
    const parentDef = defs[activeDefId];
    parentDef.inputs = parentDef.inputs.map((inp) => {
      if (!selSet.has(inp.targetNode)) return inp;
      const key = `${inp.targetNode}:${inp.targetPort}`;
      let exposedName = inputKeyMap.get(key);
      if (!exposedName) {
        exposedName = uniquePortName(usedInNames, inp.targetPort);
        inputKeyMap.set(key, exposedName);
        inputs.push({
          name: exposedName,
          type: inp.type,
          targetNode: inp.targetNode,
          targetPort: inp.targetPort,
          cardinality: inp.cardinality,
        });
      }
      return { ...inp, targetNode: subgraphNodeId, targetPort: exposedName };
    });
    parentDef.outputs = parentDef.outputs.map((out) => {
      if (!selSet.has(out.sourceNode)) return out;
      const key = `${out.sourceNode}:${out.sourcePort}`;
      let exposedName = outputKeyMap.get(key);
      if (!exposedName) {
        exposedName = uniquePortName(usedOutNames, out.sourcePort);
        outputKeyMap.set(key, exposedName);
        outputs.push({
          name: exposedName,
          type: out.type,
          sourceNode: out.sourceNode,
          sourcePort: out.sourcePort,
        });
      }
      return { ...out, sourceNode: subgraphNodeId, sourcePort: exposedName };
    });
  }

  // Shift inner nodes near (280, 120) so Subgraph Inputs (left) & Outputs (right) frame them cleanly.
  const shiftX = 280 - minX;
  const shiftY = 120 - minY;
  const innerNodes = selectedNodes.map((n) => ({
    ...n,
    ui: {
      ...(n.ui ?? { x: 80, y: 80, width: 240, collapsed: false }),
      x: Math.round((n.ui?.x ?? 80) + shiftX),
      y: Math.round((n.ui?.y ?? 80) + shiftY),
      group_id: null,
    },
  }));

  const innerSpanX = Math.max(260, maxX - minX + 280);
  const midInnerY = Math.round(120 + (maxY - minY) * 0.35);

  defs[defId] = {
    id: defId,
    name: defName,
    category: "Subgraphs",
    nodes: innerNodes,
    edges: internalEdges,
    inputs,
    outputs,
    ioUi: {
      inputsPos: { x: 20, y: midInnerY },
      outputsPos: { x: Math.round(280 + innerSpanX + 60), y: midInnerY },
    },
  };

  const subgraphNode: GraphNode = {
    id: subgraphNodeId,
    generator: `${SUBGRAPH_GENERATOR_PREFIX}${defId}`,
    version_req: "^1.0",
    enabled: true,
    seed_offset: 0,
    params: {},
    ui: { x: centroidX, y: centroidY, width: 240, collapsed: false },
  };

  container.nodes = [
    ...container.nodes.filter((n) => !selSet.has(n.id)),
    subgraphNode,
  ];
  container.edges = remainingEdges;

  return {
    graph: withSubgraphs(next, defs),
    subgraphNodeId,
    defId,
  };
}

/**
 * Unpacks (expands) a subgraph node back into its parent container, rewiring all boundary
 * edges and outputs while preserving the reusable SubgraphDefinition in metadata.
 */
export function unpackSubgraphNode(
  graph: GraphDocument,
  activePath: string[],
  subgraphNodeId: string,
): { graph: GraphDocument; unpackedIds: string[] } | null {
  const next = structuredClone(graph);
  const defs = { ...getSubgraphDefinitions(next) };
  const activeDefId = activePath.length > 0 ? activePath[activePath.length - 1] : null;
  const container: NodeContainer = activeDefId && defs[activeDefId]
    ? defs[activeDefId]
    : next;

  const wrapper = container.nodes.find((n) => n.id === subgraphNodeId);
  if (!wrapper) return null;
  const defId = getSubgraphDefId(wrapper.generator);
  if (!defId || !defs[defId]) return null;
  const def = defs[defId];

  const remainingNodes = container.nodes.filter((n) => n.id !== subgraphNodeId);
  const idMap = new Map<string, string>();
  const existingIds = new Set(remainingNodes.map((n) => n.id));

  let minX = Infinity;
  let minY = Infinity;
  for (const n of def.nodes) {
    minX = Math.min(minX, n.ui?.x ?? 0);
    minY = Math.min(minY, n.ui?.y ?? 0);
  }
  const baseX = wrapper.ui?.x ?? 120;
  const baseY = wrapper.ui?.y ?? 120;
  const wrapperSeed = wrapper.seed_offset ?? 0;

  const clonedInnerNodes: GraphNode[] = def.nodes.map((inner) => {
    let candidate = inner.id;
    if (existingIds.has(candidate)) {
      let k = 2;
      while (existingIds.has(`${inner.id}_${k}`)) k += 1;
      candidate = `${inner.id}_${k}`;
    }
    existingIds.add(candidate);
    idMap.set(inner.id, candidate);
    return {
      ...structuredClone(inner),
      id: candidate,
      seed_offset: wrapperSeed + (inner.seed_offset ?? 0),
      ui: {
        ...(inner.ui ?? { x: 0, y: 0, width: 240, collapsed: false }),
        x: Math.round(baseX + ((inner.ui?.x ?? 0) - (Number.isFinite(minX) ? minX : 0))),
        y: Math.round(baseY + ((inner.ui?.y ?? 0) - (Number.isFinite(minY) ? minY : 0))),
      },
    };
  });

  const clonedInnerEdges: GraphEdge[] = def.edges.map((e, i) => ({
    ...structuredClone(e),
    id: `e_unp_${Date.now()}_${i}`,
    from: isNodePortSource(e.from)
      ? { node: idMap.get(e.from.node) ?? e.from.node, port: e.from.port }
      : e.from,
    to: { node: idMap.get(e.to.node) ?? e.to.node, port: e.to.port },
  }));

  const rewiredEdges: GraphEdge[] = [];
  for (const edge of container.edges) {
    let from = edge.from;
    let to = edge.to;
    let valid = true;

    if (isNodePortSource(from) && from.node === subgraphNodeId) {
      const srcPort = from.port;
      const outSpec = def.outputs.find((o) => o.name === srcPort);
      if (outSpec) {
        from = {
          node: idMap.get(outSpec.sourceNode) ?? outSpec.sourceNode,
          port: outSpec.sourcePort,
        };
      } else {
        valid = false;
      }
    }
    if (to.node === subgraphNodeId) {
      const inSpec = def.inputs.find((i) => i.name === to.port);
      if (inSpec) {
        to = {
          node: idMap.get(inSpec.targetNode) ?? inSpec.targetNode,
          port: inSpec.targetPort,
        };
      } else {
        valid = false;
      }
    }
    if (valid) {
      rewiredEdges.push({ ...edge, from, to });
    }
  }

  if (!activeDefId) {
    next.outputs = (next.outputs ?? []).flatMap((out) => {
      if (out.node !== subgraphNodeId) return [out];
      const outSpec = def.outputs.find((o) => o.name === out.port);
      if (!outSpec) return [];
      return [
        {
          ...out,
          node: idMap.get(outSpec.sourceNode) ?? outSpec.sourceNode,
          port: outSpec.sourcePort,
        },
      ];
    });
  }

  if (next.exposed_parameters && next.exposed_parameters.length > 0) {
    const prefix = `${subgraphNodeId}__`;
    next.exposed_parameters = next.exposed_parameters.map((ep) => {
      if (!ep.target_node.startsWith(prefix)) return ep;
      const rest = ep.target_node.slice(prefix.length);
      const sep = rest.indexOf("__");
      if (sep === -1) {
        return { ...ep, target_node: idMap.get(rest) ?? rest };
      }
      const head = rest.slice(0, sep);
      const tail = rest.slice(sep);
      return { ...ep, target_node: `${idMap.get(head) ?? head}${tail}` };
    });
  }

  container.nodes = [...remainingNodes, ...clonedInnerNodes];
  container.edges = [...rewiredEdges, ...clonedInnerEdges];

  return {
    graph: withSubgraphs(next, defs),
    unpackedIds: clonedInnerNodes.map((n) => n.id),
  };
}

/**
 * Recursively expands all ComfyUI-style subgraph nodes into a standard flat GraphDocument
 * so `da-daemon` can validate, execute, cache, and export subgraphs with zero engine changes.
 */
export function flattenGraphForExecution(graph: GraphDocument): GraphDocument {
  const defs = getSubgraphDefinitions(graph);
  if (Object.keys(defs).length === 0) {
    return graph;
  }

  const hasAnySubgraph = graph.nodes.some((n) => getSubgraphDefId(n.generator) !== null);
  if (!hasAnySubgraph) {
    const clean = structuredClone(graph);
    if (clean.metadata) {
      delete clean.metadata.subgraphs;
    }
    return clean;
  }

  function expandContainer(
    nodes: GraphNode[],
    edges: GraphEdge[],
    prefix: string,
    seedOffsetAcc: number,
    visitedDefs: Set<string>,
  ): {
    nodes: GraphNode[];
    edges: GraphEdge[];
    // Maps "<localNodeId>:<port>" -> resolved flat NodePortRef for inputs/outputs
    inputTargetMap: Map<string, { node: string; port: string }>;
    outputSourceMap: Map<string, { node: string; port: string }>;
  } {
    const outNodes: GraphNode[] = [];
    const outEdges: GraphEdge[] = [];
    const inputTargetMap = new Map<string, { node: string; port: string }>();
    const outputSourceMap = new Map<string, { node: string; port: string }>();

    for (const node of nodes) {
      const flatId = prefix ? `${prefix}__${node.id}` : node.id;
      const nodeSeedOffset = seedOffsetAcc + (node.seed_offset ?? 0);
      const defId = getSubgraphDefId(node.generator);

      if (defId && defs[defId] && !visitedDefs.has(defId)) {
        const def = defs[defId];
        const nextVisited = new Set(visitedDefs);
        nextVisited.add(defId);
        const expanded = expandContainer(
          def.nodes,
          def.edges,
          flatId,
          nodeSeedOffset,
          nextVisited,
        );
        outNodes.push(...expanded.nodes);
        outEdges.push(...expanded.edges);

        for (const inp of def.inputs) {
          const innerKey = `${inp.targetNode}:${inp.targetPort}`;
          const resolved = expanded.inputTargetMap.get(innerKey) ?? {
            node: `${flatId}__${inp.targetNode}`,
            port: inp.targetPort,
          };
          inputTargetMap.set(`${node.id}:${inp.name}`, resolved);
        }
        for (const out of def.outputs) {
          const innerKey = `${out.sourceNode}:${out.sourcePort}`;
          const resolved = expanded.outputSourceMap.get(innerKey) ?? {
            node: `${flatId}__${out.sourceNode}`,
            port: out.sourcePort,
          };
          outputSourceMap.set(`${node.id}:${out.name}`, resolved);
        }
      } else {
        outNodes.push({
          ...structuredClone(node),
          id: flatId,
          seed_offset: nodeSeedOffset,
        });
        // Non-subgraph nodes map directly to their own flatId.
        // (Resolved via fallback below if not in maps.)
      }
    }

    for (const edge of edges) {
      let from = edge.from;
      if (isNodePortSource(from)) {
        const srcRef = from;
        const mapped = outputSourceMap.get(`${srcRef.node}:${srcRef.port}`);
        from = mapped ?? {
          node: prefix ? `${prefix}__${srcRef.node}` : srcRef.node,
          port: srcRef.port,
        };
      }
      const mappedTo = inputTargetMap.get(`${edge.to.node}:${edge.to.port}`);
      const to = mappedTo ?? {
        node: prefix ? `${prefix}__${edge.to.node}` : edge.to.node,
        port: edge.to.port,
      };
      outEdges.push({
        ...structuredClone(edge),
        id: prefix ? `${prefix}__${edge.id}` : edge.id,
        from,
        to,
      });
    }

    return { nodes: outNodes, edges: outEdges, inputTargetMap, outputSourceMap };
  }

  const expanded = expandContainer(graph.nodes, graph.edges, "", 0, new Set());
  const flatNodeIds = new Set(expanded.nodes.map((n) => n.id));
  const flatOutputs: GraphOutput[] = (graph.outputs ?? []).map((out) => {
    const mapped = expanded.outputSourceMap.get(`${out.node}:${out.port}`);
    return mapped ? { ...out, node: mapped.node, port: mapped.port } : { ...out };
  });

  // Resolve and keep only valid exposed_parameters against flattened node IDs.
  const flatExposed = (graph.exposed_parameters ?? []).flatMap((ep) => {
    if (flatNodeIds.has(ep.target_node)) return [ep];
    const suffix = `__${ep.target_node}`;
    const matches = expanded.nodes.filter((n) => n.id.endsWith(suffix));
    if (matches.length === 1) {
      return [{ ...ep, target_node: matches[0].id }];
    }
    return [];
  });

  const flat: GraphDocument = {
    ...structuredClone(graph),
    nodes: expanded.nodes,
    edges: expanded.edges,
    outputs: flatOutputs,
    exposed_parameters: flatExposed,
  };
  if (flat.metadata) {
    delete flat.metadata.subgraphs;
  }
  return flat;
}
