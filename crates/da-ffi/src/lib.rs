//! Stable `extern "C"` ABI boundary (`da_ffi`) for host bridges:
//! - Blender & Poser via Python `ctypes` (version-independent across Python 3.x)
//! - Unity Editor via C# `P/Invoke`
//! - C/C++ hosts via `include/da_core.h`

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::{Arc, Mutex};

use da_core::{CancelToken, ExecutionOutput, DaEngine, PortData, ProgressReporter};
use da_gen_building::BuildingGenerator;
use da_gen_landscape::LandscapeGenerator;
use da_gen_room::RoomGenerator;
use da_ir::{CurveSetData, export_duf, export_glb, export_obj, export_usda};
use da_schema::{AssetCatalog, GraphDocument};
use serde::{Deserialize, Serialize};

pub const DA_ABI_VERSION: u32 = 1;

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::new("").unwrap());
}

fn set_last_error(msg: impl Into<String>) {
    let clean = msg.into().replace('\0', " ");
    LAST_ERROR.with(|cell| {
        *cell.borrow_mut() = CString::new(clean).unwrap_or_else(|_| CString::new("error").unwrap());
    });
}

fn clear_last_error() {
    set_last_error("");
}

/// Zero-copy typed buffer slice view valid for the lifetime of its parent `DaExecResult`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DaSliceView {
    pub ptr: *const c_void,
    pub len: usize,
    pub stride: usize,
}

impl DaSliceView {
    pub const EMPTY: Self = Self {
        ptr: ptr::null(),
        len: 0,
        stride: 0,
    };

    fn from_slice<T>(slice: &[T]) -> Self {
        if slice.is_empty() {
            Self::EMPTY
        } else {
            Self {
                ptr: slice.as_ptr() as *const c_void,
                len: slice.len(),
                stride: std::mem::size_of::<T>(),
            }
        }
    }
}

/// Heap-allocated byte buffer owned by the caller; release via `da_bytes_free`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DaBytes {
    pub ptr: *mut u8,
    pub len: usize,
}

impl DaBytes {
    pub const EMPTY: Self = Self {
        ptr: ptr::null_mut(),
        len: 0,
    };
}

/// Progress callback invoked during graph execution.
pub type DaProgressFn = Option<extern "C" fn(f32, *const c_char, *mut c_void)>;

/// Opaque engine handle.
pub struct DaEngineHandle {
    engine: DaEngine,
    active_cancel: Mutex<CancelToken>,
}

/// Opaque graph execution result handle.
pub struct DaExecResultHandle {
    output: ExecutionOutput,
}

/// Optional host-supplied inputs passed as UTF-8 JSON to `da_execute_graph_json`.
#[derive(Debug, Default, Deserialize)]
struct HostInputsEnvelope {
    #[serde(default)]
    asset_catalogs: BTreeMap<String, AssetCatalog>,
    #[serde(default)]
    polygons_2d: BTreeMap<String, Vec<[f32; 2]>>,
    #[serde(default)]
    curve_sets: BTreeMap<String, CurveSetData>,
}

/// Compact metadata manifest returned by `da_result_scene_manifest_json`.
/// Bulk vertex/index/transform arrays are accessed zero-copy via `DaSliceView` getters.
#[derive(Debug, Serialize)]
struct SceneManifestView<'a> {
    version: u32,
    content_hash: String,
    bounds: da_ir::Aabb3,
    stats: StatsView<'a>,
    materials: &'a [da_ir::MaterialDef],
    nodes: &'a [da_ir::SceneNode],
    meshes: Vec<MeshSummaryView<'a>>,
    heightfields: Vec<HeightfieldSummaryView<'a>>,
    instance_batches: Vec<InstanceBatchSummaryView<'a>>,
    asset_refs: &'a [da_ir::AssetRefData],
}

#[derive(Debug, Serialize)]
struct StatsView<'a> {
    nodes_executed: usize,
    cache_hits: usize,
    cache_misses: usize,
    cached_nodes: &'a [String],
}

#[derive(Debug, Serialize)]
struct MeshSummaryView<'a> {
    id: &'a str,
    vertex_count: usize,
    normal_count: usize,
    face_count: usize,
    corner_count: usize,
    uv_set_names: Vec<&'a str>,
    vertex_color_names: Vec<&'a str>,
    edge_creases: &'a [da_ir::EdgeCrease],
    subd_hint: da_ir::SubdHint,
}

