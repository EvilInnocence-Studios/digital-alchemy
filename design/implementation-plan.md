# Digital Alchemy — Detailed Implementation Plan

> **Status:** Approved Technical Direction  
> **Companion Document:** [architecture.md](./architecture.md)  
> **Locked-In Stack:** Rust Core (Edition 2024, C ABI + WASM Component Model), Authoring/DCC Focus, Daz Script + Local IPC Daemon for Daz Studio, Node-Editor-Ready JSON Graph Schema.

---

## 1. Locked-In Technical Decisions & Scope

| Decision Area | Chosen Direction | Architectural Implications |
| :--- | :--- | :--- |
| **Core Runtime Language** | **Rust** (Cargo Workspace, MSRV 1.85+, Edition 2024) | Memory-safe inside third-party host processes; single codebase compiles to native C ABI (`cdylib`), CLI, daemon, and WASM host (`wasmtime`). |
| **Primary Use Case** | **Authoring / DCC Workflows** (Blender, Daz Studio, Poser, Unity Editor) | Prioritize quad/SubD topology, native instancing, asset library kitbashing, non-destructive re-generation, and responsive editor UX over mobile/console runtime constraints. |
| **Daz Studio Integration** | **Daz Script + Local IPC Daemon (`da-daemon`) + `.duf` Emission** | Avoids Daz C++ SDK / Qt MSVC ABI lock-in; native `.duf` generation gives full SubD, UV, Iray material, and `DzInstanceNode` fidelity with minimal Daz Script boilerplate. |
| **Graph & Schema Format** | **JSON (`*.dagraph.json`) with Node-Editor Metadata** | Human-editable and version-control friendly today; carries explicit port topology, canvas layout metadata, groups, and exposed graph parameters so a visual node editor can read/write the exact same format later without migrations. |
| **Python Host FFI Strategy** | **Stable C ABI (`ctypes` + buffer views)** for Blender & Poser | One `libda_core` binary works across every Blender/Poser Python 3.x minor version without rebuilding CPython wheels per host version, while still enabling zero-copy `memoryview`/NumPy transfers. |

---

## 2. Repository & Cargo Workspace Structure

```text
proc-gen/
├── Cargo.toml                        # Rust workspace manifest
├── design/
│   ├── architecture.md               # High-level architectural blueprint
│   └── implementation-plan.md        # This detailed engineering plan
├── schemas/                          # Published JSON Schemas (auto-generated + validated in CI)
│   ├── graph.v1.schema.json          # *.dagraph.json schema
│   ├── manifest.v1.schema.json       # generator.manifest.json schema
│   └── asset-catalog.v1.schema.json  # Host asset catalog interchange schema
├── wit/
│   └── da-generator.wit             # WASM Component Model plugin contract
├── crates/
│   ├── da-schema/                   # Graph, manifest, param, and catalog types + validation
│   ├── da-ir/                       # Universal Scene IR, canonical math, glTF/OBJ/DUF writers
│   ├── da-stdlib/                   # Deterministic RNG, noise, 2D/3D geometry, solvers, BVH
│   ├── da-core/                     # DAG compiler, scheduler, cache, plugin registry, wasmtime host
│   ├── da-plugin-sdk/               # Authoring SDK & derive macros for Rust/WASM plugins
│   ├── da-ffi/                      # extern "C" C ABI + cbindgen headers (da_core.h)
│   ├── da-daemon/                   # Local HTTP/WS IPC server + staging manager
│   └── da-cli/                      # Developer & batch CLI (run, validate, daemon, init-plugin)
├── plugins/                          # First-party reference generators
│   ├── da-gen-landscape/            # Heightfield, erosion, biome masks, terrain mesh
│   ├── da-gen-building/             # Footprint -> structure, straight-skeleton roof, facade instances
│   ├── da-gen-room/                 # Floorplan + AssetCatalog furniture/prop constraint solver
│   └── da-gen-plant/                # Branching skeleton + leaf instances (compiled to .wasm)
├── bridges/
│   ├── blender/                      # Blender 3.6+/4.x addon (Python + ctypes)
│   ├── unity/                        # Unity Editor UPM package (C# + P/Invoke)
│   ├── daz/                          # Daz Studio scripts + daemon client + AssetCatalog scanner
│   └── poser/                        # Poser 12/13+ Python 3 addon (ctypes + daemon fallback)
├── examples/
│   ├── hillside-cottage.dagraph.json
│   └── canonical-fixture.dagraph.json
└── tests/
    ├── integration/                  # End-to-end Rust DAG + WASM + daemon tests
    └── fixtures/                     # Golden IR hashes & cross-host orientation fixtures
```

---

## 3. Core Data Contracts & Specifications

### 3.1 Node-Editor-Ready Graph JSON Format (`*.dagraph.json`)

Every graph file separates **execution semantics** (`nodes`, `edges`, `exposed_parameters`, `host_bindings`) from **visual editor state** (`ui`, `groups`). The runtime ignores `ui`/`groups`, while any future node editor preserves and updates them losslessly.

