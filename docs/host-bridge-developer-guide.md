# Digital Alchemy — Host Bridge Developer Guide

This guide explains how to integrate **Digital Alchemy** into additional third-party applications (such as **Unreal Engine, Houdini, Godot, Maya, Cinema 4D, or custom engines**).

---

## 1. Choosing a Transport Mode

The framework provides two first-class integration boundaries sharing the exact same Rust core, DAG scheduler, L1/L2 caches, and WASM plugin host:

| Mode | Best For | Pros | Reference Implementation |
| :--- | :--- | :--- | :--- |
| **In-Process C ABI (`da_ffi`)** | C++, C#, Python 3 (`ctypes`), Rust, GDExtension | Zero-copy typed buffer views (`DaSliceView`), lowest latency, no background process needed | [bridges/blender/](../bridges/blender/), [bridges/unity/](../bridges/unity/), [da_core.h](../crates/da-ffi/include/da_core.h) |
| **Local HTTP/JSON Daemon (`da-daemon`)** | Embedded scripting languages without native FFI (Daz Script, MaxScript, web UIs), or crash-isolated workflows | Zero ABI coupling, works with standard HTTP clients, shares persistent cache across apps, supports `.duf`/`.glb`/`.usda`/`.obj` file staging | [bridges/daz/](../bridges/daz/), [bridges/poser/](../bridges/poser/), [editor/index.html](../editor/index.html) |

> **Python Tip:** Always use pure `ctypes` against `da_ffi.dll/.so/.dylib` instead of linking `libpython`. One binary will then work across every host Python minor version (3.9, 3.10, 3.11, 3.12+) without recompiling wheels.

---

## 2. In-Process C ABI Reference (`da_core.h`)

Full header: [crates/da-ffi/include/da_core.h](../crates/da-ffi/include/da_core.h) (current `da_abi_version() == 1`).

### Typical Lifecycle
1. Check `da_abi_version() == 1`.
2. Call `da_engine_create(plugin_dir_utf8, cache_dir_utf8)` (either argument may be `NULL`).
3. Call `da_list_plugins_json(engine)` to discover available plugins and parameter schemas for your host UI. (Free returned strings with `da_string_free`.)
4. Call `da_execute_graph_json(engine, graph_json, host_inputs_json, lod, progress_cb, user_data)` → returns `DaExecResultHandle*` (on `NULL`, read `da_last_error()`).
5. Call `da_result_scene_manifest_json(res)` to obtain lightweight scene hierarchy, material slots, mesh summaries, and `AssetRef` metadata.
6. Read bulk geometry arrays zero-copy via `DaSliceView`:
   - `da_result_mesh_positions(res, mesh_idx)` (`[f32; 3]`, stride 12)
   - `da_result_mesh_normals(res, mesh_idx)` (`[f32; 3]`, stride 12)
   - `da_result_mesh_face_counts(res, mesh_idx)` (`u32`, stride 4)
   - `da_result_mesh_face_indices(res, mesh_idx)` (`u32`, stride 4)
   - `da_result_mesh_face_materials(res, mesh_idx)` (`u32`, stride 4)
   - `da_result_mesh_uvs(res, mesh_idx, uv_set_idx)` (`[f32; 2]`, stride 8)
   - `da_result_mesh_vertex_colors(res, mesh_idx, channel_idx)` (`[f32; 4]`, stride 16)
   - `da_result_heightfield_heights(res, hf_idx)` (`f32`, stride 4)
   - `da_result_instance_translations/rotations/scales(res, batch_idx)`
7. Free with `da_result_free(res)` when finished (all `DaSliceView` pointers remain valid until `da_result_free`).
8. Free engine on addon unload with `da_engine_destroy(engine)`.

---

## 3. Local Daemon HTTP/JSON API (`da-daemon`)

### Discovery & Authentication
When running, `da daemon` writes a user-private discovery file at `~/.da/daemon.json` (`%USERPROFILE%\.da\daemon.json` on Windows):

```json
{
  "host": "127.0.0.1",
  "port": 8765,
  "pid": 12345,
  "token": "<64-char-hex-session-token>",
  "staging_dir": "..."
}
```

All `/v1/*` endpoints require header:
```http
Authorization: Bearer <token>
```

