# Digital Alchemy — Architecture Plan

> **Status:** Technical Direction Locked — See [implementation-plan.md](./implementation-plan.md) for the Detailed Implementation Plan  
> **Goal:** Design a host-agnostic, extensible DA framework that integrates cleanly into diverse third-party 3D applications (Blender, Unity, Daz Studio, Poser, Unreal, etc.) while supporting independently authored, composable, pluggable content generators (landscapes, buildings, rooms, plants, props, and beyond).

---

## 1. Vision & Core Design Principles

Building a DA framework that works across both **DCC tools** (Blender, Daz Studio, Poser) and **real-time engines** (Unity, Unreal, Godot) fails if it is treated as a simple mesh exporter or a lowest-common-denominator wrapper. Each host has different runtimes, coordinate systems, instancing models, material pipelines, and user expectations.

This architecture is guided by seven core principles:

1. **Host-Agnostic Core, Idiomatic Host Bridges** — Generators never import host APIs (`bpy`, `UnityEngine`, Daz SDK, `poser`). Host-specific translation lives strictly in thin **Host Bridge** adapters that translate canonical data into native constructs (native instances, Prefabs, Blender Collections, Daz Props/SubD, native materials).
2. **Semantic, Multi-Representation IR (Not Just Triangle Soup)** — Passing only raw triangles destroys information needed for composition and native quality. The framework exchanges rich intermediate representations: heightfields, SDF/voxel volumes, splines, skeletons, quad/SubD meshes, instance clouds, spatial graphs, and symbolic references to native host assets.
3. **Composable DAG Pipelines** — Generators are not isolated silos. A landscape generator's heightfield and biome masks feed into a road generator, which carves plots for a building generator, which delegates interior layouts to a room generator, while a plant generator scatters species avoiding footprints.
4. **Strict Determinism & Locality of Change** — Identical graphs, parameters, and seeds produce bit-for-bit (or structurally deterministic) identical results across OSes and host apps. Hierarchical seed derivation ensures modifying one room or tree does not scramble the rest of the world.
5. **Write-Once Plugins (Cross-Host & Cross-OS)** — A generator author should write a plant or building plugin once and run it inside Blender, Unity, Daz Studio, and Poser without maintaining four language ports.
6. **Bidirectional & Non-Destructive Workflows** — Host apps can feed user-authored inputs (hand-drawn splines, footprint meshes, native asset catalogs) *into* generators, and re-running a generator updates generated objects incrementally without wiping out unrelated scene work.
7. **Declarative Schemas Drive Host UI** — Generators describe their parameters, ports, constraints, and presets declaratively so every host bridge can auto-generate idiomatic parameter controls.

---

## 2. High-Level System Architecture

The system is organized into five decoupled layers:

```mermaid
flowchart TB
    subgraph Hosts["Third-Party Host Applications"]
        BL["Blender (Python / bpy)"]
        UN["Unity (C# / Editor & Runtime)"]
        DZ["Daz Studio (C++ SDK / Daz Script)"]
        PS["Poser (Python / C++)"]
        CLI["Standalone CLI & Previewer"]
    end

    subgraph Bridges["Host Bridge Layer (Idiomatic Adapters)"]
        B_BL["Blender Bridge"]
        B_UN["Unity Bridge"]
        B_DZ["Daz Bridge"]
        B_PS["Poser Bridge"]
        B_IO["USD / glTF / OBJ Exporter"]
    end

    subgraph Transport["Transport & ABI Boundary"]
        FFI["In-Process C ABI / Native FFI"]
        IPC["Out-of-Process Local Daemon (IPC / Shared Mem)"]
    end

    subgraph Core["DA Core Runtime (Rust / C++20)"]
        DAG["DAG Graph Engine & Scheduler"]
        IR["Universal Scene IR & Memory Store"]
        CACHE["Content-Addressed Cache"]
        SEED["Hierarchical Deterministic RNG"]
        STD["DA Standard Library (Noise, Geometry, Solvers)"]
        REG["Plugin Registry & Schema Validator"]
    end

    subgraph Plugins["Pluggable Content Generators"]
        P1["Landscape Generator"]
        P2["Building Generator"]
        P3["Room / Interior Generator"]
        P4["Plant / Vegetation Generator"]
        P5["Community / Custom Generators"]
    end

    BL --> B_BL
    UN --> B_UN
    DZ --> B_DZ
    PS --> B_PS
    CLI --> B_IO

    B_BL & B_UN & B_PS --> FFI
    B_DZ & B_PS --> IPC
    B_IO --> FFI

    FFI & IPC --> Core

    Core --> REG
    REG --> P1 & P2 & P3 & P4 & P5
    P1 & P2 & P3 & P4 & P5 -.-> STD
```