```json
{
  "$schema": "../schemas/graph.v1.schema.json",
  "schema_version": "1.0.0",
  "graph_id": "hillside_cottage",
  "name": "Hillside Cottage Scene",
  "seed": 1337,
  "exposed_parameters": [
    {
      "id": "global_roughness",
      "label": "Terrain Roughness",
      "target_node": "terrain_01",
      "target_param": "roughness",
      "group": "Landscape"
    }
  ],
  "host_bindings": {
    "inputs": [
      {
        "binding_id": "user_road_spline",
        "port_type": "CurveSet",
        "optional": true,
        "description": "Optional hand-drawn road curve from the host scene"
      },
      {
        "binding_id": "furniture_catalog",
        "port_type": "AssetCatalog",
        "optional": true,
        "description": "Host asset library descriptors for interior furnishing"
      }
    ]
  },
  "nodes": [
    {
      "id": "terrain_01",
      "generator": "com.da.landscape.erosion",
      "version_req": "^0.1",
      "enabled": true,
      "seed_offset": 0,
      "params": {
        "size_x": 128.0,
        "size_z": 128.0,
        "resolution": 257,
        "roughness": 0.55,
        "erosion_iterations": 25000
      },
      "ui": {
        "x": 100.0,
        "y": 140.0,
        "width": 240.0,
        "collapsed": false,
        "group_id": "grp_env"
      }
    },
    {
      "id": "cottage_01",
      "generator": "com.da.building.modular",
      "version_req": "^0.1",
      "enabled": true,
      "seed_offset": 10,
      "params": {
        "floors": 2,
        "roof_style": "gable",
        "wall_material": "stone_cottage_wall"
      },
      "ui": {
        "x": 440.0,
        "y": 140.0,
        "width": 240.0,
        "collapsed": false,
        "group_id": "grp_arch"
      }
    },
    {
      "id": "interior_01",
      "generator": "com.da.room.interior",
      "version_req": "^0.1",
      "enabled": true,
      "seed_offset": 20,
      "params": {
        "style": "rustic",
        "clutter_density": 0.4
      },
      "ui": {
        "x": 780.0,
        "y": 220.0,
        "width": 240.0,
        "collapsed": false,
        "group_id": "grp_arch"
      }
    }
  ],
  "edges": [
    {
      "id": "e1",
      "from": { "node": "terrain_01", "port": "heightfield" },
      "to": { "node": "cottage_01", "port": "terrain" }
    },
    {
      "id": "e2",
      "from": { "node": "cottage_01", "port": "floorplan" },
      "to": { "node": "interior_01", "port": "floorplan" }
    },
    {
      "id": "e3",
      "from": { "host_binding": "furniture_catalog" },
      "to": { "node": "interior_01", "port": "asset_catalog" }
    }
  ],
  "outputs": [
    { "node": "terrain_01", "port": "scene", "layer": "terrain" },
    { "node": "cottage_01", "port": "scene", "layer": "buildings" },
    { "node": "interior_01", "port": "scene", "layer": "interiors" }
  ],
  "groups": [
    { "id": "grp_env", "label": "Environment", "color": "#2E7D32", "x": 70, "y": 90, "w": 300, "h": 260 },
    { "id": "grp_arch", "label": "Architecture", "color": "#1565C0", "x": 410, "y": 90, "w": 640, "h": 300 }
  ]
}
```

**Design rules for future node-editor compatibility:**
- **Stable String IDs** on nodes, edges, and groups (never positional array indices).
- **Explicit Port Names** (`from.port` / `to.port`) validated strictly against each generator's `generator.manifest.json`.
- **Single-Input / Multi-Input Port Cardinality** declared in the manifest (e.g., `SceneAssembler` accepts `cardinality: "many"` on its `scenes` input port).
- **Deterministic Canonical Serialization** (sorted keys for hashing; original order preserved when saving from an editor).

---

### 3.2 Generator Manifest & Parameter Schema (`generator.manifest.json`)

Each plugin declares its identity, ports, capabilities, and UI parameter controls:

```json
{
  "$schema": "../../schemas/manifest.v1.schema.json",
  "schema_version": "1.0.0",
  "id": "com.da.building.modular",
  "version": "0.1.0",
  "name": "Modular Building Generator",
  "category": "Architecture",
  "runtime": {
    "kind": "wasm_component",
    "entry": "plugin.wasm"
  },
  "capabilities": ["IBuildingShell"],
  "inputs": [
    { "name": "terrain", "type": "Heightfield", "required": false },
    { "name": "footprint", "type": "Polygon2D", "required": false },
    { "name": "facade_provider", "type": "Capability:IFacadeStyle", "required": false }
  ],
  "outputs": [
    { "name": "scene", "type": "SceneIR" },
    { "name": "floorplan", "type": "FloorplanGraph" },
    { "name": "exclusion_mask", "type": "Polygon2D" }
  ],
  "parameters": [
    {
      "id": "floors",
      "label": "Floor Count",
      "type": "int",
      "default": 2,
      "min": 1,
      "max": 20,
      "group": "Structure"
    },
    {
      "id": "floor_height",
      "label": "Floor Height",
      "type": "float",
      "default": 3.0,
      "min": 2.2,
      "max": 6.0,
      "step": 0.1,
      "unit": "meters",
      "group": "Structure"
    },
    {
      "id": "roof_style",
      "label": "Roof Style",
      "type": "enum",
      "options": ["gable", "hip", "flat"],
      "default": "gable",
      "group": "Roof"
    },
    {
      "id": "roof_pitch_deg",
      "label": "Roof Pitch",
      "type": "float",
      "default": 32.0,
      "min": 5.0,
      "max": 65.0,
      "unit": "degrees",
      "group": "Roof",
      "visible_when": { "param": "roof_style", "ne": "flat" }
    },
    {
      "id": "wall_material",
      "label": "Wall Material Slot",
      "type": "material_ref",
      "default": "brick_wall",
      "group": "Materials"
    }
  ]
}
```

