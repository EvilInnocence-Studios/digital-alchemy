//! Authoring SDK for write-once WebAssembly (`.wasm`) DA generator plugins.
//!
//! Compiles cleanly to both native targets (for fast Rust unit testing) and
//! `wasm32-unknown-unknown` (for cross-OS, cross-host distribution).

use std::collections::BTreeMap;

use da_ir::{
    CurveSetData, FloorplanGraphData, GraphData, HeightfieldData, PointCloudData, Polygon2DData,
    SceneIr, SubdivisionAlgorithmData,
};
use da_schema::{AssetCatalog, GeneratorManifest, ParamValue};
use da_stdlib::SeedStream;
use serde::{Deserialize, Serialize};

/// Wire-serializable port payload exchanged across the WASM boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum WirePortData {
    SceneIr(SceneIr),
    Heightfield(HeightfieldData),
    Polygon2D(Polygon2DData),
    CurveSet(CurveSetData),
    PointCloud(PointCloudData),
    Graph(GraphData),
    TagList(Vec<String>),
    SubdivisionAlgorithm(SubdivisionAlgorithmData),
    AssetCatalog(AssetCatalog),
    FloorplanGraph(FloorplanGraphData),
    Param {
        value: ParamValue,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
    },
    Custom {
        mime: String,
        bytes: Vec<u8>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
    },
}

/// Request envelope serialized by `da-core` and passed into a WASM plugin's `da_generate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmExecRequest {
    pub node_id: String,
    pub node_seed: u64,
    pub lod: u8,
    pub params: BTreeMap<String, ParamValue>,
    pub inputs: BTreeMap<String, Vec<WirePortData>>,
}

/// Response envelope returned by a WASM plugin's `da_generate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum WasmExecResponse {
    Ok {
        outputs: BTreeMap<String, Vec<WirePortData>>,
    },
    Err {
        message: String,
    },
}

/// Execution context inside a WASM (or native-tested) SDK plugin.
pub struct PluginContext {
    pub node_id: String,
    pub seed: SeedStream,
    pub lod: u8,
}

impl PluginContext {
    pub fn is_cancelled(&self) -> bool {
        host::is_cancelled()
    }

    pub fn report_progress(&self, fraction: f32, stage: &str) {
        host::report_progress(fraction, stage);
    }

    pub fn noise_fbm_2d(
        &self,
        x: f64,
        y: f64,
        seed: u64,
        octaves: u32,
        lacunarity: f64,
        gain: f64,
    ) -> f64 {
        host::noise_fbm_2d(x, y, seed, octaves, lacunarity, gain)
    }
}

/// Trait implemented by portable WASM generator plugins.
pub trait WasmGenerator {
    fn manifest(&self) -> GeneratorManifest;

    fn generate(
        &self,
        inputs: &BTreeMap<String, Vec<WirePortData>>,
        params: &BTreeMap<String, ParamValue>,
        ctx: &PluginContext,
    ) -> Result<BTreeMap<String, Vec<WirePortData>>, String>;
}

/// Host-imported functions when targeting `wasm32`, with native fallbacks for unit tests.
pub mod host {
    #[cfg(target_arch = "wasm32")]
    #[link(wasm_import_module = "da_host")]
    unsafe extern "C" {
        fn da_is_cancelled() -> i32;
        fn da_report_progress(fraction: f32, ptr: i32, len: i32);
        fn da_noise_fbm_2d(
            x: f64,
            y: f64,
            seed: u64,
            octaves: u32,
            lacunarity: f64,
            gain: f64,
        ) -> f64;
    }

    pub fn is_cancelled() -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            unsafe { da_is_cancelled() != 0 }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }

    pub fn report_progress(fraction: f32, stage: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            let bytes = stage.as_bytes();
            unsafe { da_report_progress(fraction, bytes.as_ptr() as i32, bytes.len() as i32) };
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (fraction, stage);
        }
    }

    pub fn noise_fbm_2d(
        x: f64,
        y: f64,
        seed: u64,
        octaves: u32,
        lacunarity: f64,
        gain: f64,
    ) -> f64 {
        #[cfg(target_arch = "wasm32")]
        {
            unsafe { da_noise_fbm_2d(x, y, seed, octaves, lacunarity, gain) }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            da_stdlib::fbm_2d(x, y, seed, octaves, lacunarity, gain)
        }
    }
}

/// Internal runtime helpers used by `export_wasm_generator!`.
#[doc(hidden)]
pub mod __private {
    use super::*;

    pub fn pack_bytes(mut bytes: Vec<u8>) -> u64 {
        let len = bytes.len() as u64;
        let ptr = bytes.as_mut_ptr() as u32 as u64;
        std::mem::forget(bytes);
        (ptr << 32) | len
    }

    pub fn alloc_buffer(len: i32) -> i32 {
        if len <= 0 {
            return 0;
        }
        let mut buf = Vec::<u8>::with_capacity(len as usize);
        let ptr = buf.as_mut_ptr() as i32;
        std::mem::forget(buf);
        ptr
    }

    /// # Safety
    /// `ptr` and `len` must match a buffer previously allocated by `alloc_buffer` or `pack_bytes`.
    pub unsafe fn dealloc_buffer(ptr: i32, len: i32) {
        if ptr != 0 && len > 0 {
            drop(unsafe { Vec::from_raw_parts(ptr as *mut u8, len as usize, len as usize) });
        }
    }

    pub fn run_describe<G: WasmGenerator + Default>() -> u64 {
        let generator = G::default();
        let bytes = serde_json::to_vec(&generator.manifest()).unwrap_or_default();
        pack_bytes(bytes)
    }

    /// # Safety
    /// `req_ptr` must point to `req_len` readable UTF-8 bytes in WASM linear memory.
    pub unsafe fn run_generate<G: WasmGenerator + Default>(req_ptr: i32, req_len: i32) -> u64 {
        let slice = if req_ptr == 0 || req_len <= 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(req_ptr as *const u8, req_len as usize) }
        };
        let response = match serde_json::from_slice::<WasmExecRequest>(slice) {
            Ok(req) => {
                let ctx = PluginContext {
                    node_id: req.node_id,
                    seed: SeedStream::from_u64(req.node_seed),
                    lod: req.lod,
                };
                let generator = G::default();
                match generator.generate(&req.inputs, &req.params, &ctx) {
                    Ok(outputs) => WasmExecResponse::Ok { outputs },
                    Err(message) => WasmExecResponse::Err { message },
                }
            }
            Err(e) => WasmExecResponse::Err {
                message: format!("Failed to decode WasmExecRequest: {e}"),
            },
        };
        let bytes = serde_json::to_vec(&response).unwrap_or_default();
        pack_bytes(bytes)
    }
}

/// Exports the standard DA WASM plugin ABI symbols (`da_alloc`, `da_dealloc`,
/// `da_describe`, `da_generate`) for a `WasmGenerator + Default` type.
#[macro_export]
macro_rules! export_wasm_generator {
    ($ty:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn da_alloc(len: i32) -> i32 {
            $crate::__private::alloc_buffer(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn da_dealloc(ptr: i32, len: i32) {
            unsafe { $crate::__private::dealloc_buffer(ptr, len) }
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn da_describe() -> u64 {
            $crate::__private::run_describe::<$ty>()
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn da_generate(req_ptr: i32, req_len: i32) -> u64 {
            unsafe { $crate::__private::run_generate::<$ty>(req_ptr, req_len) }
        }
    };
}