#[derive(Debug, Serialize)]
struct HeightfieldSummaryView<'a> {
    id: &'a str,
    width: u32,
    depth: u32,
    world_size_xz: [f32; 2],
    origin: [f32; 3],
    mask_names: Vec<&'a str>,
}

#[derive(Debug, Serialize)]
struct InstanceBatchSummaryView<'a> {
    id: &'a str,
    prototype: da_ir::InstancePrototype,
    count: usize,
}

fn to_c_string_ptr(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(cs) => cs.into_raw(),
        Err(e) => {
            set_last_error(format!("String contained interior NUL byte: {e}"));
            ptr::null_mut()
        }
    }
}

unsafe fn read_c_str<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err("Null string pointer".to_string());
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|e| format!("Invalid UTF-8 string: {e}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn da_abi_version() -> u32 {
    DA_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn da_last_error() -> *const c_char {
    LAST_ERROR.with(|cell| cell.borrow().as_ptr())
}

/// Creates a new `DaEngine` with built-in fixtures, first-party generators,
/// and optional dynamically discovered `.wasm` plugins from `plugin_dir_utf8`.
///
/// # Safety
/// `plugin_dir_utf8` and `cache_dir_utf8` may be null or valid NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_engine_create(
    plugin_dir_utf8: *const c_char,
    cache_dir_utf8: *const c_char,
) -> *mut DaEngineHandle {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let mut engine = DaEngine::with_builtins();
        engine.registry_mut().register(Arc::new(LandscapeGenerator));
        engine.registry_mut().register(Arc::new(BuildingGenerator));
        engine.registry_mut().register(Arc::new(RoomGenerator));
        for g in da_gen_util::utility_generators() {
            engine.registry_mut().register(g);
        }

        if !plugin_dir_utf8.is_null() {
            match unsafe { read_c_str(plugin_dir_utf8) } {
                Ok(dir) if !dir.trim().is_empty() => {
                    if let Err(e) = engine.registry_mut().load_plugin_dir(std::path::Path::new(dir))
                    {
                        set_last_error(format!("{e}"));
                        return ptr::null_mut();
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    set_last_error(e);
                    return ptr::null_mut();
                }
            }
        }

        if !cache_dir_utf8.is_null() {
            match unsafe { read_c_str(cache_dir_utf8) } {
                Ok(dir) if !dir.trim().is_empty() => {
                    if let Err(e) = engine.enable_disk_cache(dir) {
                        set_last_error(format!("Failed initializing L2 disk cache: {e}"));
                        return ptr::null_mut();
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    set_last_error(e);
                    return ptr::null_mut();
                }
            }
        }

        Box::into_raw(Box::new(DaEngineHandle {
            engine,
            active_cancel: Mutex::new(CancelToken::new()),
        }))
    }));
    match result {
        Ok(ptr) => ptr,
        Err(_) => {
            set_last_error("Panic during da_engine_create");
            ptr::null_mut()
        }
    }
}

/// Destroys a `DaEngine` created by `da_engine_create`.
///
/// # Safety
/// `engine` must be null or a valid pointer previously returned by `da_engine_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_engine_destroy(engine: *mut DaEngineHandle) {
    if !engine.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(unsafe { Box::from_raw(engine) });
        }));
    }
}

/// Returns a JSON object mapping registered generator IDs to their full `GeneratorManifest`.
/// Caller must free the returned string with `da_string_free`.
///
/// # Safety
/// `engine` must be a valid pointer returned by `da_engine_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_list_plugins_json(engine: *const DaEngineHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if engine.is_null() {
            set_last_error("Null engine pointer");
            return ptr::null_mut();
        }
        let eng = unsafe { &*engine };
        let manifests = eng.engine.registry().manifests();
        match serde_json::to_string(&manifests) {
            Ok(s) => to_c_string_ptr(s),
            Err(e) => {
                set_last_error(format!("Failed to serialize manifests: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_list_plugins_json");
        ptr::null_mut()
    })
}