**Supported Parameter Types (v1):** `bool`, `int`, `float`, `string`, `enum`, `vec2`, `vec3`, `color_rgba`, `seed`, `material_ref`, `asset_query`, `curve_ramp`.  
**Conditional Visibility (`visible_when`):** Simple declarative predicates (`eq`, `ne`, `in`, `gt`, `lt`) evaluated identically by every host bridge UI generator.

---

### 3.3 Universal Scene IR (`crates/da-ir`)

All spatial coordinates are strictly **Right-Handed, Y-Up, Meters**, front-face **CCW**, UV origin **bottom-left `(0,0)`**.

```rust
pub struct SceneIr {
    pub version: u32,
    pub content_hash: [u8; 32], // BLAKE3 over canonical buffers
    pub bounds: Aabb3,
    pub nodes: Vec<SceneNode>,
    pub meshes: Vec<MeshData>,
    pub heightfields: Vec<HeightfieldData>,
    pub curves: Vec<CurveSetData>,
    pub point_clouds: Vec<PointCloudData>,
    pub instance_batches: Vec<InstanceBatch>,
    pub skeletons: Vec<SkeletonData>,
    pub asset_refs: Vec<AssetRefData>,
    pub materials: Vec<MaterialDef>,
}

pub struct SceneNode {
    pub id: String,                     // Stable deterministic key for non-destructive sync
    pub parent: Option<u32>,            // Index into SceneIr::nodes
    pub name: String,
    pub transform: Transform,           // translation [f32; 3], rotation_xyzw [f32; 4], scale [f32; 3]
    pub payload: NodePayload,           // None | Mesh(u32) | Heightfield(u32) | Curve(u32)
                                        //      | InstanceBatch(u32) | AssetRef(u32) | Light(...)
    pub tags: BTreeMap<String, String>, // e.g. {"role": "roof", "room": "kitchen_01"}
    pub sockets: Vec<SocketDef>,        // Named attachment transforms
}

/// Structure-of-Arrays polygon mesh preserving quads & ngons for DCC/SubD hosts.
pub struct MeshData {
    pub id: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,                 // Empty => host or stdlib computes
    pub tangents: Vec<[f32; 4]>,                // xyz + handedness w
    pub uv_sets: Vec<UvSet>,                    // Named UV channels ("UVMap", "Lightmap")
    pub vertex_colors: Vec<ColorChannel>,       // e.g. wind weights, AO, moss mask
    pub face_vertex_counts: Vec<u32>,           // 3=tri, 4=quad, N=ngon
    pub face_vertex_indices: Vec<u32>,          // Flat corner index buffer
    pub face_material_indices: Vec<u32>,        // Per-face index into SceneIr::materials
    pub edge_creases: Vec<EdgeCrease>,          // SubD crease weights (Blender/Daz)
    pub subd_hint: SubdHint,                    // None | CatmullClark { level: u8 }
    pub skin_binding: Option<SkinBinding>,      // Optional skeleton link + weights
}

pub struct InstanceBatch {
    pub id: String,
    pub prototype: InstancePrototype,           // Mesh(u32) | AssetRef(u32) | SubNode(u32)
    pub translations: Vec<[f32; 3]>,            // SoA for fast FFI / GPU instancing
    pub rotations_xyzw: Vec<[f32; 4]>,
    pub scales: Vec<[f32; 3]>,
    pub per_instance_seed: Vec<u32>,
    pub per_instance_tint: Option<Vec<[f32; 4]>>,
}

pub struct AssetRefData {
    pub uri: String,                            // e.g. "daz://Props/Furniture/Chair01.duf"
    pub query_tags: Vec<String>,                // Fallback query if URI unbound
    pub expected_bounds: Aabb3,                 // Canonical meters
    pub fallback_mesh: Option<u32>,             // Proxy mesh if host catalog has no match
}
```

**Why SoA + `face_vertex_counts`:**
- Blender (`Mesh.loops`, `Mesh.polygons`), Daz `.duf` (`polylist`), and OBJ all natively ingest `face_vertex_counts` + `face_vertex_indices` without losing quad/SubD topology.
- Unity Bridge calls a single deterministic helper `da_ir::triangulate_mesh()` (fan/earcut preserving UVs & materials) during import.

---

### 3.4 Stable C ABI (`crates/da-ffi`)

Designed for safe, version-independent consumption by Python (`ctypes` in Blender/Poser) and C# (`P/Invoke` in Unity):

