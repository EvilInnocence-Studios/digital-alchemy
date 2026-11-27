# Digital Alchemy — Plugin Developer Guide

This guide explains how to build, test, package, and distribute custom content generators for **Digital Alchemy**.

Because plugins compile to **WebAssembly (`wasm32-unknown-unknown`)**, a generator you write once runs safely and deterministically on **Windows, macOS, and Linux** inside the CLI, Visual Node Editor, Blender, Unity Editor, Daz Studio, and Poser—with zero host-specific code.

---

## 1. Core Concepts & Contract

Every generator plugin is a **pure, deterministic function**:

```text
(inputs: PortMap, params: ParamMap, ctx: PluginContext) -> Result<PortMap, Error>
```

### Key Guarantees
1. **Host-Agnostic:** Plugins never import `bpy`, `UnityEngine`, `poser`, or Daz APIs. They consume and emit **Canonical Scene IR** (`da-ir`).
2. **Canonical Coordinate System:**
   - **Right-Handed, `+Y` Up** (`+X` right, `+Y` up, `-Z` forward)
   - **Units:** `1.0 = 1.0 meter`
   - **Front-face winding:** Counter-Clockwise (CCW)
   - **UV origin:** Bottom-left `(0.0, 0.0)`
   - Never apply host-specific unit scaling or axis swaps inside a plugin; Host Bridges convert automatically.
3. **Strict Determinism:** Never read system clocks, OS randomness (`getrandom`), or filesystem state. Derive all randomness from `ctx.seed` (`da_stdlib::SeedStream`).
4. **Sandboxed Execution:** `wasmtime` executes WASM plugins with a fuel budget, cooperative cancellation (`ctx.is_cancelled()`), and **zero filesystem or network capabilities**.
5. **Self-Describing Manifest:** Your plugin returns a `GeneratorManifest` describing its ports, capabilities, and parameter UI schema. Every host bridge and the Visual Node Editor auto-generate UI controls from this manifest.

---

## 2. Quick Start: Create Your First WASM Plugin

### Step 1: Scaffold the Crate
Use the CLI to generate a ready-to-compile Rust WASM plugin crate:

```powershell
.\dist\da.exe init-plugin my-fence-gen
```

This creates `plugins/my-fence-gen/` with `Cargo.toml` (`crate-type = ["cdylib", "rlib"]`) and `src/lib.rs`.

### Step 2: Implement `WasmGenerator`

Here is a complete, real-world plugin that builds a terrain-following procedural wooden fence with instanced posts:

```rust
use std::collections::BTreeMap;

use da_ir::{
    InstanceBatch, InstancePrototype, MaterialDef, NodePayload, SceneIr, SceneNode, Transform,
};
use da_plugin_sdk::{PluginContext, WasmGenerator, WirePortData, export_wasm_generator};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec,
};
use da_stdlib::box_mesh;

#[derive(Default)]
pub struct FenceGenerator;

// Exports da_alloc, da_dealloc, da_describe, and da_generate for wasm32!
export_wasm_generator!(FenceGenerator);

impl WasmGenerator for FenceGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.example.props.fence".to_string(),
            version: "0.1.0".to_string(),
            name: "Wooden Fence Generator".to_string(),
            category: "Props".to_string(),
            description: Some("Generates terrain-seated wooden fence posts using instancing.".to_string()),
            runtime: RuntimeSpec {
                kind: RuntimeKind::WasmComponent,
                entry: Some("plugin.wasm".to_string()),
            },
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "terrain".to_string(),
                port_type: PortType::Heightfield,
                required: false,
                cardinality: PortCardinality::Single,
                description: Some("Optional heightfield to seat fence posts".to_string()),
            }],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Instanced fence posts".to_string()),
            }],
            parameters: vec![
                ParamSpec {
                    id: "length".to_string(),
                    label: "Fence Length".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(16.0),
                    min: Some(2.0),
                    max: Some(200.0),
                    step: Some(1.0),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Dimensions".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                },
                ParamSpec {
                    id: "post_spacing".to_string(),
                    label: "Post Spacing".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(2.0),
                    min: Some(0.5),
                    max: Some(6.0),
                    step: Some(0.25),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Dimensions".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                },
            ],
        }
    }

    fn generate(
        &self,
        inputs: &BTreeMap<String, Vec<WirePortData>>,
        params: &BTreeMap<String, ParamValue>,
        ctx: &PluginContext,
    ) -> Result<BTreeMap<String, Vec<WirePortData>>, String> {
        let length = params.get("length").and_then(ParamValue::as_f64).unwrap_or(16.0) as f32;
        let spacing = params.get("post_spacing").and_then(ParamValue::as_f64).unwrap_or(2.0).max(0.5) as f32;

        let terrain = inputs
            .get("terrain")
            .and_then(|v| v.first())
            .and_then(|d| match d {
                WirePortData::Heightfield(hf) => Some(hf),
                _ => None,
            });

        let mut scene = SceneIr::new();
        let mat_wood = scene.add_material(MaterialDef {
            slot_name: "fence_weathered_wood".to_string(),
            base_color: [0.42, 0.31, 0.21, 1.0],
            roughness: 0.85,
            ..Default::default()
        });

        let post_proto = box_mesh("fence_post_proto", [-0.07, 0.0, -0.07], [0.07, 1.25, 0.07], mat_wood);
        let post_mesh_idx = scene.add_mesh(post_proto);

        let count = (length / spacing).floor() as usize + 1;
        let mut batch = InstanceBatch {
            id: format!("{}_posts", ctx.node_id),
            prototype: InstancePrototype::Mesh(post_mesh_idx),
            translations: Vec::with_capacity(count),
            rotations_xyzw: Vec::with_capacity(count),
            scales: Vec::with_capacity(count),
            per_instance_seed: Vec::with_capacity(count),
            per_instance_tint: None,
        };

        for i in 0..count {
            if ctx.is_cancelled() {
                return Err("Cancelled".to_string());
            }
            let x = i as f32 * spacing;
            let y = terrain.map(|hf| hf.sample_height(x, 0.0) - 0.1).unwrap_or(0.0);
            let post_seed = ctx.seed.derive_u64(i as u64);
            batch.push_transform(Transform::from_translation([x, y, 0.0]), post_seed.as_u32());
        }

        let batch_idx = scene.instance_batches.len() as u32;
        scene.instance_batches.push(batch);
        scene.add_node(SceneNode {
            id: format!("{}_fence_root", ctx.node_id),
            parent: None,
            name: "WoodenFence".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(batch_idx),
            tags: BTreeMap::from([("domain".to_string(), "props".to_string())]),
            sockets: vec![],
        });

        scene.finalize();

        let mut outputs = BTreeMap::new();
        outputs.insert("scene".to_string(), vec![WirePortData::SceneIr(scene)]);
        Ok(outputs)
    }
}
```

