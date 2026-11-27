//! Sandboxed `wasmtime` plugin loader for write-once `.wasm` DA generator plugins.
//!
//! Enforces fuel budgets, zero filesystem/network host capabilities, and cooperative
//! cancellation while exposing deterministic `da_host` stdlib functions.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use da_plugin_sdk::{WasmExecRequest, WasmExecResponse, WirePortData};
use da_schema::{GeneratorManifest, ParamValue, RuntimeKind, RuntimeSpec};
use da_stdlib::fbm_2d;
use wasmtime::{Caller, Config, Engine, Linker, Module, Store};

use crate::engine::CoreError;
use crate::generator::{CancelToken, ExecutionContext, Generator, ProgressReporter};
use crate::port::{PortData, PortMap};

const DEFAULT_FUEL_BUDGET: u64 = 500_000_000;

struct WasmHostState {
    cancel: CancelToken,
    progress: Option<ProgressReporter>,
}

/// A dynamically loaded WebAssembly generator implementing `da_core::Generator`.
pub struct WasmPluginGenerator {
    engine: Engine,
    module: Module,
    manifest: GeneratorManifest,
}

impl WasmPluginGenerator {
    /// Loads and validates a `.wasm` plugin file, querying its `da_describe` manifest.
    pub fn from_file(wasm_path: &Path) -> Result<Self, CoreError> {
        let bytes = std::fs::read(wasm_path).map_err(|e| CoreError::PluginLoad {
            path: wasm_path.display().to_string(),
            message: format!("Failed to read wasm file: {e}"),
        })?;
        Self::from_bytes(&bytes, &wasm_path.display().to_string())
    }

    /// Loads a `.wasm` plugin directly from bytes.
    pub fn from_bytes(wasm_bytes: &[u8], source_label: &str) -> Result<Self, CoreError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|e| CoreError::PluginLoad {
            path: source_label.to_string(),
            message: format!("Failed to create wasmtime engine: {e}"),
        })?;
        let module = Module::new(&engine, wasm_bytes).map_err(|e| CoreError::PluginLoad {
            path: source_label.to_string(),
            message: format!("Invalid WASM module: {e}"),
        })?;

        let linker = build_linker(&engine).map_err(|e| CoreError::PluginLoad {
            path: source_label.to_string(),
            message: e,
        })?;

        // Call `da_describe()` once to extract the self-describing manifest.
        let mut store = Store::new(
            &engine,
            WasmHostState {
                cancel: CancelToken::new(),
                progress: None,
            },
        );
        store
            .set_fuel(DEFAULT_FUEL_BUDGET)
            .map_err(|e| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: format!("Fuel config error: {e}"),
            })?;

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: format!("Failed to instantiate WASM module: {e}"),
            })?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: "WASM plugin missing exported 'memory'".to_string(),
            })?;
        let describe_fn = instance
            .get_typed_func::<(), u64>(&mut store, "da_describe")
            .map_err(|e| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: format!("WASM plugin missing 'da_describe() -> u64': {e}"),
            })?;

        let packed = describe_fn
            .call(&mut store, ())
            .map_err(|e| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: format!("da_describe trapped: {e}"),
            })?;

        let manifest_bytes = read_packed_bytes(&store, &memory, packed).map_err(|m| {
            CoreError::PluginLoad {
                path: source_label.to_string(),
                message: m,
            }
        })?;
        let mut manifest: GeneratorManifest =
            serde_json::from_slice(&manifest_bytes).map_err(|e| CoreError::PluginLoad {
                path: source_label.to_string(),
                message: format!("Invalid manifest JSON returned by da_describe: {e}"),
            })?;
        manifest.runtime = RuntimeSpec {
            kind: RuntimeKind::WasmComponent,
            entry: Some(source_label.to_string()),
        };

        Ok(Self {
            engine,
            module,
            manifest,
        })
    }
}