```c
// Auto-generated via cbindgen into include/da_core.h
typedef struct DaEngine DaEngine;
typedef struct DaExecResult DaExecResult;

typedef struct {
    const void* ptr;
    size_t len;      // Element count
    size_t stride;   // Bytes per element
} DaSliceView;

typedef void (*DaProgressFn)(float progress_0_to_1, const char* stage, void* user_data);

// Lifecycle
DaEngine* da_engine_create(const char* plugin_dir_utf8, const char* cache_dir_utf8);
void       da_engine_destroy(DaEngine* engine);
uint32_t   da_abi_version(void);

// Introspection (returns heap-allocated UTF-8 JSON; free with da_string_free)
char*      da_list_plugins_json(const DaEngine* engine);
char*      da_get_plugin_manifest_json(const DaEngine* engine, const char* plugin_id);

// Graph Execution (synchronous or cancellable handle)
DaExecResult* da_execute_graph_json(
    DaEngine* engine,
    const char* graph_json,
    const char* host_inputs_json,   // AssetCatalog + host curves/polygons
    DaProgressFn progress_cb,
    void* user_data
);
void       da_cancel_all(DaEngine* engine);

// Zero-copy IR inspection on DaExecResult
char*        da_result_scene_manifest_json(const DaExecResult* res); // Graph structure, materials, counts
DaSliceView da_result_mesh_positions(const DaExecResult* res, uint32_t mesh_idx);
DaSliceView da_result_mesh_normals(const DaExecResult* res, uint32_t mesh_idx);
DaSliceView da_result_mesh_face_counts(const DaExecResult* res, uint32_t mesh_idx);
DaSliceView da_result_mesh_face_indices(const DaExecResult* res, uint32_t mesh_idx);
DaSliceView da_result_mesh_uvs(const DaExecResult* res, uint32_t mesh_idx, uint32_t uv_set);
DaSliceView da_result_instance_transforms(const DaExecResult* res, uint32_t batch_idx);

// Error handling & cleanup
const char* da_last_error(void); // Thread-local UTF-8 error string
void        da_result_free(DaExecResult* res);
void        da_string_free(char* s);
```

---

### 3.5 Local Daemon Protocol (`crates/da-daemon`)

Binds strictly to `127.0.0.1:<ephemeral-or-configured-port>` and writes a user-private runtime discovery file (`~/.da/daemon.json` with `{ "port", "pid", "token" }` readable only by the current OS user). All requests require `Authorization: Bearer <token>`.

| Endpoint | Method | Purpose |
| :--- | :--- | :--- |
| `/v1/health` | `GET` | Version, ABI, uptime, active job count |
| `/v1/plugins` | `GET` | List installed plugins + full parameter schemas |
| `/v1/graphs/validate` | `POST` | Validate a `*.dagraph.json` and return diagnostics (useful for future node editor!) |
| `/v1/jobs` | `POST` | Submit `{ graph, host_inputs, export_format: "duf" \| "gltf" \| "obj" \| "ir_bin" }` -> returns `{ job_id }` |
| `/v1/jobs/{id}` | `GET` | Poll job status (`queued`, `running`, `completed`, `failed`, `cancelled`), progress %, and output file paths |
| `/v1/jobs/{id}` | `DELETE` | Cancel running job |
| `/v1/jobs/{id}/events` | `WS` | Live progress & per-node timing stream (for responsive UIs and future node editor) |

> **Daz Script Pragmatism:** In Daz Studio, if a specific Daz version has HTTP client limitations in Daz Script, `da-cli run --job-file <in.json> --out-file <out.json>` provides an identical synchronous/async file-based fallback invoked via `DzProcess`, sharing 100% of the same Rust request/response structs and `.duf` emitter.

---

### 3.6 WASM Component Model Plugin Contract (`wit/da-generator.wit`)

```wit
package da:generator@0.1.0;

interface host-stdlib {
    log: func(level: u8, message: string);
    is-cancelled: func() -> bool;
    report-progress: func(fraction: f32, stage: string);
    derive-seed: func(parent-seed: u64, salt: string) -> u64;
    noise-fbm-2d: func(x: f64, y: f64, seed: u64, octaves: u32, lacunarity: f64, gain: f64) -> f64;
}

interface plugin {
    record port-payload {
        name: string,
        type-tag: string,
        data: list<u8>,   // Canonical rkyv/bincode-encoded IR port payload
    }

    record exec-request {
        node-seed: u64,
        params-json: string,
        inputs: list<port-payload>,
        lod: u8,
    }

    describe-manifest-json: func() -> string;
    generate: func(req: exec-request) -> result<list<port-payload>, string>;
}

world generator-world {
    import host-stdlib;
    export plugin;
}
```

---

## 4. Coordinate, Scale & Winding Conversion Reference

Every bridge implements a single tested `BasisConverter` module. Canonical IR is **Right-Handed, Y-Up, 1 unit = 1 meter, CCW front-face**.

| Host | Handedness | Up Axis | Unit Scale (`s`) | Position `(x, y, z)` -> Host | Winding Flip? | Notes |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Canonical IR** | RH | `+Y` | `1.0` (m) | `(x, y, z)` | No | Reference space |
| **Blender** | RH | `+Z` | `1.0` (m) | `(x, -z, y)` | No | Pure `+90°` X-axis rotation; preserves handedness & winding |
| **Unity** | LH | `+Y` | `1.0` (m) | `(x, y, -z)` | **Yes** | Negate Z (or X); reverse polygon corner order; negate tangent `w`; invert quaternion `(qx, qy, -qz, -qw)` |
| **Daz Studio** | RH | `+Y` | `100.0` (cm) | `(100x, 100y, 100z)` | No | Scale translation & bounds by `100.0`; rotations unchanged |
| **Poser** | RH | `+Y` | `1 / 2.62128` (PNU) | `(s*x, s*y, s*z)` | No | `1 PNU = 103.2 inches = 2.62128m` (configurable in bridge settings) |