/// Returns the JSON `GeneratorManifest` for a single plugin ID, or null if not found.
///
/// # Safety
/// `engine` and `plugin_id` must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_get_plugin_manifest_json(
    engine: *const DaEngineHandle,
    plugin_id: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if engine.is_null() {
            set_last_error("Null engine pointer");
            return ptr::null_mut();
        }
        let id = match unsafe { read_c_str(plugin_id) } {
            Ok(s) => s,
            Err(e) => {
                set_last_error(e);
                return ptr::null_mut();
            }
        };
        let eng = unsafe { &*engine };
        let Some(generator) = eng.engine.registry().get(id) else {
            set_last_error(format!("Unknown plugin '{id}'"));
            return ptr::null_mut();
        };
        match serde_json::to_string(&generator.manifest()) {
            Ok(s) => to_c_string_ptr(s),
            Err(e) => {
                set_last_error(format!("Manifest serialization failed: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_get_plugin_manifest_json");
        ptr::null_mut()
    })
}

/// Validates a `*.dagraph.json` string and returns a JSON array of `ValidationDiagnostic`.
///
/// # Safety
/// `engine` and `graph_json` must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_validate_graph_json(
    engine: *const DaEngineHandle,
    graph_json: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if engine.is_null() {
            set_last_error("Null engine pointer");
            return ptr::null_mut();
        }
        let g_str = match unsafe { read_c_str(graph_json) } {
            Ok(s) => s,
            Err(e) => {
                set_last_error(e);
                return ptr::null_mut();
            }
        };
        let graph: GraphDocument = match serde_json::from_str(g_str) {
            Ok(g) => g,
            Err(e) => {
                set_last_error(format!("Invalid graph JSON: {e}"));
                return ptr::null_mut();
            }
        };
        let eng = unsafe { &*engine };
        let diags = eng.engine.validate(&graph);
        match serde_json::to_string(&diags) {
            Ok(s) => to_c_string_ptr(s),
            Err(e) => {
                set_last_error(format!("Failed to serialize diagnostics: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_validate_graph_json");
        ptr::null_mut()
    })
}

/// Signals cooperative cancellation for any in-flight graph execution on `engine`.
///
/// # Safety
/// `engine` must be a valid non-null pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_cancel_all(engine: *const DaEngineHandle) {
    if !engine.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let eng = unsafe { &*engine };
            if let Ok(guard) = eng.active_cancel.lock() {
                guard.cancel();
            }
        }));
    }
}

/// Executes a `*.dagraph.json` string with optional `host_inputs_json` (may be null).
/// Returns an opaque `DaExecResultHandle` (free with `da_result_free`), or null on error.
///
/// # Safety
/// `engine` and `graph_json` must be valid non-null pointers. `host_inputs_json` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_execute_graph_json(
    engine: *mut DaEngineHandle,
    graph_json: *const c_char,
    host_inputs_json: *const c_char,
    lod: u8,
    progress_cb: DaProgressFn,
    user_data: *mut c_void,
) -> *mut DaExecResultHandle {
    let user_data_addr = user_data as usize;
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if engine.is_null() {
            set_last_error("Null engine pointer");
            return ptr::null_mut();
        }
        let g_str = match unsafe { read_c_str(graph_json) } {
            Ok(s) => s,
            Err(e) => {
                set_last_error(e);
                return ptr::null_mut();
            }
        };
        let graph: GraphDocument = match serde_json::from_str(g_str) {
            Ok(g) => g,
            Err(e) => {
                set_last_error(format!("Invalid graph JSON: {e}"));
                return ptr::null_mut();
            }
        };

        let mut host_inputs: BTreeMap<String, PortData> = BTreeMap::new();
        if !host_inputs_json.is_null() {
            let hi_str = match unsafe { read_c_str(host_inputs_json) } {
                Ok(s) => s,
                Err(e) => {
                    set_last_error(e);
                    return ptr::null_mut();
                }
            };
            if !hi_str.trim().is_empty() {
                let env: HostInputsEnvelope = match serde_json::from_str(hi_str) {
                    Ok(v) => v,
                    Err(e) => {
                        set_last_error(format!("Invalid host_inputs JSON: {e}"));
                        return ptr::null_mut();
                    }
                };
                for (k, v) in env.asset_catalogs {
                    host_inputs.insert(k, PortData::AssetCatalog(Arc::new(v)));
                }
                for (k, v) in env.polygons_2d {
                    host_inputs.insert(k, PortData::Polygon2D(Arc::new(da_ir::Polygon2DData::from(v))));
                }
                for (k, v) in env.curve_sets {
                    host_inputs.insert(k, PortData::CurveSet(Arc::new(v)));
                }
            }
        }

        let eng = unsafe { &*engine };
        let cancel = CancelToken::new();
        if let Ok(mut guard) = eng.active_cancel.lock() {
            *guard = cancel.clone();
        }

        let progress: Option<ProgressReporter> = progress_cb.map(|cb| {
            let reporter: ProgressReporter = Arc::new(move |frac: f32, stage: &str| {
                if let Ok(cs) = CString::new(stage.replace('\0', " ")) {
                    cb(frac, cs.as_ptr(), user_data_addr as *mut c_void);
                }
            });
            reporter
        });

        match eng
            .engine
            .execute_graph(&graph, &host_inputs, lod, cancel, progress)
        {
            Ok(output) => Box::into_raw(Box::new(DaExecResultHandle { output })),
            Err(e) => {
                set_last_error(format!("{e}"));
                ptr::null_mut()
            }
        }
    }));

    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_execute_graph_json");
        ptr::null_mut()
    })
}