### Endpoints

| Method | Path | Description |
| :--- | :--- | :--- |
| `GET` | `/v1/health` | Returns `{ status, abi_version, uptime_secs, plugin_count, active_jobs }` |
| `GET` | `/v1/plugins` | Returns JSON map of all registered `GeneratorManifest` objects |
| `GET` | `/v1/examples` | Returns map of example `*.dagraph.json` documents |
| `POST` | `/v1/graphs/validate` | Body: `GraphDocument` JSON → returns `{ diagnostics: [...] }` |
| `POST` | `/v1/jobs` | Body: `{ graph, host_inputs, lod, export_format: "glb"\|"duf"\|"usda"\|"obj"\|"ir_json" }` → returns `202 Accepted` `{ job_id, status }` |
| `GET` | `/v1/jobs/{id}` | Poll job progress, `output_path`, `content_hash`, `nodes_executed`, `cache_hits`, `l2_cache_hits` |
| `GET` | `/v1/jobs/{id}/artifact` | Streams the generated binary/text artifact for a completed job |
| `DELETE` | `/v1/jobs/{id}` | Cooperatively cancels an in-flight job |
| `POST` | `/v1/shutdown` | Gracefully stops the daemon |

---

## 4. Coordinate, Scale & Winding Conversion Checklist

Canonical Scene IR is **Right-Handed, `+Y` Up, `1.0 = 1m`, CCW front-face**.

| Target Host | Basis | Scale (`s`) | Position `(x, y, z)` | Quaternion `(qx, qy, qz, qw)` | Flip Winding? |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Canonical IR / glTF / USD** | RH, `+Y` Up | `1.0` (m) | `(x, y, z)` | `(qx, qy, qz, qw)` | No |
| **Blender** | RH, `+Z` Up | `1.0` (m) | `(x, -z, y)` | WXYZ: `(qw, qx, -qz, qy)` | No |
| **Unity** | LH, `+Y` Up | `1.0` (m) | `(x, y, -z)` | XYZW: `(-qx, -qy, qz, qw)` | **Yes** |
| **Unreal Engine** | LH, `+Z` Up | `100.0` (cm) | `(100x, 100z, 100y)` | `(-qx, -qz, -qy, qw)` | **Yes** |
| **Daz Studio** | RH, `+Y` Up | `100.0` (cm) | `(100x, 100y, 100z)` | `(qx, qy, qz, qw)` | No |
| **Poser** | RH, `+Y` Up | `1 / 2.62128` | `(sx, sy, sz)` | XYZ Euler from quat | No |

### Mandatory Bridge Verification
Run **`examples/canonical-fixture.dagraph.json`** through your bridge and confirm:
1. Red arm extends along **`+X`**, green tower rises along **`+Y` (up)**, blue nose points **forward (`-Z` canonical)**.
2. Total L-structure height equals **2.0 meters** in your host's native units.
3. All faces point outward (no inverted normals / inside-out culling).
4. `SubDCube` receives a Catmull-Clark subdivision modifier and edge crease weight `0.75`.
5. `PillarInstances` creates **3 linked instances** sharing a single prototype mesh/asset.

---

## 5. Non-Destructive Sync & Host Inputs Checklist

A first-class Host Bridge should implement these four behaviors:
1. **Provenance Tagging:** Store `da_graph_id`, `da_node_id`, and `da_content_hash` on every created host object inside a dedicated managed container (`DA_<graph_id>`). On re-generation, update or remove only tagged objects so unrelated scene elements are never harmed.
2. **Material Slot Reuse:** Look up existing host materials by `MaterialDef.slot_name` *before* creating a new shader. This ensures artist texture/shader tweaks persist across re-generations.
3. **Auto-Generated Parameter UI:** Read `GeneratorManifest.parameters` (or `GraphDocument.exposed_parameters`), group controls by `group`, respect `min`/`max`/`step`/`options`, and evaluate `visible_when` predicates dynamically.
4. **Host Asset Catalog Export:** Scan your host's native asset library into [schemas/asset-catalog.v1.schema.json](../schemas/asset-catalog.v1.schema.json) (converting bounds back to canonical meters) and resolve `NodePayload::AssetRef` URIs to native prefabs/objects before falling back to `fallback_mesh`.