**Mandatory Verification Fixture (`canonical-fixture.dagraph.json`):**  
An asymmetric L-shaped 1m × 2m × 3m structure with labeled +X/+Y/+Z faces, known UV grid, one SubD cube with creases, and a 3-item rotated `InstanceBatch`. Every bridge must render this fixture identically (orientation, scale, facing normals, UV orientation) before being considered passing.

---

## 5. Detailed Phased Implementation Plan

### Phase 0: Workspace, Schemas, IR & Core DAG Engine (Weeks 1–3)

**Objective:** Establish the Rust workspace, lock down the v1 JSON schemas and Scene IR, and execute deterministic cached DAGs from the CLI with glTF/OBJ output.

- **M0.1 — Workspace & Schema Foundation (`crates/da-schema`)**
  - Initialize Cargo workspace, `rustfmt.toml`, `clippy` lints, and GitHub Actions/local test runner.
  - Implement Rust types + `serde` + `schemars` for `GraphDocument`, `GeneratorManifest`, `ParamSchema`, `ParamValue`, `PortType`, and `AssetCatalog`.
  - Add schema generator binary that outputs `schemas/graph.v1.schema.json`, `schemas/manifest.v1.schema.json`, and `schemas/asset-catalog.v1.schema.json`.
  - Implement strict graph validation: unknown generator IDs, missing required input ports, port type mismatches, cycle detection, invalid parameter bounds, and unknown `exposed_parameters` targets.
- **M0.2 — Universal Scene IR & Exporters (`crates/da-ir`)**
  - Implement `SceneIr` SoA structs, `Aabb3`, `Transform`, `MeshData`, `HeightfieldData`, `CurveSetData`, `PointCloudData`, `InstanceBatch`, `AssetRefData`, `MaterialDef`.
  - Implement `da_ir::hash::compute_ir_hash()` (deterministic `BLAKE3` hashing).
  - Implement `da_ir::convert::triangulate_mesh()` and `BasisConverter` (with unit tests for all 4 target hosts).
  - Implement glTF 2.0 (`.glb`) and Wavefront `.obj` exporters for instant visual inspection.
- **M0.3 — DA Standard Library v0 (`crates/da-stdlib`)**
  - Deterministic hierarchical RNG (`SeedStream` backed by `BLAKE3` + `ChaCha8Rng`).
  - Deterministic 2D/3D Simplex/Perlin/Worley/FBM noise functions.
  - Basic parametric mesh builders (grid, box, prism, extruded polygon), automatic smooth/flat normal calculation, and box/planar UV projection.
- **M0.4 — Core DAG Engine & Cache (`crates/da-core`)**
  - Define internal `Generator` Rust trait + `PluginRegistry` (built-in/native plugins first).
  - Implement DAG compiler (topological levels for parallel execution via `rayon`).
  - Implement content-addressed L1 in-memory LRU cache keyed by `(plugin_id, version, canonical_params_hash, input_hashes, node_seed, lod)`.
  - Implement cooperative `CancelToken` (`AtomicBool`) and `ProgressSink`.
- **M0.5 — CLI & Canonical Fixture (`crates/da-cli`)**
  - Implement `da validate <graph.json>`, `da run <graph.json> --out out.glb --seed 42`, and `da inspect <graph.json>`.
  - Build the built-in `com.da.test.canonical_fixture` generator and golden determinism tests.

**Phase 0 Exit Criteria:**
- `cargo test --workspace` passes with 100% deterministic IR hash repeatability across repeated runs.
- `da run examples/canonical-fixture.dagraph.json --out fixture.glb` produces a valid `.glb` verified in a glTF viewer.
- Changing a downstream node parameter hits L1 cache on all upstream nodes (verified by cache-hit telemetry test).

---

### Phase 1: FFI Boundary, First Two Generators, Blender & Unity Editor Bridges (Weeks 4–9)

**Objective:** Prove the cross-host architecture end-to-end with two real generators running identically inside Blender and Unity Editor via zero-copy C FFI.

- **M1.1 — Stable C ABI (`crates/da-ffi`)**
  - Implement the `extern "C"` API defined in Section 3.4.
  - Configure `cbindgen` to auto-generate `crates/da-ffi/include/da_core.h`.
  - Write C/Python smoke tests verifying zero memory leaks, error propagation (`da_last_error`), and slice alignment.
- **M1.2 — Reference Generator #1: Landscape (`plugins/da-gen-landscape`)**
  - Inputs: optional `guide_curves: CurveSet`, optional `mask: Heightfield`.
  - Parameters: `size_x`, `size_z`, `resolution`, `elevation_scale`, `roughness`, `octaves`, `erosion_iterations`, `water_level`, `biome_snow_height`, `biome_cliff_slope`.
  - Implementation: FBM + ridged multifractal base, particle-based hydraulic erosion + thermal talus slippage, slope/elevation biome splat masks, quad terrain mesh with UVs + vertex color biome weights, plus raw `HeightfieldData` output port for downstream chaining.