/// Returns compact JSON describing scene hierarchy, materials, mesh summaries,
/// heightfield summaries, and instance batch metadata.
///
/// # Safety
/// `res` must be a valid pointer returned by `da_execute_graph_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_scene_manifest_json(
    res: *const DaExecResultHandle,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if res.is_null() {
            set_last_error("Null result pointer");
            return ptr::null_mut();
        }
        let r = unsafe { &*res };
        let scene = &r.output.scene;
        let view = SceneManifestView {
            version: scene.version,
            content_hash: scene.content_hash_hex(),
            bounds: scene.bounds,
            stats: StatsView {
                nodes_executed: r.output.stats.nodes_executed,
                cache_hits: r.output.stats.cache_hits,
                cache_misses: r.output.stats.cache_misses,
                cached_nodes: &r.output.stats.cached_nodes,
            },
            materials: &scene.materials,
            nodes: &scene.nodes,
            meshes: scene
                .meshes
                .iter()
                .map(|m| MeshSummaryView {
                    id: &m.id,
                    vertex_count: m.positions.len(),
                    normal_count: m.normals.len(),
                    face_count: m.face_vertex_counts.len(),
                    corner_count: m.face_vertex_indices.len(),
                    uv_set_names: m.uv_sets.iter().map(|u| u.name.as_str()).collect(),
                    vertex_color_names: m.vertex_colors.iter().map(|c| c.name.as_str()).collect(),
                    edge_creases: &m.edge_creases,
                    subd_hint: m.subd_hint,
                })
                .collect(),
            heightfields: scene
                .heightfields
                .iter()
                .map(|hf| HeightfieldSummaryView {
                    id: &hf.id,
                    width: hf.width,
                    depth: hf.depth,
                    world_size_xz: hf.world_size_xz,
                    origin: hf.origin,
                    mask_names: hf.masks.keys().map(String::as_str).collect(),
                })
                .collect(),
            instance_batches: scene
                .instance_batches
                .iter()
                .map(|b| InstanceBatchSummaryView {
                    id: &b.id,
                    prototype: b.prototype,
                    count: b.len(),
                })
                .collect(),
            asset_refs: &scene.asset_refs,
        };
        match serde_json::to_string(&view) {
            Ok(s) => to_c_string_ptr(s),
            Err(e) => {
                set_last_error(format!("Failed to serialize scene manifest: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_result_scene_manifest_json");
        ptr::null_mut()
    })
}

