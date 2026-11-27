//! DA Core Runtime: DAG compiler, parallel scheduler, content-addressed cache,
//! plugin registry, and built-in reference/fixture generators.

pub mod builtin;
pub mod disk_cache;
pub mod engine;
pub mod generator;
pub mod port;
pub mod wasm_plugin;

pub use disk_cache::DiskCache;
pub use engine::{CoreError, ExecutionOutput, ExecutionStats, DaEngine, PluginRegistry};
pub use generator::{CancelToken, ExecutionContext, Generator, ProgressReporter};
pub use port::{PortData, PortMap};
pub use wasm_plugin::{WasmPluginGenerator, discover_wasm_plugins};
