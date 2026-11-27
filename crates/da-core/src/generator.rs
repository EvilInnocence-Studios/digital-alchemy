use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use da_schema::{GeneratorManifest, ParamValue};
use da_stdlib::SeedStream;

use crate::engine::CoreError;
use crate::port::PortMap;

/// Cooperative cancellation handle shared across a graph execution.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

pub type ProgressReporter = Arc<dyn Fn(f32, &str) + Send + Sync>;

/// Per-node execution context passed to every generator invocation.
pub struct ExecutionContext {
    pub node_id: String,
    pub seed: SeedStream,
    pub lod: u8,
    pub cancel: CancelToken,
    pub progress: Option<ProgressReporter>,
}

impl ExecutionContext {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn report_progress(&self, fraction: f32, stage: &str) {
        if let Some(cb) = &self.progress {
            cb(fraction.clamp(0.0, 1.0), stage);
        }
    }
}

/// Core pure execution contract implemented by built-in, native dynamic, and WASM generators.
pub trait Generator: Send + Sync {
    fn manifest(&self) -> GeneratorManifest;

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError>;
}