/// Zero-copy `[f32; 3]` position buffer view for `mesh_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_positions(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .map(|m| DaSliceView::from_slice(&m.positions))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 3]` normal buffer view for `mesh_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_normals(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .map(|m| DaSliceView::from_slice(&m.normals))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `u32` polygon corner count buffer view for `mesh_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_face_counts(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .map(|m| DaSliceView::from_slice(&m.face_vertex_counts))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `u32` flattened corner vertex index buffer view for `mesh_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_face_indices(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .map(|m| DaSliceView::from_slice(&m.face_vertex_indices))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `u32` per-face material slot index buffer view for `mesh_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_face_materials(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .map(|m| DaSliceView::from_slice(&m.face_material_indices))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 2]` UV coordinate buffer view for `mesh_idx` and `uv_set_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_uvs(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
    uv_set_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .and_then(|m| m.uv_sets.get(uv_set_idx as usize))
        .map(|u| DaSliceView::from_slice(&u.coords))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 4]` vertex color buffer view for `mesh_idx` and `channel_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_mesh_vertex_colors(
    res: *const DaExecResultHandle,
    mesh_idx: u32,
    channel_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .meshes
        .get(mesh_idx as usize)
        .and_then(|m| m.vertex_colors.get(channel_idx as usize))
        .map(|c| DaSliceView::from_slice(&c.colors))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `f32` height array view for `hf_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_heightfield_heights(
    res: *const DaExecResultHandle,
    hf_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .heightfields
        .get(hf_idx as usize)
        .map(|hf| DaSliceView::from_slice(&hf.heights))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 3]` instance translations for `batch_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_instance_translations(
    res: *const DaExecResultHandle,
    batch_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .instance_batches
        .get(batch_idx as usize)
        .map(|b| DaSliceView::from_slice(&b.translations))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 4]` instance quaternions (XYZW) for `batch_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_instance_rotations(
    res: *const DaExecResultHandle,
    batch_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .instance_batches
        .get(batch_idx as usize)
        .map(|b| DaSliceView::from_slice(&b.rotations_xyzw))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Zero-copy `[f32; 3]` instance scales for `batch_idx`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_instance_scales(
    res: *const DaExecResultHandle,
    batch_idx: u32,
) -> DaSliceView {
    if res.is_null() {
        return DaSliceView::EMPTY;
    }
    let r = unsafe { &*res };
    r.output
        .scene
        .instance_batches
        .get(batch_idx as usize)
        .map(|b| DaSliceView::from_slice(&b.scales))
        .unwrap_or(DaSliceView::EMPTY)
}

/// Exports the execution result to a binary glTF 2.0 (`.glb`) buffer.
/// Caller must free via `da_bytes_free`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_export_glb(res: *const DaExecResultHandle) -> DaBytes {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if res.is_null() {
            set_last_error("Null result pointer");
            return DaBytes::EMPTY;
        }
        let r = unsafe { &*res };
        match export_glb(&r.output.scene) {
            Ok(bytes) => {
                let mut boxed = bytes.into_boxed_slice();
                let ptr = boxed.as_mut_ptr();
                let len = boxed.len();
                std::mem::forget(boxed);
                DaBytes { ptr, len }
            }
            Err(e) => {
                set_last_error(format!("GLB export failed: {e}"));
                DaBytes::EMPTY
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_result_export_glb");
        DaBytes::EMPTY
    })
}

/// Exports the execution result to Wavefront `.obj` UTF-8 text.
/// Caller must free via `da_string_free`.
///
/// # Safety
/// `res` must be a valid non-null result handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_export_obj(res: *const DaExecResultHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if res.is_null() {
            set_last_error("Null result pointer");
            return ptr::null_mut();
        }
        let r = unsafe { &*res };
        match export_obj(&r.output.scene) {
            Ok(obj) => to_c_string_ptr(obj),
            Err(e) => {
                set_last_error(format!("OBJ export failed: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_result_export_obj");
        ptr::null_mut()
    })
}

/// Exports the execution result to Daz Studio `.duf` (DSON v0.6.0.0) UTF-8 JSON.
/// Caller must free via `da_string_free`.
///
/// # Safety
/// `res` must be a valid non-null result handle. `scene_title` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_export_duf(
    res: *const DaExecResultHandle,
    scene_title: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if res.is_null() {
            set_last_error("Null result pointer");
            return ptr::null_mut();
        }
        let title = if scene_title.is_null() {
            "da_scene"
        } else {
            unsafe { read_c_str(scene_title) }.unwrap_or("da_scene")
        };
        let r = unsafe { &*res };
        match export_duf(&r.output.scene, title) {
            Ok(duf) => to_c_string_ptr(duf),
            Err(e) => {
                set_last_error(format!("DUF export failed: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_result_export_duf");
        ptr::null_mut()
    })
}

/// Exports the execution result to OpenUSD ASCII (`.usda`) UTF-8 text.
/// Caller must free via `da_string_free`.
///
/// # Safety
/// `res` must be a valid non-null result handle. `scene_name` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_export_usda(
    res: *const DaExecResultHandle,
    scene_name: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if res.is_null() {
            set_last_error("Null result pointer");
            return ptr::null_mut();
        }
        let name = if scene_name.is_null() {
            "DAScene"
        } else {
            unsafe { read_c_str(scene_name) }.unwrap_or("DAScene")
        };
        let r = unsafe { &*res };
        match export_usda(&r.output.scene, name) {
            Ok(usda) => to_c_string_ptr(usda),
            Err(e) => {
                set_last_error(format!("USDA export failed: {e}"));
                ptr::null_mut()
            }
        }
    }));
    result.unwrap_or_else(|_| {
        set_last_error("Panic during da_result_export_usda");
        ptr::null_mut()
    })
}

/// Frees a `DaExecResultHandle` returned by `da_execute_graph_json`.
///
/// # Safety
/// `res` must be null or a valid pointer previously returned by `da_execute_graph_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_result_free(res: *mut DaExecResultHandle) {
    if !res.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(unsafe { Box::from_raw(res) });
        }));
    }
}