### Layer Responsibilities

| Layer | Responsibility |
| :--- | :--- |
| **Core Runtime** | Graph execution (DAG), memory management for Scene IR, caching, deterministic seeding, plugin lifecycle, progress/cancellation, and shared math/geometry utilities. |
| **Plugin Layer** | Domain-specific generators (landscapes, buildings, rooms, plants) packaged with declarative manifests and parameter schemas. |
| **Transport / ABI Layer** | Exposes the Core Runtime both **in-process** (C ABI for zero-copy speed) and **out-of-process** (local RPC + shared memory / file staging for constrained scripting hosts). |
| **Host Bridge Layer** | Converts coordinate systems, units, handedness, meshes, instances, rigs, and materials between Scene IR and the host's native API; generates host UI from parameter schemas; captures host scene inputs. |
| **Authoring & Dev Tooling** | Standalone CLI, headless batch runner, schema validator, and optional lightweight viewport/graph inspector for developing generators without launching heavy host apps. |

---

## 3. Core Language, ABI & Dual-Transport Strategy

The single hardest engineering constraint of supporting **Blender, Unity, Daz Studio, and Poser** simultaneously is their incompatible runtime environments:

- **Blender:** Embedded CPython 3.x (C/Rust extensions via `ctypes`, `cffi`, or native Python wheels).
- **Poser:** Embedded Python 3.x (older versions used Python 2.7) plus a C++ plugin SDK.
- **Daz Studio:** C++ SDK (Qt-based, strict ABI/compiler constraints) and Daz Script (ECMAScript/QtScript — **no native Python**).
- **Unity:** C# (.NET / IL2CPP) with P/Invoke to native dynamic libraries (`.dll`/`.so`/`.dylib`).
- **Unreal / Godot:** C++ / GDExtension (C ABI).

### Recommended Core Implementation: **Rust (with C ABI)** *(Alternative: C++20)*

| Factor | Rust Core | C++20 Core |
| :--- | :--- | :--- |
| **C ABI Interop** | First-class (`extern "C"`, `cbindgen`, PyO3, csbindgen) | Native |
| **Memory Safety in Plugin Host** | Eliminates host-crashing UB/segfaults inside Blender/Unity/Daz | Requires strict discipline |
| **WASM Plugin Hosting** | Best-in-class (`wasmtime` / Component Model) | Available, heavier integration |
| **Build & Cross-Compilation** | Cargo simplifies Windows/macOS/Linux builds dramatically | CMake + dependency management friction |
| **Existing Geometry Ecosystem** | Growing; can wrap C++ libs (e.g., Manifold, OpenVDB) if needed | Mature (CGAL, OpenVDB, OpenUSD) |

**Recommendation:** Implement the **Core Runtime in Rust**, expose a **stable C ABI (`libda_core`)**, and keep an escape hatch to wrap battle-tested C/C++ geometry kernels (such as Manifold for booleans or OpenUSD for interchange) behind FFI where needed.

### Dual Transport Mode (Why Both FFI and IPC Matter)