### Step 3: Build & Install the `.wasm` Plugin

```powershell
# Compile to portable WebAssembly
cargo build --manifest-path plugins/my-fence-gen/Cargo.toml --target wasm32-unknown-unknown --release

# Drop into dist/plugins/ (or any --plugin-dir folder)
New-Item -ItemType Directory -Force -Path dist/plugins/fence.dapkg | Out-Null
Copy-Item plugins/my-fence-gen/target/wasm32-unknown-unknown/release/my_fence_gen.wasm dist/plugins/fence.dapkg/plugin.wasm
```

Now restart **Digital Alchemy** (`Launch-Digital-Alchemy.bat`) or run `.\dist\da.exe plugins` — **`com.example.props.fence`** appears automatically in the CLI, Visual Node Editor palette, Blender, Unity, Daz Studio, and Poser!

---

## 3. Designing Great Generator Manifests

### Supported Port Types (`PortType`)

| Canonical String | Rust `WirePortData` Variant | Intended Use |
| :--- | :--- | :--- |
| `"SceneIR"` | `WirePortData::SceneIr(SceneIr)` | Final or composable 3D scene graphs |
| `"Heightfield"` | `WirePortData::Heightfield(HeightfieldData)` | 2D terrain grids + named biome/exclusion splat masks |
| `"Polygon2D"` | `WirePortData::Polygon2D(Vec<[f32; 2]>)` | Building footprints, road boundaries, exclusion masks |
| `"CurveSet"` | `WirePortData::CurveSet(CurveSetData)` | Roads, rivers, cables, artist guide splines |
| `"PointCloud"` | `WirePortData::PointCloud(PointCloudData)` | Scatter distributions with normals & scales |
| `"Graph"` | `WirePortData::Graph(GraphData)` | Spatial/topological vertex-and-edge graphs (subdivision edges, street networks, river trees, adjacency) |
| `"FloorplanGraph"` | `WirePortData::FloorplanGraph(FloorplanGraphData)` | Rooms, floor elevations, and door/window portals |
| `"AssetCatalog"` | `WirePortData::AssetCatalog(AssetCatalog)` | Host-supplied native asset metadata for kitbashing |
| `"Custom:<mime>"` | `WirePortData::Custom { mime, bytes }` | Extensible domain-specific binary/JSON payloads |

Use `cardinality: PortCardinality::Many` on input ports (such as `exclusion_mask`) when a node should accept multiple incoming wires simultaneously.

### Supported Parameter Types & Conditional Visibility

`ParamType` values: `bool`, `int`, `float`, `string`, `enum`, `vec2`, `vec3`, `color_rgba`, `seed`, `material_ref`, `asset_query`, `curve_ramp`.

Use `visible_when` so host UIs hide irrelevant controls dynamically:

```rust
visible_when: Some(VisibleWhen {
    param: "roof_style".to_string(),
    eq: None,
    ne: Some(ParamValue::String("flat".to_string())),
    one_of: None,
    gt: None,
    lt: None,
})
```

---

## 4. Scene IR Best Practices for Multi-Host Quality