/// Frees a UTF-8 C string returned by `da_*_json` or `da_result_export_obj`.
///
/// # Safety
/// `s` must be null or a valid pointer previously returned by this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_string_free(s: *mut c_char) {
    if !s.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(unsafe { CString::from_raw(s) });
        }));
    }
}

/// Frees a `DaBytes` buffer returned by `da_result_export_glb`.
///
/// # Safety
/// `bytes` must have been returned by this library and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn da_bytes_free(bytes: DaBytes) {
    if !bytes.ptr.is_null() && bytes.len > 0 {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let slice_ptr = ptr::slice_from_raw_parts_mut(bytes.ptr, bytes.len);
            drop(unsafe { Box::from_raw(slice_ptr) });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_c_abi_lifecycle_and_zero_copy_views() {
        unsafe {
            assert_eq!(da_abi_version(), 1);
            let engine = da_engine_create(ptr::null(), ptr::null());
            assert!(!engine.is_null());

            let plugins_ptr = da_list_plugins_json(engine);
            assert!(!plugins_ptr.is_null());
            let plugins_str = CStr::from_ptr(plugins_ptr).to_str().unwrap().to_string();
            da_string_free(plugins_ptr);
            assert!(plugins_str.contains("com.da.landscape.erosion"));
            assert!(plugins_str.contains("com.da.building.modular"));

            let graph_json = CString::new(
                r#"{
                    "schema_version": "1.0.0",
                    "graph_id": "ffi_test",
                    "name": "FFI Test",
                    "seed": 7,
                    "nodes": [{
                        "id": "b1",
                        "generator": "com.da.building.modular",
                        "version_req": "^0.1",
                        "params": { "floors": 2, "roof_style": "gable" }
                    }],
                    "edges": [],
                    "outputs": [{ "node": "b1", "port": "scene", "layer": "buildings" }]
                }"#,
            )
            .unwrap();

            let res = da_execute_graph_json(
                engine,
                graph_json.as_ptr(),
                ptr::null(),
                0,
                None,
                ptr::null_mut(),
            );
            assert!(!res.is_null(), "Error: {:?}", CStr::from_ptr(da_last_error()));

            let manifest_ptr = da_result_scene_manifest_json(res);
            assert!(!manifest_ptr.is_null());
            let manifest_json = CStr::from_ptr(manifest_ptr).to_str().unwrap();
            let parsed: serde_json::Value = serde_json::from_str(manifest_json).unwrap();
            da_string_free(manifest_ptr);

            let mesh_count = parsed["meshes"].as_array().unwrap().len();
            assert!(mesh_count >= 2);
            let pos_view = da_result_mesh_positions(res, 0);
            assert!(!pos_view.ptr.is_null());
            assert_eq!(pos_view.stride, 12);
            assert!(pos_view.len > 0);

            let inst_t = da_result_instance_translations(res, 0);
            assert!(!inst_t.ptr.is_null());
            assert!(inst_t.len > 0);

            let glb = da_result_export_glb(res);
            assert!(!glb.ptr.is_null());
            assert!(glb.len > 64);
            da_bytes_free(glb);

            da_result_free(res);
            da_engine_destroy(engine);
        }
    }
}
