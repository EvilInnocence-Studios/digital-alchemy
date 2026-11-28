import { describe, expect, it } from "vitest";
import type { GeneratorManifest, GraphDocument } from "../types/schema";
import {
  createSubgraphFromSelection,
  flattenGraphForExecution,
  unpackSubgraphNode,
} from "../store/subgraphOps";

const PLUGINS: Record<string, GeneratorManifest> = {
  "com.da.landscape.erosion": {
    id: "com.da.landscape.erosion",
    version: "0.1.0",
    name: "Eroded Landscape",
    category: "Environment/Landscape",
    outputs: [
      { name: "heightfield", type: "Heightfield" },
      { name: "scene", type: "SceneIR" },
    ],
  },
  "com.da.building.modular": {
    id: "com.da.building.modular",
    version: "0.1.0",
    name: "Modular Building",
    category: "Architecture/Buildings",
    inputs: [{ name: "terrain", type: "Heightfield", cardinality: "single" }],
    outputs: [
      { name: "scene", type: "SceneIR" },
      { name: "floorplan", type: "FloorplanGraph" },
      { name: "exclusion_mask", type: "Polygon2D" },
    ],
  },
  "com.da.room.interior": {
    id: "com.da.room.interior",
    version: "0.1.0",
    name: "Room & Interior",
    category: "Architecture/Interiors",
    inputs: [{ name: "floorplan", type: "FloorplanGraph", cardinality: "single" }],
    outputs: [{ name: "scene", type: "SceneIR" }],
  },
  "com.da.plant.vegetation": {
    id: "com.da.plant.vegetation",
    version: "0.1.0",
    name: "Botanical Forest",
    category: "Environment/Vegetation",
    inputs: [
      { name: "terrain", type: "Heightfield", cardinality: "single" },
      { name: "exclusion_mask", type: "Polygon2D", cardinality: "many" },
    ],
    outputs: [{ name: "scene", type: "SceneIR" }],
  },
};

function sampleGraph(): GraphDocument {
  return {
    graph_id: "cottage_scene",
    name: "Cottage Scene",
    seed: 1337,
    nodes: [
      { id: "landscape_01", generator: "com.da.landscape.erosion", params: {}, ui: { x: 0, y: 0 } },
      { id: "cottage_01", generator: "com.da.building.modular", params: {}, ui: { x: 300, y: 0 } },
      { id: "interior_01", generator: "com.da.room.interior", params: {}, ui: { x: 600, y: 0 } },
      { id: "forest_01", generator: "com.da.plant.vegetation", params: {}, ui: { x: 600, y: 260 } },
    ],
    edges: [
      { id: "e1", from: { node: "landscape_01", port: "heightfield" }, to: { node: "cottage_01", port: "terrain" } },
      { id: "e2", from: { node: "cottage_01", port: "floorplan" }, to: { node: "interior_01", port: "floorplan" } },
      { id: "e3", from: { node: "cottage_01", port: "exclusion_mask" }, to: { node: "forest_01", port: "exclusion_mask" } },
      { id: "e4", from: { node: "landscape_01", port: "heightfield" }, to: { node: "forest_01", port: "terrain" } },
    ],
    outputs: [
      { node: "landscape_01", port: "scene", layer: "landscape" },
      { node: "cottage_01", port: "scene", layer: "buildings" },
      { node: "interior_01", port: "scene", layer: "interiors" },
      { node: "forest_01", port: "scene", layer: "vegetation" },
    ],
    exposed_parameters: [
      { id: "cottage_floors", label: "Floors", target_node: "cottage_01", target_param: "floors" },
      { id: "tree_count", label: "Trees", target_node: "forest_01", target_param: "scatter_count" },
    ],
  };
}

describe("ComfyUI-style subgraphs", () => {
  it("converts selection into a subgraph, remaps exposed_parameters, flattens cleanly, and unpacks back", () => {
    const g0 = sampleGraph();
    const created = createSubgraphFromSelection(
      g0,
      [],
      ["cottage_01", "interior_01"],
      PLUGINS,
      "Cottage Complex",
    );
    expect(created).not.toBeNull();
    const { graph: g1, subgraphNodeId } = created!;

    // Root now has 3 nodes: landscape_01, forest_01, and the new subgraph node.
    expect(g1.nodes).toHaveLength(3);
    expect(g1.nodes.some((n) => n.id === subgraphNodeId)).toBe(true);
    expect(g1.exposed_parameters?.find((e) => e.id === "cottage_floors")?.target_node).toBe(
      `${subgraphNodeId}__cottage_01`,
    );

    // Flattening expands back to 4 executable nodes with all 4 wires, 4 outputs, & valid exposed_parameters!
    const flat = flattenGraphForExecution(g1);
    expect(flat.nodes).toHaveLength(4);
    expect(flat.edges).toHaveLength(4);
    expect(flat.outputs).toHaveLength(4);
    expect(flat.nodes.some((n) => n.id === `${subgraphNodeId}__cottage_01`)).toBe(true);
    expect(flat.nodes.some((n) => n.id === `${subgraphNodeId}__interior_01`)).toBe(true);
    const flatIds = new Set(flat.nodes.map((n) => n.id));
    for (const ep of flat.exposed_parameters ?? []) {
      expect(flatIds.has(ep.target_node)).toBe(true);
    }

    // Unpacking restores all 4 nodes AND un-prefixes exposed_parameters back to cottage_01!
    const unpacked = unpackSubgraphNode(g1, [], subgraphNodeId);
    expect(unpacked).not.toBeNull();
    expect(unpacked!.graph.nodes).toHaveLength(4);
    expect(unpacked!.graph.edges).toHaveLength(4);
    expect(unpacked!.graph.outputs).toHaveLength(4);
    expect(
      unpacked!.graph.exposed_parameters?.find((e) => e.id === "cottage_floors")?.target_node,
    ).toBe("cottage_01");
  });
});