1. **In-Process FFI Mode (Primary for Unity, Blender, Unreal, Native C++ Daz Plugin):**
   - Host loads `libda_core` directly via P/Invoke (C#), `ctypes`/PyO3 (Python), or direct linking (C++).
   - Bulk geometry buffers (positions, normals, indices, heightfields) are passed as **flat typed arrays (Structure-of-Arrays)** via zero-copy pointers/spans.
2. **Local Sidecar / IPC Mode (Primary for Daz Script, Lightweight Poser Scripts, Crash Isolation):**
   - A lightweight `da-daemon` process runs locally and speaks a versioned protocol (JSON-RPC or gRPC over local pipe/WebSocket/HTTP) with binary payload transfer via shared memory or temporary binary/glTF/USD/DUF staging.
   - Huge practical win: a Daz Script bridge can be written in pure Daz Script in days without fighting Qt/MSVC ABI mismatches, and a crash or OOM in a heavy erosion simulation never crashes the user's unsaved host scene.

---

## 4. Universal Intermediate Representation (Scene IR)

The **Scene IR** is the lingua franca between generators and host bridges. It is stored in memory using **Structure-of-Arrays (SoA)** buffers for cache locality, fast serialization, and zero-copy handoff to host buffers.

### 4.1 Canonical Conventions

Every generator operates strictly in canonical space. Coordinate and unit conversions happen **exclusively in the Host Bridge**:

- **Coordinate System:** Right-Handed, **Y-Up** (`+X` right, `+Y` up, `-Z` forward — matches glTF, USD default, Daz, Poser, and cleanly converts to Unity/Blender/Unreal).
- **Units:** **Meters** (`1.0 = 1m`). Doorways are `~2.1m`, trees are `5–30m`, terrains are `100–10,000m`.
- **Winding Order:** Counter-Clockwise (CCW) front faces.
- **UV Origin:** Bottom-left `(0, 0)` (explicitly flagged in bridge conversion for DirectX/Unity/OpenGL differences).

### 4.2 Core Data Primitives

A `SceneIR` document contains a **Hierarchical Scene Graph** referencing typed, immutable, shareable data blocks:

```text
SceneIR
├── Metadata (seed, generator provenance, bounds, coordinate spec)
├── SceneGraph (Nodes: id, parent, local_transform, semantic_tags, payload_ref, sockets)
├── GeometryStore
│   ├── MeshData        (quads/ngons/tris, positions, normals, tangents, UV sets, vertex colors,
│   │                    creases, smoothing groups, material_slot_ids, custom attributes)
│   ├── HeightfieldData (2D f32 elevation grid, world bounds, splat/mask layers, hole mask)
│   ├── VolumeData      (Sparse voxel / SDF grid for caves, overhangs, CSG architecture)
│   ├── CurveData       (Polylines / Bézier / NURBS splines with radius, twist, attributes)
│   └── PointCloudData  (Positions, orientations, scales, semantic/instance attributes)
├── InstanceStore       (Prototype ref -> bulk array of transforms + per-instance overrides)
├── SkeletonStore       (Joint hierarchy, bind poses, skin weights — for wind trees, doors, props)
├── AssetRefStore       (Symbolic external references: e.g. "asset://furniture/chair?style=modern"
│                        with expected AABB, pivot, orientation, and fallback proxy geometry)
├── MaterialStore       (Canonical PBR / OpenPBR definitions + procedural texture buffers +
│                        semantic slot names for host material overrides)
└── SpatialAuxStore     (2D/3D graphs: floorplans, road networks, collision hulls, nav hints)
```

### 4.3 Why Each Primitive Matters

- **Quads & SubD Metadata in `MeshData`:** Daz Studio, Poser, and Blender artists expect clean quad topology and crease/SubD weights—not triangulated soup. Real-time bridges (Unity) triangulate deterministically at import time.
- **First-Class `InstanceStore`:** A forest with 50,000 leaves per tree or a city with 2,000 windows must be emitted as prototype references + transform arrays. Bridges map this to Blender Collection Instances / Geometry Nodes instances, Unity `Graphics.DrawMeshInstanced` / Prefab instances, and Daz `DzInstanceNode`—saving orders of magnitude in memory.
- **Symbolic `AssetRefStore` (Kitbashing & Native Libraries):** A Room generator does not need to procedurally model a photorealistic armchair if the user owns 500 Daz/Poser/Unity furniture assets. The generator queries a host-supplied **Asset Catalog** (containing only IDs, tags, bounding boxes, and sockets) and emits `AssetRef` placement nodes. If no catalog is bound, it falls back to procedural proxy meshes.
- **Semantic Tags & Sockets:** Every node carries structured metadata (`category: "door"`, `room_id: "kitchen_01"`, `lod: 0`) and named attachment transforms (`socket: "ceiling_light_mount"`, `socket: "wall_window_02"`). Downstream generators consume these sockets directly.

### 4.4 Interchange Formats (USD & glTF)

- **In-memory Scene IR** is used for fast DAG chaining and in-process FFI.
- **OpenUSD** and **glTF 2.0** are supported as built-in serialization targets for caching to disk, debugging, standalone viewing, and fallback import into any host that lacks a native bridge.

---

## 5. Pluggable Content Generator Architecture

### 5.1 Plugin Execution Tiers

To support both high-performance native algorithms and safe, cross-platform community plugins, the framework supports three plugin runtimes behind a single unified **Generator Interface**:

1. **Tier 1 — WebAssembly Plugins (WASM Component Model / WIT) *(Default for Distribution)***
   - Authors write generators in Rust, C++, Zig, C#, or AssemblyScript and compile to a single `.wasm` package.
   - Runs identically across Windows/macOS/Linux inside Blender, Unity, Daz, and Poser.
   - Sandboxed (no arbitrary filesystem/network access), memory-isolated (cannot crash the host), near-native speed.
2. **Tier 2 — Native Dynamic Plugins (`.dll` / `.so` / `.dylib`)**
   - Uses the exact same C ABI contract for compute-heavy workloads requiring SIMD, multi-threading, or GPU compute (e.g., large-scale hydraulic erosion, OpenVDB meshing, ML-assisted layout).
3. **Tier 3 — Scripted / Data-Driven Generators (Graph Macros, Lua/Rhai/Python)**
   - Allows technical artists to compose existing generators into reusable higher-level "meta-generators" (e.g., *Medieval Village* = Landscape + Road + Building + Plant sub-graph) or write lightweight rule scripts without a compiler.

### 5.2 Generator Contract & Lifecycle

Every generator plugin is a self-describing package containing:

1. **Manifest (`generator.manifest.json`):**
   - Unique ID (`com.acme.da.landscape.erosion`), semantic version, display name, domain category, supported capabilities/traits.
   - **Typed Input Ports** (required & optional — e.g., `boundary: Polygon2D`, `terrain: Heightfield`, `asset_catalog: AssetCatalog`).
   - **Typed Output Ports** (e.g., `scene: SceneIR`, `heightfield: Heightfield`, `biome_masks: MaskSet`).
   - **Declarative Parameter Schema** (used by hosts to auto-generate UI).
2. **Pure Execution Entry Point:**
   ```text
   Generate(inputs: PortMap, params: ParamValues, ctx: ExecutionContext) -> Result<PortMap, DiagnosticError>
   ```
   Where `ExecutionContext` provides:
   - Deterministic `SeedStream` scoped to this node
   - `RegionOfInterest` (optional bounding box / tile coord) and `DetailLevel (LOD)`
   - `CancelToken` and `ProgressReporter`
   - Access to the **DA Standard Library** host functions (noise, spatial queries, RNG, logging)
   - Capability callback to invoke **bound sub-generators** (dependency injection for modular generation)

### 5.3 Declarative Parameter Schema (Auto-Generated Host UI)

A generator describes its controls once:

```json
{
  "parameters": [
    {
      "id": "erosion_iterations",
      "label": "Erosion Iterations",
      "type": "int",
      "default": 50000,
      "min": 0,
      "max": 500000,
      "group": "Hydraulic Erosion",
      "hint": "slider"
    },
    {
      "id": "roof_style",
      "label": "Roof Style",
      "type": "enum",
      "options": ["gable", "hip", "flat", "mansard"],
      "default": "gable",
      "group": "Architecture"
    },
    {
      "id": "wall_material",
      "label": "Wall Material",
      "type": "material_ref",
      "default_slot": "brick_weathered"
    },
    {
      "id": "furniture_palette",
      "label": "Furniture Assets",
      "type": "asset_query",
      "tags": ["furniture", "living_room"]
    }
  ]
}
```

Each Host Bridge reads this schema and renders native UI:
- **Blender:** Dynamically registered `PropertyGroup` + `Panel` in the N-panel.
- **Unity:** `ScriptableObject` / `MonoBehaviour` with a custom Inspector drawer.
- **Daz Studio:** Native `DzBasicDialog` / Pane properties.
- **Poser:** Native Python dialog / parameter dials.

### 5.4 Capability Traits (Pluggable Sub-Generators)

To prevent monolithic generators, plugins can declare **Capability Interfaces** (traits) so generators can delegate sub-tasks cleanly:

- `ITerrainSurface` — Answers `sample_height(x, z)`, `sample_normal(x, z)`, `sample_slope(x, z)`.
- `IFloorplanSolver` — Takes a 2D footprint + room program → emits room polygons, adjacency graph, door/window portals.
- `IFacadeStyle` — Takes wall segments + openings → emits architectural trim, windows, siding, material slots.
- `IPropPopulator` — Takes a room volume + semantic type + `AssetCatalog` → emits placed furniture/props respecting clearance & accessibility constraints.
- `IFoliageProvider` — Takes biome/age/seed → emits tree/plant prototypes or instances.

This allows a user to swap a *Medieval Facade* plugin for a *Sci-Fi Facade* plugin inside the same Building Generator without rewriting building layout logic.

### 5.5 Shared DA Standard Library (`da-stdlib`)

To keep plugins small, consistent, and deterministic across languages, the core provides a shared toolkit exposed to plugins:

- **Deterministic Math & RNG:** SplitMix/DA64/Philox PRNGs, spatial hashing, deterministic floating-point utilities.
- **Noise & Fields:** Perlin, OpenSimplex, Worley/Voronoi, Curl noise, FBM, ridged multifractal, domain warping.
- **2D/3D Geometry Kernel:** Polygon offsetting/inset, straight skeleton (roofs!), Earcut/Delaunay triangulation, Voronoi diagrams, mesh extrusion/loft/sweep/bevel, UV projection & packing, normal/tangent generation, basic CSG/booleans.
- **Graph & Constraint Solvers:** A* pathfinding, Minimum Spanning Tree, Wave Function Collapse (WFC), 2D/3D rectangle packing, Poisson-disk sampling, L-system & CGA-like shape grammar evaluator.
- **Spatial Indexing:** Fast BVH, k-d tree, and 2D R-tree for collision avoidance and placement queries.

---

## 6. Domain Walkthroughs & Composition Example

### 6.1 How Each Target Domain Maps to the Architecture

| Generator Domain | Primary Inputs | Core Algorithm(s) | Scene IR Outputs |
| :--- | :--- | :--- | :--- |
| **Landscapes** | Bounds, seed, optional guide splines/masks | Multi-octave noise, hydraulic & thermal erosion, river carving, biome classification | `HeightfieldData` (elevation + splat masks) and/or LOD `MeshData`, water `MeshData`, biome `MaskSet` |
| **Buildings** | 2D footprint polygon (or terrain plot), height/style params, optional `IFacadeStyle` & `IFloorplanSolver` | Straight skeleton roofs, shape grammar (split/repeat/extrude), structural framing | Modular `MeshData` + `InstanceStore` (windows/pillars), exterior/interior sockets, floorplan `SpatialAuxStore` |
| **Rooms / Interiors** | Room polygon/volume, door/window portals, room type, `AssetCatalog` | Constraint-based placement (wall-hugging, clearance zones, sightlines, activity clusters), surface clutter scattering | Wall/floor/ceiling `MeshData`, `AssetRefStore` placements (native furniture), lighting sockets |
| **Plants / Vegetation** | Seed, species params, age, optional environment obstacles/light vector | Space colonization, L-systems, stochastic branching graphs, phyllotaxis | Branch `CurveData` or skinned `MeshData` + `SkeletonStore` (wind hierarchy), leaf/flower `InstanceStore` |

### 6.2 End-to-End Composed Pipeline: "Hillside Cottage Scene"

```mermaid
flowchart LR
    T["Landscape Generator\n(Heightfield + Erosion + Biomes)"]
    P["Plot & Road Generator\n(Flattens Site + Carves Path)"]
    B["Building Generator\n(Shell + Roof + Floorplan)"]
    R["Room Generator\n(Furnishes Interior via AssetCatalog)"]
    V["Plant Generator\n(Biome Trees & Shrubs)"]
    M["Scene Assembler\n(Merges IR + Resolves LODs)"]

    T -->|Heightfield + Biome Masks| P
    P -->|Modified Heightfield| M
    P -->|Building Footprint + Road Exclusion Mask| B
    P -->|Road Exclusion Mask + Terrain| V
    B -->|Exterior Shell + Instances| M
    B -->|Room Polygons + Portals| R
    B -->|Building Exclusion Mask| V
    R -->|Interior Geometry + Native AssetRefs| M
    V -->|Tree Prototypes + Leaf/Plant Instances| M
```

Because every arrow carries typed Scene IR data through the Core DAG Engine:
- Adjusting the **Room Generator's** clutter density only invalidates and re-runs `Room Generator → Scene Assembler`. The terrain erosion, building shell, and forest are served instantaneously from the **Content-Addressed Cache**.
- The exact same `.dagraph` file runs in **Blender** (spawning Blender Collections & Asset Library furniture), **Unity** (generating TerrainData + Prefabs), **Daz Studio** (placing Daz furniture props + Iray materials), and **Poser**.

---

## 7. Host Integration & Bridge Architecture

### 7.1 Host Bridge Responsibilities

Every Host Bridge implements a well-defined `HostAdapter` interface:

1. **Coordinate, Unit & Handedness Conversion:**
   - Applies exact basis transform matrices on positions, normals, tangents, transforms, and camera/light directions.
   - Reverses polygon winding order when converting to left-handed hosts (Unity, Unreal).
2. **Material Translation & Override Binding:**
   - Checks if the host scene already defines a material matching the semantic slot name (e.g., `da_brick_wall`) → reuses the user's native material if present.
   - Otherwise synthesizes a native PBR shader from the IR's canonical `MaterialStore` definition (Principled BSDF in Blender, URP/HDRP Lit in Unity, Iray Uber in Daz, SuperFly/PhysicalSurface in Poser).
3. **Host Scene Input Extraction (Host → Core):**
   - Extracts user-selected curves, footprint meshes, exclusion volumes, and terrain surfaces into Scene IR inputs.
   - Scans configured host asset folders/libraries to build a lightweight `AssetCatalog` (asset URI, semantic tags, bounding box, pivot) without loading full geometry into the DA core.
4. **Non-Destructive Incremental Sync (Core → Host):**
   - Every generated host object is tagged with deterministic provenance metadata (`da_graph_id`, `da_node_id`, `da_instance_key`, `content_hash`).
   - On regeneration, the bridge **diffs** the new Scene IR against existing tagged objects: unchanged objects are untouched, updated meshes are replaced in-place (preserving user-assigned materials or child objects when possible), and removed objects are cleaned up cleanly.

### 7.2 Target Host Integration Matrix

| Host App | Native Coords & Units | Primary Bridge Language | Recommended Transport | Instancing Strategy | Material Target | Key Quirks / Notes |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Blender** | RH, Z-Up, Meters | Python (`bpy`) | In-Process FFI (`ctypes` / PyO3 wheel) | Linked Object Data / Collection Instances / Geometry Nodes Point Cloud | Principled BSDF Shader Node Tree | Use `foreach_set` with NumPy/memoryview for fast mesh construction; preserve quads & creases for SubD. |
| **Unity** | LH, Y-Up, Meters | C# (Editor + Runtime) | In-Process FFI (P/Invoke Native Plugin) | Prefab Instances (Editor) / `Graphics.RenderMeshInstanced` (Runtime) | URP / HDRP / Standard Lit | Handedness flip requires triangle winding flip & tangent/normal adjustment; map `HeightfieldData` directly to `TerrainData`; support both Editor baking and Runtime streaming. |
| **Daz Studio** | RH, Y-Up, Centimeters | Daz Script (MVP) → C++ SDK (Pro) | Local IPC Daemon + `.duf`/binary staging (MVP) → FFI (C++ SDK) | `DzInstanceNode` / `DzInstanceGroupNode` | Iray Uber / PBRSkin / MDL | Daz Script has no Python and limited raw binary mesh performance; generating `.duf` JSON assets or using the C++ SDK (`DzFacetMesh`) gives fast, clean SubD + native instancing; leverage massive Daz prop libraries via `AssetCatalog`. |
| **Poser** | RH, Y-Up, PNU (`~2.621m`) or custom scale | Python 3 (`poser` module) | In-Process FFI (`ctypes`) or Local IPC Daemon | Geometry sharing / Props / Smart Props | SuperFly (Cycles-based) & FireFly | Scale conversion must respect user's Poser Display Units (PNU vs meters); Poser's Python API favors OBJ/PP2 import or `CreatePropFromGeom`—batching geometry creation avoids UI slowdowns. |
| **Unreal Engine** *(Future)* | LH, Z-Up, Centimeters | C++ Plugin / Python Editor | In-Process FFI (Direct C ABI) | `UInstancedStaticMeshComponent` / DA Graph Interop | Material Instances | Can complement Unreal's built-in DA framework by serving as cross-app generator nodes. |
| **Standalone / Web** | RH, Y-Up, Meters | Rust / TypeScript | Direct / WASM | Native GPU Instancing | glTF PBR / USD Preview | Ideal for rapid plugin authoring, headless CI rendering, and visual regression testing. |

---

## 8. Execution Semantics: Determinism, Caching, Streaming & UX

### 8.1 Hierarchical Seed Derivation

Never use a single global mutable RNG shared across nodes or sibling objects—adding one window would shift every subsequent random draw in the entire scene.

Instead, every random stream is derived deterministically via cryptographic/fast hashing (e.g., `BLAKE3` or `XXHash3`):

```text
node_seed    = hash(graph_seed, node_id)
element_seed = hash(node_seed, semantic_key_or_spatial_cell_id)
```

For spatial generators (e.g., scattering trees over tiles), seeds derive from **integer world tile coordinates `(tx, tz)`** so seamless infinite or tiled generation produces identical trees regardless of which order tiles are evaluated.

### 8.2 Content-Addressed Caching & Partial Re-Evaluation

Every DAG node computes a deterministic `CacheKey`:

```text
CacheKey = hash(plugin_id, plugin_version, canonical_params, input_port_hashes, node_seed, roi, lod)
```

- **L1 Cache (In-Memory LRU):** Holds live Scene IR blocks for sub-second interactive slider scrubbing.
- **L2 Cache (Optional Disk Cache):** Persists heavy intermediate artifacts (e.g., 4K eroded heightfields) across host sessions.

### 8.3 Spatial Streaming (Region of Interest) & LOD

Large worlds (especially in Unity runtime or big Blender scenes) cannot always be generated at maximum detail all at once.

- Generators declare whether they are **Bounded** (e.g., single room/building), **Tileable/Streamable** (e.g., procedural biome scatter, noise terrain), or **Global-Then-Tiled** (e.g., road network solved globally, road meshes generated per tile).
- Hosts pass a `RegionOfInterest` (`AABB` or tile index) and `LOD` (`0 = Hero`, `1 = Mid`, `2 = Far/Billboard`) in `ExecutionContext`.

### 8.4 Responsiveness, Progress & Cancellation

Host UIs freeze if heavy generation blocks the main thread:
- Generation runs on the Core Runtime's **background worker thread pool** (e.g., Rayon in Rust).
- Plugins poll `ctx.is_cancelled()` at natural loop boundaries; dragging a slider cancels the stale job and starts a fresh one (debounced).
- Only the final **Scene IR → Host Scene commit step** touches the host's main thread (required by Blender `bpy`, Unity main thread, and Daz Qt UI), optionally chunked across frames.

---

## 9. Developer Experience, Packaging & Testing

A plugin framework succeeds or fails on how pleasant it is to author generators.

### 9.1 Plugin Packaging (`.dapkg`)

Each generator distributes as a versioned archive/folder:

```text
my-plant-generator.dapkg/
├── generator.manifest.json   # ID, version, ports, parameter schema, capabilities
├── plugin.wasm               # Cross-platform WASM component (and/or native binaries per OS)
├── presets/                  # Default JSON parameter presets (oak.json, pine.json)
├── docs/                     # Usage docs & preview thumbnails
└── tests/                    # Golden determinism test cases
```

### 9.2 Authoring Workflow & Tooling

- **`da` CLI:**
  - `da init --lang rust --name my-building-gen` (scaffolds manifest, schema, build config, tests).
  - `da validate ./my-building-gen` (checks schema, port types, determinism, memory bounds).
  - `da run graph.dagraph --seed 42 --out preview.glb` (headless execution & export).
  - `da daemon` (runs the local IPC server for Daz Script / remote bridges).
- **Standalone Sandbox / Inspector (Phase 3):**
  - Lightweight native or WebGPU viewer + auto-generated parameter sidebar + basic node graph editor so generator authors can iterate in <1 second without booting Unity, Blender, or Daz Studio.
- **Automated Verification:**
  - **Determinism tests:** Run generator twice with identical inputs/seeds → assert identical IR hashes.
  - **Bridge round-trip tests:** Verify coordinate/winding/scale transforms with asymmetric canonical test fixtures (e.g., an L-shaped labeled cube with known UVs, normals, and instances) in every host.

---

## 10. Phased Implementation Roadmap

Trying to build all four hosts, WASM sandboxing, a visual node editor, and four complex generators simultaneously is a recipe for burnout. Build vertically in tight, demonstrable slices:

### Phase 0: Foundations & Spec Lock-In (2–3 Weeks)
- Finalize Core language choice (Rust recommended), Scene IR v0.1 schema (Mesh, PointCloud, InstanceStore, Heightfield, Material slot), and canonical coordinate spec.
- Implement `da-core`: DAG runner, hierarchical RNG, content-addressed in-memory cache, and C ABI surface.
- Implement `da-cli` with glTF 2.0 export so output can be inspected immediately in any 3D viewer.
- **Exit Criteria:** A dummy native generator executes through the DAG, caches results, and exports a verified glTF with meshes and instances.

### Phase 1: First Two Hosts + First Two Generators (4–6 Weeks)
- Build **Blender Bridge** (in-process Python FFI, auto-UI from schema, quad mesh + Collection Instances + Principled BSDF).
- Build **Unity Bridge** (C# P/Invoke, Editor Inspector auto-UI, handedness conversion, Prefab/Mesh generation).
- Build two distinct prototype generators to stress-test the IR:
  1. **Landscape Generator** (noise + basic erosion → `HeightfieldData` + biome masks + terrain mesh).
  2. **Simple Building or Plant Generator** (tests instancing, sockets, and composition with Landscape terrain).
- **Exit Criteria:** The exact same `.dagraph` runs natively inside both Blender and Unity with matching geometry, scale, orientation, and auto-generated parameter UIs.

### Phase 2: Plugin Portability (WASM) & Composition (4–6 Weeks)
- Integrate WASM Component Model runtime (`wasmtime`) into `da-core` alongside native plugins.
- Build `da-stdlib` v1 (noise, polygon ops, straight skeleton, L-system/grammar helpers, Poisson sampling).
- Implement **Bidirectional Host Inputs** (curves/footprints from host → core) and **AssetCatalog** (`AssetRefStore`) resolution.
- Add **Room / Interior Generator** + **Plant Generator** to validate multi-stage DAG composition and native asset placement.
- **Exit Criteria:** A `.wasm` generator compiled once runs unchanged in Blender and Unity, placing native host assets inside generated rooms on a generated landscape.

### Phase 3: IPC Daemon, Daz Studio & Poser Bridges (4–6 Weeks)
- Build `da-daemon` (local IPC + binary/glTF/USD/DUF staging).
- Build **Daz Studio Bridge** (Daz Script UI + `.duf` / binary mesh + `DzInstanceNode` + Daz Asset Library catalog integration + Iray material mapping).
- Build **Poser Bridge** (Python 3 bridge, PNU scale handling, SuperFly material mapping, prop/instance creation).
- Implement **Incremental Non-Destructive Sync** across all bridges.
- **Exit Criteria:** All four target apps (Blender, Unity, Daz Studio, Poser) run the same composed generator graphs and support native asset libraries.

### Phase 4: Polish, Ecosystem & Advanced Capabilities (Ongoing)
- Standalone visual node-graph editor & real-time WebGPU previewer.
- OpenUSD export/import support.
- Spatial streaming & runtime LODs for large open worlds (Unity/Unreal runtime).
- Optional GPU compute acceleration for erosion/voxels.
- Public Plugin SDK documentation and community generator templates.

---

## 11. Key Architectural Decisions (Locked In)

The following core architectural choices have been finalized and carried into [implementation-plan.md](./implementation-plan.md):

1. **Core Implementation Language:** **Rust** (Cargo workspace, C ABI for Python/C# FFI, `wasmtime` Component Model for cross-platform plugins).
2. **Primary Use Case Priority:** **Authoring / DCC Workflows** (Blender, Daz Studio, Poser, Unity Editor) — prioritizing quad/SubD quality, native instancing, asset catalogs, and non-destructive sync.
3. **Graph Authoring UX:** **JSON (`*.dagraph.json`)** for now, with an explicit schema (stable node/edge IDs, typed ports, `ui` layout metadata, `groups`, `exposed_parameters`) designed to plug directly into a future visual node editor.
4. **Daz Studio Integration Depth:** **Daz Script + Local IPC Daemon (`da-daemon`)** emitting native `.duf` scenes/props/instances, with a CLI `DzProcess` fallback.
5. **Licensing & Plugin Ecosystem Model:** *(Open — can be finalized before public release, e.g., MIT/Apache-2.0 dual license for core & SDK.)*