impl Generator for WasmPluginGenerator {
    fn manifest(&self) -> GeneratorManifest {
        self.manifest.clone()
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        if ctx.is_cancelled() {
            return Err(CoreError::Cancelled);
        }

        let wire_inputs: BTreeMap<String, Vec<WirePortData>> = inputs
            .iter()
            .map(|(k, vals)| (k.clone(), vals.iter().map(PortData::to_wire).collect()))
            .collect();

        let request = WasmExecRequest {
            node_id: ctx.node_id.clone(),
            node_seed: ctx.seed.as_u64(),
            lod: ctx.lod,
            params: params.clone(),
            inputs: wire_inputs,
        };
        let req_bytes = serde_json::to_vec(&request).map_err(|e| CoreError::NodeFailed {
            node_id: ctx.node_id.clone(),
            message: format!("Failed to encode WASM request: {e}"),
        })?;

        let linker = build_linker(&self.engine).map_err(|e| CoreError::NodeFailed {
            node_id: ctx.node_id.clone(),
            message: e,
        })?;
        let mut store = Store::new(
            &self.engine,
            WasmHostState {
                cancel: ctx.cancel.clone(),
                progress: ctx.progress.clone(),
            },
        );
        store
            .set_fuel(DEFAULT_FUEL_BUDGET)
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("Fuel error: {e}"),
            })?;

        let instance = linker
            .instantiate(&mut store, &self.module)
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("WASM instantiate error: {e}"),
            })?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: "Missing exported 'memory'".to_string(),
            })?;
        let alloc_fn = instance
            .get_typed_func::<i32, i32>(&mut store, "da_alloc")
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("Missing 'da_alloc': {e}"),
            })?;
        let dealloc_fn = instance
            .get_typed_func::<(i32, i32), ()>(&mut store, "da_dealloc")
            .ok();
        let gen_fn = instance
            .get_typed_func::<(i32, i32), u64>(&mut store, "da_generate")
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("Missing 'da_generate': {e}"),
            })?;

        let req_len = req_bytes.len() as i32;
        let req_ptr = alloc_fn
            .call(&mut store, req_len)
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("da_alloc failed: {e}"),
            })?;

        memory
            .write(&mut store, req_ptr as usize, &req_bytes)
            .map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("WASM memory write failed: {e}"),
            })?;

        let packed_resp = gen_fn
            .call(&mut store, (req_ptr, req_len))
            .map_err(|e| {
                if ctx.is_cancelled() {
                    CoreError::Cancelled
                } else {
                    CoreError::NodeFailed {
                        node_id: ctx.node_id.clone(),
                        message: format!("WASM da_generate trapped: {e}"),
                    }
                }
            })?;

        if let Some(df) = &dealloc_fn {
            let _ = df.call(&mut store, (req_ptr, req_len));
        }

        let resp_bytes = read_packed_bytes(&store, &memory, packed_resp).map_err(|m| {
            CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: m,
            }
        })?;

        let resp: WasmExecResponse =
            serde_json::from_slice(&resp_bytes).map_err(|e| CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message: format!("Invalid WasmExecResponse JSON: {e}"),
            })?;

        match resp {
            WasmExecResponse::Ok { outputs } => {
                let mut port_map = PortMap::new();
                for (port_name, values) in outputs {
                    for v in values {
                        port_map.push(port_name.clone(), PortData::from_wire(v));
                    }
                }
                Ok(port_map)
            }
            WasmExecResponse::Err { message } => Err(CoreError::NodeFailed {
                node_id: ctx.node_id.clone(),
                message,
            }),
        }
    }
}

fn build_linker(engine: &Engine) -> Result<Linker<WasmHostState>, String> {
    let mut linker: Linker<WasmHostState> = Linker::new(engine);

    linker
        .func_wrap(
            "da_host",
            "da_is_cancelled",
            |caller: Caller<'_, WasmHostState>| -> i32 {
                i32::from(caller.data().cancel.is_cancelled())
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            "da_host",
            "da_report_progress",
            |mut caller: Caller<'_, WasmHostState>, frac: f32, ptr: i32, len: i32| {
                let cb = caller.data().progress.clone();
                if let Some(cb) = cb
                    && let Some(wasmtime::Extern::Memory(mem)) = caller.get_export("memory")
                {
                    let mut buf = vec![0u8; len.max(0) as usize];
                    if mem.read(&caller, ptr as usize, &mut buf).is_ok() {
                        let stage = String::from_utf8_lossy(&buf);
                        cb(frac.clamp(0.0, 1.0), &stage);
                    }
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            "da_host",
            "da_noise_fbm_2d",
            |x: f64, y: f64, seed: u64, octaves: u32, lacunarity: f64, gain: f64| -> f64 {
                fbm_2d(x, y, seed, octaves, lacunarity, gain)
            },
        )
        .map_err(|e| e.to_string())?;

    Ok(linker)
}

fn read_packed_bytes(
    store: &Store<WasmHostState>,
    memory: &wasmtime::Memory,
    packed: u64,
) -> Result<Vec<u8>, String> {
    let ptr = (packed >> 32) as usize;
    let len = (packed & 0xFFFF_FFFF) as usize;
    let mut buf = vec![0u8; len];
    memory
        .read(store, ptr, &mut buf)
        .map_err(|e| format!("Failed reading WASM memory at {ptr}..{}: {e}", ptr + len))?;
    Ok(buf)
}

/// Discovers and loads all `.wasm` plugins inside `dir` (supports both flat `*.wasm` files
/// and `*.dapkg/plugin.wasm` bundles).
pub fn discover_wasm_plugins(dir: &Path) -> Result<Vec<Arc<dyn Generator>>, CoreError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut loaded: Vec<Arc<dyn Generator>> = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| CoreError::PluginLoad {
        path: dir.display().to_string(),
        message: format!("Failed reading plugin directory: {e}"),
    })?;

    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("wasm") {
            let plugin = WasmPluginGenerator::from_file(&p)?;
            loaded.push(Arc::new(plugin));
        } else if p.is_dir() {
            let pkg_wasm = p.join("plugin.wasm");
            if pkg_wasm.is_file() {
                let plugin = WasmPluginGenerator::from_file(&pkg_wasm)?;
                loaded.push(Arc::new(plugin));
            }
        }
    }
    Ok(loaded)
}
