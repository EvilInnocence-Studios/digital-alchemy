import { describe, expect, it } from "vitest";
import type { GeneratorManifest, GraphDocument } from "../types/schema";
import {
  addNodeToGraph,
  connectPortsInGraph,
  deleteNodesFromGraph,
  evalVisibleWhen,
} from "../store/graphOps";

const PLUGINS: Record<string, GeneratorManifest> = {
  "com.da.landscape.erosion": {
    id: "com.da.landscape.erosion",
    version: "0.1.0",
    name: "Eroded Landscape",
    category: "Landscape",
    outputs: [
      { name: "scene", type: "SceneIR" },
      { name: "heightfield", type: "Heightfield" },
    ],
    parameters: [{ id: "size_x", label: "Size X", type: "float", default: 64 }],
  },
  "com.da.building.skyscraper": {
    id: "com.da.building.skyscraper",
    version: "0.1.0",
    name: "Skyscraper",
    category: "Architecture",
    inputs: [
      { name: "terrain", type: "Heightfield", cardinality: "single" },
      { name: "exclusion_mask", type: "Polygon2D", cardinality: "many" },
    ],
    outputs: [
      { name: "scene", type: "SceneIR" },
      { name: "exclusion_mask", type: "Polygon2D" },
    ],
    parameters: [],
  },
  "com.da.util.value_int": {
    id: "com.da.util.value_int",
    version: "0.1.0",
    name: "Int Value",
    category: "Utilities/Values",
    outputs: [{ name: "value", type: "Int" }],
    parameters: [{ id: "value", label: "Value", type: "int", default: 10 }],
  },
  "com.da.util.tag_filter": {
    id: "com.da.util.tag_filter",
    version: "0.1.0",
    name: "Tag Filter",
    category: "Utilities/Tagging",
    inputs: [{ name: "items", type: "Any", cardinality: "many" }],
    outputs: [{ name: "matched", type: "Any" }],
    parameters: [],
  },
};

function baseGraph(): GraphDocument {
  return {
    graph_id: "test_graph",
    name: "Test Graph",
    seed: 100,
    nodes: [
      {
        id: "landscape_1",
        generator: "com.da.landscape.erosion",
        params: { size_x: 64 },
        ui: { x: 0, y: 0 },
      },
      {
        id: "tower_1",
        generator: "com.da.building.skyscraper",
        params: {},
        ui: { x: 300, y: 0 },
      },
    ],
    edges: [],
    outputs: [{ node: "tower_1", port: "scene", layer: "architecture" }],
  };
}

describe("graphOps", () => {
  it("adds nodes with collision-free IDs and wires valid ports", () => {
    const g0 = baseGraph();
    const { graph: g1, nodeId } = addNodeToGraph(
      g0,
      PLUGINS["com.da.landscape.erosion"],
      120,
      240,
    );
    expect(nodeId).toBe("landscape_3");
    expect(g1.nodes.find((n) => n.id === nodeId)?.ui).toMatchObject({
      x: 120,
      y: 240,
    });

    const ok = connectPortsInGraph(
      g1,
      PLUGINS,
      "landscape_1",
      "heightfield",
      "tower_1",
      "terrain",
    );
    expect(ok.changed).toBe(true);
    expect(ok.graph.edges).toHaveLength(1);

    // Replacing a single-cardinality input replaces the existing edge cleanly.
    const replaced = connectPortsInGraph(
      ok.graph,
      PLUGINS,
      nodeId,
      "heightfield",
      "tower_1",
      "terrain",
    );
    expect(replaced.changed).toBe(true);
    expect(replaced.graph.edges).toHaveLength(1);

    // Type mismatch is rejected.
    const bad = connectPortsInGraph(
      replaced.graph,
      PLUGINS,
      "landscape_1",
      "scene",
      "tower_1",
      "terrain",
    );
    expect(bad.changed).toBe(false);
  });

  it("deletes multiple nodes and cleans up dangling edges and outputs", () => {
    const g0 = baseGraph();
    const { graph: wired } = connectPortsInGraph(
      g0,
      PLUGINS,
      "landscape_1",
      "heightfield",
      "tower_1",
      "terrain",
    );
    const cleaned = deleteNodesFromGraph(wired, new Set(["tower_1"]));
    expect(cleaned.nodes).toHaveLength(1);
    expect(cleaned.edges).toHaveLength(0);
    expect(cleaned.outputs).toHaveLength(0);
  });

  it("evaluates visible_when predicates accurately", () => {
    expect(
      evalVisibleWhen({ param: "crown_style", in: ["auto", "spire"] }, { crown_style: "spire" }),
    ).toBe(true);
    expect(
      evalVisibleWhen({ param: "crown_style", in: ["auto", "spire"] }, { crown_style: "helipad" }),
    ).toBe(false);
    expect(evalVisibleWhen({ param: "podium_floors", gt: 0 }, { podium_floors: 2 })).toBe(true);
    expect(evalVisibleWhen({ param: "podium_floors", gt: 0 }, { podium_floors: 0 })).toBe(false);
  });

  it("allows connecting any concrete port type to/from wildcard Any ports", () => {
    const g0 = baseGraph();
    const { graph: g1, nodeId: filterId } = addNodeToGraph(
      g0,
      PLUGINS["com.da.util.tag_filter"],
      180,
      100,
    );
    const inConn = connectPortsInGraph(
      g1,
      PLUGINS,
      "landscape_1",
      "heightfield",
      filterId,
      "items",
    );
    expect(inConn.changed).toBe(true);
    const outConn = connectPortsInGraph(
      inConn.graph,
      PLUGINS,
      filterId,
      "matched",
      "tower_1",
      "terrain",
    );
    expect(outConn.changed).toBe(true);
    expect(outConn.graph.edges).toHaveLength(2);
  });

  it("allows wiring an Int value output directly into a Float parameter input (ComfyUI-style)", () => {
    const g0 = baseGraph();
    const { graph: g1, nodeId: intId } = addNodeToGraph(
      g0,
      PLUGINS["com.da.util.value_int"],
      40,
      40,
    );
    const conn = connectPortsInGraph(
      g1,
      PLUGINS,
      intId,
      "value",
      "landscape_1",
      "size_x",
    );
    expect(conn.changed).toBe(true);
    expect(conn.graph.edges).toHaveLength(1);
    expect(conn.graph.edges[0].to).toEqual({ node: "landscape_1", port: "size_x" });
  });
});