- **M1.3 — Reference Generator #2: Modular Building (`plugins/da-gen-building`)**
  - Inputs: optional `terrain: Heightfield` (for foundation leveling/skirt), optional `footprint: Polygon2D`.
  - Parameters: `width`, `depth`, `floors`, `floor_height`, `roof_style` (`gable`/`hip`/`flat`), `roof_pitch_deg`, `window_spacing`, `wall_material`, `roof_material`.
  - Implementation: Foundation skirt adapting to `terrain`, wall extrusion with recessed window/door cutouts, straight-skeleton/gable/hip roof generator, `InstanceBatch` for modular windows/frames, emitted `FloorplanGraph` output port + door/window sockets.
- **M1.4 — Blender Bridge (`bridges/blender/`)**
  - Package as a standard Blender 4.x Extension / Add-on (`__init__.py`, `ffi.py`, `basis.py`, `scene_sync.py`, `ui.py`, `inputs.py`).
  - `ffi.py`: `ctypes` wrapper loading `da_ffi.dll/.so/.dylib` with `memoryview`/NumPy buffer ingestion (`mesh.vertices.foreach_set`, `mesh.loops.foreach_set`, `mesh.polygons.foreach_set`).
  - `ui.py`: Reads `manifest.json` + `graph.json` and dynamically generates Blender Panel controls (respecting `group`, `min`/`max`, `unit`, `visible_when`).
  - `scene_sync.py`: Manages a dedicated Collection per graph, tags objects with `obj["da_node_id"]` and `obj["da_content_hash"]`, performs incremental diff updates (preserves user-assigned materials when material slot already exists), maps `InstanceBatch` to linked object data / Collection Instances, converts `SubdHint` to Subdivision Surface modifiers + edge creases.
  - `inputs.py`: Exports user-selected Blender Curve/Mesh objects as `CurveSet` / `Polygon2D` host inputs and scans marked Blender Assets into `AssetCatalog`.
- **M1.5 — Unity Editor Bridge (`bridges/unity/`)**
  - Package as a UPM package (`com.da.unity-bridge`) with `Editor/` scripts + native plugin binaries (`Plugins/Windows/x86_64/da_ffi.dll`, etc.).
  - `DaNative.cs`: SafeHandle-wrapped P/Invoke bindings.
  - `DaGraphAsset.cs` & `DaGraphEditor.cs`: `ScriptableObject` holding a reference to `*.dagraph.json` + live parameter overrides; Custom Inspector dynamically rendered from parameter schemas; background `Task` execution with `EditorUtility.DisplayCancelableProgressBar`.
  - `DaSceneSync.cs`: Applies LH basis/winding flip; maps `HeightfieldData` directly to Unity `Terrain` / `TerrainData` (with splat layers) or Mesh; creates `Prefab` / `MeshRenderer` hierarchy tagged with `DaProvenance` component for non-destructive re-generation; resolves `MaterialDef` to URP/HDRP/Standard Lit or existing project Material assets by slot name.
  - `DaCatalogScanner.cs`: Indexes user-selected Prefab folders (reading renderer bounds + labels) into `AssetCatalog` JSON.

**Phase 1 Exit Criteria:**
- Canonical fixture passes visual & automated bounds/winding checks in both Blender and Unity Editor.
- A composed `Landscape -> Building` graph executes natively in both Blender and Unity Editor, displaying matching auto-generated UI controls, non-destructive re-generation, and foundation adaptation to terrain elevation.

---

### Phase 2: WASM Plugin Portability, Composition, Room & Plant Generators (Weeks 10–15)

**Objective:** Enable write-once cross-platform `.wasm` plugins, enrich `da-stdlib`, implement `AssetCatalog` kitbashing, and validate full multi-domain composition with Room and Plant generators.

- **M2.1 — WASM Component Model Host & Plugin SDK (`crates/da-core`, `crates/da-plugin-sdk`, `wit/`)**
  - Finalize `wit/da-generator.wit` and embed `wasmtime` (Component Model + WASI Preview 2) in `da-core`.
  - Enforce sandboxing: fuel/epoch interruption for cooperative cancellation, memory ceiling per plugin invocation, no filesystem/network WASI capabilities granted to plugins.
  - Implement `crates/da-plugin-sdk` with Rust traits and `export_da_generator!` macro so authors write idiomatic Rust and compile with `cargo build --target wasm32-wasip2 --release`.
  - Add `da init-plugin <name>` and `da pack <dir>` (builds `.dapkg` bundle) to `da-cli`.
- **M2.2 — DA Standard Library v1 (`crates/da-stdlib`)**
  - 2D computational geometry: polygon inset/offset, boolean union/diff (e.g., `i_overlay` / clipping), earcut triangulation, straight skeleton for arbitrary footprints.
  - Spatial queries: 2D/3D R-tree / BVH for overlap/clearance testing, Poisson-disk sampling with density masks.
  - Generative algorithms: L-system rewriter, space colonization solver, 2D rectangular/BSP room subdivision, basic constraint-based furniture placement solver (wall alignment, door clearance cones, non-overlapping AABBs).
- **M2.3 — Capability Trait Dispatch & AssetCatalog Matching**
  - Allow a generator node to invoke a bound sub-generator port (e.g., Building -> `IFacadeStyle` or `IFloorplanSolver`) through `da-core` (preserving cache & determinism).
  - Implement `AssetCatalog::query(tags, max_bounds, seed)` in `da-stdlib` so Room/Prop generators select matching native assets by tags + dimensions, falling back to procedural proxy meshes when no catalog matches.