1. **Preserve Quads & SubD Hints:** Emit 4-corner quads (`face_vertex_counts.push(4)`) whenever possible rather than pre-triangulating. Blender, Daz Studio, Poser, and OpenUSD preserve clean quad topology and Catmull-Clark SubD (`SubdHint::CatmullClark { level }` + `EdgeCrease`); Unity and glTF triangulate cleanly at import time.
2. **Always Use `InstanceBatch` for Repeated Geometry:** Leaves, grass tufts, windows, bricks, and trees should emit one prototype `MeshData` + one `InstanceBatch`. This maps to linked Mesh data-blocks in Blender, `DzInstanceNode` in Daz `.duf`, and `PointInstancer` in OpenUSD `.usda`.
3. **Support `AssetCatalog` with Procedural Proxy Fallbacks:** When placing props/furniture, query `da_stdlib::query_catalog(...)` and emit `NodePayload::AssetRef` with both the matched `uri` AND a `fallback_mesh`. That way the generator places native host assets when available and still renders cleanly in headless CLI or WebGL preview mode.
4. **Use Semantic Material Slot Names:** Choose clear, descriptive `slot_name`s (e.g., `"cottage_plaster_wall"`, `"oak_bark"`) and expose them as `ParamType::MaterialRef` parameters so artists can override them with native shaders.
5. **Stable Deterministic `SceneNode::id`s:** Always prefix node IDs with `ctx.node_id` (e.g., `format!("{}_roof", ctx.node_id)`) so non-destructive host sync diffs cleanly across re-runs.
6. **Always Call `scene.finalize()`:** Computes exact world bounds and the `BLAKE3` `content_hash` before returning.

---

## 5. `da-stdlib` Reference

All crates in `da-stdlib` are `wasm32-unknown-unknown` compatible and strictly deterministic:

- **Hierarchical RNG (`da_stdlib::SeedStream`):**
  - `ctx.seed.derive_str("roof")` — isolated child stream for a subsystem.
  - `ctx.seed.derive_u64(index)` — isolated stream per element (prevents butterfly effects when sibling counts change).
  - `ctx.seed.derive_cell(cx, cy, cz)` — spatial cell seed for seamless tiled/streaming worlds.
  - `.into_rng()` returns a deterministic `ChaCha8Rng`.
- **Noise (`da_stdlib::noise`):** `perlin_2d`, `fbm_2d`, `ridged_fbm_2d`, `worley_2d`.
- **Geometry (`da_stdlib::geometry`):** `box_mesh`, `grid_mesh`, `extrude_polygon_2d`, `compute_vertex_normals`, `merge_meshes`.
- **Spatial & Scattering:** `Aabb2`, `point_in_polygon_2d`, `poisson_disk_2d` (Bridson blue-noise sampling).
- **Architecture & Botany:** `subdivide_floor_rooms`, `solve_room_layout`, `build_tree_prototype`.
- **Asset Matching:** `query_catalog(catalog, required_tags, max_extents, &mut rng)`.

---

## 6. Testing & Debugging Your Plugin

1. **Fast Native Rust Unit Tests:** Because `WasmGenerator` compiles natively too (`rlib`), run `cargo test` inside your plugin crate without booting WASM:
   - Assert `scene.validate().is_ok()`.
   - Run `generate()` twice with identical inputs/seeds and assert `scene1.content_hash == scene2.content_hash`.
2. **Real WASM Integration Test:** Compile to `.wasm`, copy into `dist/plugins/<name>.dapkg/plugin.wasm`, and test with:
   ```powershell
   .\dist\da.exe plugins
   .\dist\da.exe validate my-test-graph.dagraph.json
   .\dist\da.exe run my-test-graph.dagraph.json --out test.glb
   ```
3. **No OS Entropy in WASM:** If you add dependencies to a WASM plugin's `Cargo.toml`, avoid crates that enable `getrandom` by default (use `rand = { version = "0.8", default-features = false, features = ["alloc"] }`).

---

## 7. Authoring Plugins in C++, Zig, or AssemblyScript (Raw WASM ABI)

Any language that compiles to WebAssembly can implement a DA plugin without Rust! See [wit/da-generator.wit](../wit/da-generator.wit) and implement these four exports + optional host imports:

### Required Guest Exports
- `memory`: Standard WASM linear memory.
- `da_alloc(len: i32) -> i32`: Allocate `len` bytes in guest linear memory and return its pointer.
- `da_dealloc(ptr: i32, len: i32)`: Free previously allocated memory.
- `da_describe() -> u64`: Return packed `(ptr << 32) | len` pointing to UTF-8 `GeneratorManifest` JSON (conforms to [schemas/manifest.v1.schema.json](../schemas/manifest.v1.schema.json)).
- `da_generate(req_ptr: i32, req_len: i32) -> u64`: Decode UTF-8 `WasmExecRequest` JSON at `req_ptr..req_ptr+req_len`, run generation, and return packed `(ptr << 32) | len` pointing to UTF-8 `WasmExecResponse` JSON (`{"status":"ok","outputs":{...}}` or `{"status":"err","message":"..."}`).

### Available Host Imports (`module = "da_host"`)
- `da_is_cancelled() -> i32` (`1` if cancelled, `0` otherwise)
- `da_report_progress(fraction: f32, ptr: i32, len: i32)`
- `da_noise_fbm_2d(x: f64, y: f64, seed: u64, octaves: u32, lacunarity: f64, gain: f64) -> f64`