- **M2.4 — Reference Generator #3: Room / Interior (`plugins/da-gen-room`)**
  - Inputs: `floorplan: FloorplanGraph` (or standalone room `Polygon2D`), optional `asset_catalog: AssetCatalog`.
  - Parameters: `room_type` (`living`, `bedroom`, `kitchen`, `office`), `furniture_density`, `clutter_density`, `floor_material`, `wall_material`.
  - Implementation: Generates interior wall trim/baseboards/flooring/ceiling sockets, places major furniture respecting door swing & walking paths (emitting `AssetRefData` + proxy fallback), scatters tabletop clutter on furniture top surfaces.
- **M2.5 — Reference Generator #4: Plant / Vegetation (`plugins/da-gen-plant`, compiled as `.wasm`)**
  - Inputs: optional `terrain: Heightfield`, optional `exclusion_mask: Polygon2D`, optional `biome_mask`.
  - Parameters: `species_preset` (`oak`, `pine`, `shrub`), `age`, `branch_levels`, `leaf_density`, `scatter_count`.
  - Implementation: Generates branching trunk/limbs (`MeshData` + `SkeletonData` for future wind/rigging) + leaf cluster `InstanceBatch`, plus biome-aware Poisson-disk forest scattering avoiding building/road exclusion masks.
  - **Built and distributed strictly as `plugin.wasm`** to prove write-once portability across Windows/macOS/Linux and across Blender + Unity.
- **M2.6 — End-to-End Composed Graph (`examples/hillside-cottage.dagraph.json`)**
  - Wire `Landscape -> Building -> Room` + `Plant` into a single JSON graph and validate in CLI, Blender, and Unity Editor.

**Phase 2 Exit Criteria:**
- `da-gen-plant.dapkg` (`.wasm`) runs unmodified in CLI, Blender, and Unity Editor with identical IR hashes.
- Rooms populate using native Blender Assets in Blender and native Unity Prefabs in Unity via `AssetCatalog`, falling back cleanly to proxy meshes in headless CLI mode.

---

### Phase 3: Local IPC Daemon, Daz Studio Bridge & Poser Bridge (Weeks 16–21)

**Objective:** Deliver first-class authoring integration for Daz Studio (via Daz Script + `.duf`) and Poser (via Python 3), completing all four target hosts.

- **M3.1 — Local IPC Daemon (`crates/da-daemon`)**
  - Build `axum`-based localhost server (`127.0.0.1`), ephemeral port selection, bearer-token auth written to `~/.da/daemon.json` (0600 permissions / Windows user ACL).
  - Implement all `/v1/*` HTTP + WebSocket endpoints (Section 3.5), background job queue, staging directory cleanup, and idle auto-shutdown option.
  - Add `da daemon start|stop|status` subcommands to `da-cli`.
- **M3.2 — Native Daz `.duf` Scene/Prop Emitter (`crates/da-ir/src/export_duf.rs`)**
  - Emit valid Daz User File (`.duf`) JSON conforming to Daz Studio's asset schema:
    - Apply `100.0` cm basis scaling cleanly.
    - `geometry_library`: Quad/ngon `vertices`, `polygon_groups`, `polygon_material_groups`, `polylist` (preserving quad topology for SubD!), `edge_interpolation_mode` / SubD attributes.
    - `uv_set_library`: Full multi-UV coordinates.
    - `material_library`: Iray Uber PBR base properties (Base Color, Roughness, Metallicity, Normal/Bump map paths) + named material slots so users can apply Daz shader presets easily.
    - `node_library` & `scene`: Hierarchical nodes, native `instance` / `instance_group` nodes for `InstanceBatch` (massive performance win in Daz for leaves/windows/forests!), and external `.duf` asset references for `AssetRefData` (merging the user's real Daz props!).
  - Validate output `.duf` files against Daz Studio's loader with automated schema/structure tests.
- **M3.3 — Daz Studio Bridge (`bridges/daz/`)**
  - Pure Daz Script (`DA_Studio.dsa` + helper `.dsb`/`.dsa` modules):
    - **Auto-start / Discovery:** Reads `~/.da/daemon.json`; launches `da-daemon` (or falls back to `da-cli run --job-file ...` via `DzProcess` if HTTP is unavailable/blocked).
    - **Dynamic UI (`DzBasicDialog`):** Parses plugin parameter schemas and generates native Daz sliders, checkboxes, dropdowns, seed controls, and Generate/Cancel buttons.
    - **Non-Destructive Scene Merge:** Wraps generated content under a managed `DzNode` root (`DA_<graph_id>`) storing graph JSON + parameter state in custom `DzElementData` properties; on regeneration, removes/updates only managed DA nodes while preserving lights, cameras, Genesis figures, and user-overridden surfaces.
    - **Daz Asset Catalog Scanner:** Reads user-chosen Daz Content Library folders (or Content Management Service metadata / `.duf` bounding boxes) to generate `AssetCatalog` JSON so `Room` and `Plant` generators can place real Daz props/environments.
- **M3.4 — Poser Bridge (`bridges/poser/`)**
  - Python 3 addon placed in Poser's `Runtime/Python/poserScripts/ScriptsMenu/DA/`:
    - Connects to `libda_core` via `ctypes` (reusing the exact Python FFI client module shared with Blender!) with optional `da-daemon` fallback.
    - Applies PNU scale conversion (`1 PNU = 2.62128m`, respecting Poser's current unit preference).
    - Builds Poser props/geometry cleanly (`scene.CreatePropFromGeom` / batched OBJ/PP2 staging for large meshes), sets SuperFly `PhysicalSurface` / Cycles nodes from `MaterialDef`, and groups generated items under a parent prop with metadata for non-destructive re-generation.
    - Provides a clean wxPython/PySide UI panel auto-generated from the parameter schema + Poser Runtime prop scanner for `AssetCatalog`.

**Phase 3 Exit Criteria:**
- Canonical fixture + `hillside-cottage.dagraph.json` generate with matching proportions, orientation, UVs, and instancing across **Blender, Unity Editor, Daz Studio, and Poser**.
- Daz Studio bridge places real Daz props from a user's Content Library inside generated rooms and uses native `DzInstanceNode` for vegetation.

---

### Phase 4: Hardening, OpenUSD & Visual Node Editor Foundation (Weeks 22+)

- **M4.1 — L2 Disk Cache:** Content-addressed binary cache (`rkyv`/zstd) on disk for expensive upstream nodes (e.g., 4K eroded heightfields) shared across host sessions.
- **M4.2 — OpenUSD Exporter (`crates/da-ir/src/export_usd.rs`):** Emit `.usda` (human-readable ASCII) and optionally `.usdc` via FFI for studios using USD pipelines (Blender USD, Houdini, Unreal, Maya).
- **M4.3 — Standalone Visual Node Editor & WebGPU Previewer:**
  - Lightweight Tauri/egui or Web frontend talking directly to `da-daemon`.
  - Reads/writes the exact `*.dagraph.json` (`nodes`, `edges`, `groups`, `ui`), queries `/v1/plugins` for port colors/parameter widgets, and live-streams preview `.glb` updates over WebSocket.
  - Because the JSON schema and daemon API were designed for it from Phase 0, **zero core runtime changes** are required.
- **M4.4 — Ecosystem & Docs:** Plugin authoring guide, Rust/C++/Zig WASM starter templates, automated cross-OS release builds (Windows x64, macOS arm64/x64, Linux x64).

---

## 6. Testing, Verification & Risk Mitigations

### 6.1 Automated Testing Strategy
1. **Determinism Suite:** Every generator runs twice in fresh processes (and across native vs. WASM) -> assert byte-identical `content_hash`.
2. **Schema Contract Tests:** Validate every example graph and every plugin manifest against `schemas/*.schema.json` in CI.
3. **FFI Safety Tests:** Run `da-ffi` test harness under AddressSanitizer / Valgrind / Miri (where applicable) to guarantee zero leaks or invalid pointer lifetimes across C/Python/C# boundaries.
4. **Canonical Bridge Matrix:** Run automated Blender headless (`blender --background --python test_bridge.py`), Unity Editor batchmode tests, and `.duf` structural parser assertions in CI.

### 6.2 Key Engineering Risks & Mitigations

| Risk | Impact | Mitigation |
| :--- | :--- | :--- |
| **Daz Script HTTP / Process Quirks across Daz versions** | Daemon HTTP calls might fail or block UI in older Daz Studio builds. | Implement `da-cli --job-file` fallback using `DzProcess` alongside HTTP; keep `.duf` generation 100% in Rust so Daz Script stays tiny (<500 LOC) and easy to debug. |
| **Python ABI Mismatch across Blender/Poser versions** | Compiled Python extensions break every minor Python upgrade. | Use pure `ctypes` against the stable `extern "C"` `da-ffi` shared library; never link against `libpython`. |
| **WASM Serialization Overhead for Huge Meshes** | Copying 1M-vertex heightfields across WASM linear memory can add latency. | Keep `da-ir` compact (flat typed SoA buffers with `rkyv` zero-copy deserialization); allow heavy erosion/voxel plugins to ship as optional native plugins sharing the same manifest. |
| **Non-Destructive Sync Breaking User Tweaks** | Re-running a graph overwrites manual material tweaks or scene placement in Blender/Daz/Unity. | Tag every generated object with stable `node_id` + `content_hash`; skip untouched nodes, update mesh data-blocks in-place, and honor existing host material slots by default. |
| **Scope Creep Before First Working End-to-End Loop** | Spending months on `da-stdlib` before seeing geometry in a host app. | Strictly enforce Phase 0 (3 weeks) and Phase 1 vertical slice (Landscape + Building in Blender + Unity) before expanding into WASM, Daz, Poser, or advanced solvers. |

---

## 7. Immediate Next Steps (Phase 0 Kickoff)

To begin implementation right away:
1. Initialize the root `Cargo.toml` workspace with `da-schema`, `da-ir`, `da-stdlib`, `da-core`, and `da-cli`.
2. Implement `da-schema` and generate `schemas/graph.v1.schema.json` + `schemas/manifest.v1.schema.json`.
3. Implement `da-ir` + `.glb` exporter + `canonical-fixture` generator and run the first end-to-end `da run` command.
