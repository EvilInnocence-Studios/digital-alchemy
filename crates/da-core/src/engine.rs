use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use lru::LruCache;
use da_ir::{SceneIr, SubdivisionAlgorithmData, SubdivisionAlgorithmSpec};
use da_schema::{
    EdgeSource, GeneratorManifest, GraphDocument, GraphNode, ParamType, ParamValue, PortType,
    Severity, ValidationDiagnostic, validate_graph,
};
use da_stdlib::SeedStream;
use rayon::prelude::*;
use thiserror::Error;

use crate::builtin::builtin_generators;
use crate::disk_cache::DiskCache;
use crate::generator::{CancelToken, ExecutionContext, Generator, ProgressReporter};
use crate::port::{PortData, PortMap};

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Graph validation failed with {0} error(s)")]
    ValidationFailed(usize, Vec<ValidationDiagnostic>),
    #[error("Generator '{0}' is not registered")]
    UnknownGenerator(String),
    #[error("Plugin load error for '{path}': {message}")]
    PluginLoad { path: String, message: String },
    #[error("Node '{node_id}' execution failed: {message}")]
    NodeFailed { node_id: String, message: String },
    #[error("Execution was cancelled")]
    Cancelled,
}

/// Registry of available generators (built-in, native dynamic, or WASM components).
#[derive(Default)]
pub struct PluginRegistry {
    generators: BTreeMap<String, Arc<dyn Generator>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_builtins() -> Self {
        let mut reg = Self::new();
        for g in builtin_generators() {
            reg.register(g);
        }
        reg
    }

    pub fn register(&mut self, generator: Arc<dyn Generator>) {
        let id = generator.manifest().id;
        self.generators.insert(id, generator);
    }

    /// Loads and registers a single `.wasm` generator plugin file.
    pub fn load_wasm_file(&mut self, path: &std::path::Path) -> Result<String, CoreError> {
        let plugin = crate::wasm_plugin::WasmPluginGenerator::from_file(path)?;
        let id = plugin.manifest().id.clone();
        self.register(Arc::new(plugin));
        Ok(id)
    }

    /// Discovers and loads all `.wasm` / `*.dapkg/plugin.wasm` plugins from `dir`.
    pub fn load_plugin_dir(&mut self, dir: &std::path::Path) -> Result<usize, CoreError> {
        let plugins = crate::wasm_plugin::discover_wasm_plugins(dir)?;
        let count = plugins.len();
        for p in plugins {
            self.register(p);
        }
        Ok(count)
    }

    pub fn get(&self, id: &str) -> Option<&Arc<dyn Generator>> {
        self.generators.get(id)
    }

    pub fn manifests(&self) -> BTreeMap<String, GeneratorManifest> {
        self.generators
            .iter()
            .map(|(k, g)| (k.clone(), g.manifest()))
            .collect()
    }
}

/// Telemetry returned with each DAG run (used for profiling and cache verification).
#[derive(Debug, Clone, Default)]
pub struct ExecutionStats {
    pub nodes_executed: usize,
    pub cache_hits: usize,
    pub l2_cache_hits: usize,
    pub cache_misses: usize,
    pub node_timings_ms: BTreeMap<String, f64>,
    pub cached_nodes: Vec<String>,
}

/// Full output of a graph execution.
#[derive(Debug, Clone)]
pub struct ExecutionOutput {
    pub scene: SceneIr,
    pub node_outputs: BTreeMap<String, PortMap>,
    pub stats: ExecutionStats,
}

/// Core DAG execution engine with Rayon level-parallelism and content-addressed L1/L2 cache.
pub struct DaEngine {
    registry: PluginRegistry,
    cache: Mutex<LruCache<[u8; 32], PortMap>>,
    disk_cache: Option<DiskCache>,
}

impl DaEngine {
    pub fn new(registry: PluginRegistry, cache_capacity: usize) -> Self {
        let cap = NonZeroUsize::new(cache_capacity.max(1)).unwrap();
        Self {
            registry,
            cache: Mutex::new(LruCache::new(cap)),
            disk_cache: None,
        }
    }

    pub fn with_builtins() -> Self {
        Self::new(PluginRegistry::with_builtins(), 256)
    }

    /// Attaches a persistent L2 content-addressed disk cache directory to this engine.
    pub fn enable_disk_cache(&mut self, dir: impl Into<std::path::PathBuf>) -> std::io::Result<()> {
        self.disk_cache = Some(DiskCache::new(dir)?);
        Ok(())
    }

    pub fn registry(&self) -> &PluginRegistry {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut PluginRegistry {
        &mut self.registry
    }

    pub fn clear_cache(&self) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.clear();
        }
    }

    pub fn validate(&self, graph: &GraphDocument) -> Vec<ValidationDiagnostic> {
        let manifests = self.registry.manifests();
        validate_graph(graph, &manifests)
    }

    pub fn execute_graph(
        &self,
        graph: &GraphDocument,
        host_inputs: &BTreeMap<String, PortData>,
        lod: u8,
        cancel: CancelToken,
        progress: Option<ProgressReporter>,
    ) -> Result<ExecutionOutput, CoreError> {
        // 1. Validate against registered manifests.
        let manifests = self.registry.manifests();
        let diags = validate_graph(graph, &manifests);
        let errors: Vec<ValidationDiagnostic> = diags
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        if !errors.is_empty() {
            return Err(CoreError::ValidationFailed(errors.len(), errors));
        }

        // 2. Build topological execution levels for enabled nodes.
        let enabled_nodes: BTreeMap<&str, &GraphNode> = graph
            .nodes
            .iter()
            .filter(|n| n.enabled)
            .map(|n| (n.id.as_str(), n))
            .collect();

        let levels = compute_topological_levels(&enabled_nodes, graph);
        let total_nodes: usize = levels.iter().map(Vec::len).sum();

        let mut node_outputs: BTreeMap<String, PortMap> = BTreeMap::new();
        let mut stats = ExecutionStats::default();
        let mut completed_count = 0usize;

        // 3. Execute level-by-level (parallel within each topological level).
        for level in levels {
            if cancel.is_cancelled() {
                return Err(CoreError::Cancelled);
            }

            // Prepare inputs & cache keys for every node in this level.
            struct PreparedNode<'a> {
                node: &'a GraphNode,
                generator: Arc<dyn Generator>,
                params: BTreeMap<String, ParamValue>,
                inputs: PortMap,
                seed: SeedStream,
                cache_key: [u8; 32],
            }

            let mut prepared = Vec::with_capacity(level.len());
            for node_id in level {
                let node = enabled_nodes[node_id];
                let generator = self
                    .registry
                    .get(&node.generator)
                    .cloned()
                    .ok_or_else(|| CoreError::UnknownGenerator(node.generator.clone()))?;
                let manifest = &manifests[&node.generator];

                // Merge parameter defaults with node overrides.
                let mut resolved_params: BTreeMap<String, ParamValue> = manifest
                    .parameters
                    .iter()
                    .map(|p| (p.id.clone(), p.default.clone()))
                    .collect();
                for (k, v) in &node.params {
                    resolved_params.insert(k.clone(), v.clone());
                }

                // Gather incoming port payloads.
                let mut inputs = PortMap::new();
                for edge in &graph.edges {
                    if edge.to.node != node.id {
                        continue;
                    }
                    match &edge.from {
                        EdgeSource::NodePort(src) => {
                            if let Some(src_map) = node_outputs.get(&src.node) {
                                for payload in src_map.get_all(&src.port) {
                                    inputs.push(edge.to.port.clone(), payload.clone());
                                }
                            }
                        }
                        EdgeSource::HostBinding { host_binding } => {
                            if let Some(payload) = host_inputs.get(host_binding) {
                                inputs.push(edge.to.port.clone(), payload.clone());
                            }
                        }
                    }
                }

                // ComfyUI-style wired parameter injection: any edge connected to a parameter input
                // overrides `resolved_params[param.id]` seamlessly for both native and WASM plugins.
                for pspec in &manifest.parameters {
                    if let Some(wired) = inputs.get_single(&pspec.id)
                        && let Some(coerced) = coerce_port_to_param(wired, pspec.param_type)
                    {
                        resolved_params.insert(pspec.id.clone(), coerced);
                    }
                }

                // ComfyUI-style missing-input default synthesis: any explicit input port with a
                // `default_param` and no incoming edge synthesizes its typed `PortData` from the
                // node's inline default value.
                for ispec in &manifest.inputs {
                    if inputs.get_all(&ispec.name).is_empty()
                        && let Some(dp) = &ispec.default_param
                    {
                        let raw_val = node
                            .params
                            .get(&dp.id)
                            .or_else(|| node.params.get(&ispec.name))
                            .unwrap_or(&dp.default);
                        if let Some(synth) = synthesize_default_input(&ispec.port_type, raw_val) {
                            inputs.insert_single(ispec.name.clone(), synth);
                        }
                    }
                }

                // Hierarchical deterministic node seed.
                let seed = SeedStream::from_u64(graph.seed)
                    .derive_str(&node.id)
                    .derive_u64(node.seed_offset);

                let cache_key = compute_node_cache_key(
                    &manifest.id,
                    &manifest.version,
                    &resolved_params,
                    &inputs,
                    seed,
                    lod,
                );

                prepared.push(PreparedNode {
                    node,
                    generator,
                    params: resolved_params,
                    inputs,
                    seed,
                    cache_key,
                });
            }

            #[derive(Clone, Copy)]
            enum CacheStatus {
                Miss,
                L1Hit,
                L2Hit,
            }

            // Execute level in parallel with Rayon.
            let level_results: Result<Vec<(String, PortMap, CacheStatus, f64)>, CoreError> =
                prepared
                    .into_par_iter()
                    .map(|prep| {
                        if cancel.is_cancelled() {
                            return Err(CoreError::Cancelled);
                        }
                        let start = Instant::now();

                        // 1. Check L1 in-memory cache.
                        if let Ok(mut guard) = self.cache.lock()
                            && let Some(cached) = guard.get(&prep.cache_key)
                        {
                            return Ok((
                                prep.node.id.clone(),
                                cached.clone(),
                                CacheStatus::L1Hit,
                                start.elapsed().as_secs_f64() * 1000.0,
                            ));
                        }

                        // 2. Check L2 persistent disk cache.
                        if let Some(dc) = &self.disk_cache
                            && let Some(disk_hit) = dc.get(&prep.cache_key)
                        {
                            if let Ok(mut guard) = self.cache.lock() {
                                guard.put(prep.cache_key, disk_hit.clone());
                            }
                            return Ok((
                                prep.node.id.clone(),
                                disk_hit,
                                CacheStatus::L2Hit,
                                start.elapsed().as_secs_f64() * 1000.0,
                            ));
                        }

                        let ctx = ExecutionContext {
                            node_id: prep.node.id.clone(),
                            seed: prep.seed,
                            lod,
                            cancel: cancel.clone(),
                            progress: progress.clone(),
                        };

                        let out = prep
                            .generator
                            .generate(&prep.inputs, &prep.params, &ctx)
                            .map_err(|e| match e {
                                CoreError::Cancelled => CoreError::Cancelled,
                                other => CoreError::NodeFailed {
                                    node_id: prep.node.id.clone(),
                                    message: other.to_string(),
                                },
                            })?;

                        if let Ok(mut guard) = self.cache.lock() {
                            guard.put(prep.cache_key, out.clone());
                        }
                        if let Some(dc) = &self.disk_cache {
                            let _ = dc.put(&prep.cache_key, &out);
                        }

                        Ok((
                            prep.node.id.clone(),
                            out,
                            CacheStatus::Miss,
                            start.elapsed().as_secs_f64() * 1000.0,
                        ))
                    })
                    .collect();

            for (node_id, out, cache_status, elapsed_ms) in level_results? {
                stats.nodes_executed += 1;
                match cache_status {
                    CacheStatus::L1Hit => {
                        stats.cache_hits += 1;
                        stats.cached_nodes.push(node_id.clone());
                    }
                    CacheStatus::L2Hit => {
                        stats.cache_hits += 1;
                        stats.l2_cache_hits += 1;
                        stats.cached_nodes.push(node_id.clone());
                    }
                    CacheStatus::Miss => {
                        stats.cache_misses += 1;
                    }
                }
                stats.node_timings_ms.insert(node_id.clone(), elapsed_ms);
                node_outputs.insert(node_id.clone(), out);

                completed_count += 1;
                if let Some(cb) = &progress {
                    cb(
                        completed_count as f32 / total_nodes.max(1) as f32,
                        &format!("Completed {node_id}"),
                    );
                }
            }
        }

        // 4. Assemble final SceneIr from designated outputs (or all SceneIr leaf outputs).
        let mut final_scene = SceneIr::new();
        if !graph.outputs.is_empty() {
            for output in &graph.outputs {
                if let Some(port_map) = node_outputs.get(&output.node) {
                    for item in port_map.get_all(&output.port) {
                        if let PortData::SceneIr(scene) = item {
                            final_scene.merge(scene, output.layer.as_deref());
                        }
                    }
                }
            }
        } else {
            for (node_id, port_map) in &node_outputs {
                for (_, values) in port_map.iter() {
                    for v in values {
                        if let PortData::SceneIr(s) = v {
                            final_scene.merge(s, Some(node_id.as_str()));
                        }
                    }
                }
            }
        }
        final_scene.finalize();

        Ok(ExecutionOutput {
            scene: final_scene,
            node_outputs,
            stats,
        })
    }
}

fn compute_topological_levels<'a>(
    enabled_nodes: &BTreeMap<&'a str, &'a GraphNode>,
    graph: &'a GraphDocument,
) -> Vec<Vec<&'a str>> {
    let mut in_degree: BTreeMap<&str, usize> =
        enabled_nodes.keys().map(|&id| (id, 0usize)).collect();
    let mut dependents: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();

    for edge in &graph.edges {
        if let EdgeSource::NodePort(src) = &edge.from
            && enabled_nodes.contains_key(src.node.as_str())
            && enabled_nodes.contains_key(edge.to.node.as_str())
            && dependents
                .entry(src.node.as_str())
                .or_default()
                .insert(edge.to.node.as_str())
        {
            *in_degree.get_mut(edge.to.node.as_str()).unwrap() += 1;
        }
    }

    let mut current: VecDeque<&str> = in_degree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut levels = Vec::new();

    while !current.is_empty() {
        let mut level = Vec::with_capacity(current.len());
        let mut next = VecDeque::new();
        while let Some(u) = current.pop_front() {
            level.push(u);
            if let Some(deps) = dependents.get(u) {
                for &v in deps {
                    let deg = in_degree.get_mut(v).unwrap();
                    *deg -= 1;
                    if *deg == 0 {
                        next.push_back(v);
                    }
                }
            }
        }
        levels.push(level);
        current = next;
    }

    levels
}

fn compute_node_cache_key(
    plugin_id: &str,
    plugin_version: &str,
    params: &BTreeMap<String, ParamValue>,
    inputs: &PortMap,
    seed: SeedStream,
    lod: u8,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"da-node-v1:");
    hasher.update(plugin_id.as_bytes());
    hasher.update(b"@");
    hasher.update(plugin_version.as_bytes());
    hasher.update(&seed.as_u64().to_le_bytes());
    hasher.update(&[lod]);

    if let Ok(param_bytes) = serde_json::to_vec(params) {
        hasher.update(b":params:");
        hasher.update(&param_bytes);
    }
    hasher.update(b":inputs:");
    for (port_name, values) in inputs.iter() {
        hasher.update(port_name.as_bytes());
        hasher.update(&(values.len() as u32).to_le_bytes());
        for v in values {
            hasher.update(&v.content_hash());
        }
    }
    *hasher.finalize().as_bytes()
}

fn coerce_port_to_param(data: &PortData, expected: ParamType) -> Option<ParamValue> {
    match data {
        PortData::Param { value, .. } => match (expected, value) {
            (ParamType::Float, ParamValue::Int(i)) => Some(ParamValue::Float(*i as f64)),
            (ParamType::Int | ParamType::Seed, ParamValue::Float(f)) => {
                Some(ParamValue::Int(f.round() as i64))
            }
            _ => Some(value.clone()),
        },
        PortData::TagList(tags) => match expected {
            ParamType::String | ParamType::Enum | ParamType::MaterialRef => {
                Some(ParamValue::String(tags.join(", ")))
            }
            ParamType::AssetQuery => Some(ParamValue::AssetQuery(da_schema::AssetQueryValue {
                tags: (**tags).clone(),
                style: None,
            })),
            _ => None,
        },
        _ => None,
    }
}

fn synthesize_default_input(port_type: &PortType, value: &ParamValue) -> Option<PortData> {
    match port_type {
        PortType::Bool
        | PortType::Int
        | PortType::Float
        | PortType::String
        | PortType::Vec2
        | PortType::Vec3
        | PortType::ColorRgba => Some(PortData::param(value.clone())),
        PortType::TagList => {
            let tags: Vec<String> = match value {
                ParamValue::String(csv) => csv
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                ParamValue::AssetQuery(aq) => aq.tags.clone(),
                _ => Vec::new(),
            };
            Some(PortData::TagList(Arc::new(tags)))
        }
        PortType::SubdivisionAlgorithm => {
            let kind = value.as_str().unwrap_or("bsp");
            let spec = match kind {
                "grid" => SubdivisionAlgorithmSpec::Grid {
                    mode: "count".to_string(),
                    rows: 2,
                    cols: 2,
                    target_width: 36.0,
                    target_depth: 36.0,
                    jitter: 0.12,
                    merge_chance: 0.0,
                },
                "perimeter" => SubdivisionAlgorithmSpec::Perimeter {
                    lot_width_min: 22.0,
                    lot_width_max: 38.0,
                    lot_depth: 22.0,
                    emit_courtyard: true,
                    courtyard_inset: 2.0,
                },
                "voronoi" => SubdivisionAlgorithmSpec::Voronoi {
                    cell_count: 6,
                    lloyd_relaxation: 2,
                },
                _ => SubdivisionAlgorithmSpec::Bsp {
                    min_width: 22.0,
                    min_area: 500.0,
                    max_depth: 3,
                    split_ratio_min: 0.35,
                    split_ratio_max: 0.65,
                    prefer_longest_axis: true,
                },
            };
            Some(PortData::SubdivisionAlgorithm(Arc::new(
                SubdivisionAlgorithmData {
                    spec,
                    tags: vec![kind.to_string()],
                },
            )))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_schema::{GraphEdge, GraphOutput, NodePortRef};

    fn two_node_demo_graph(scatter_count: i64) -> GraphDocument {
        GraphDocument {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            graph_id: "demo_chain".to_string(),
            name: "Terrain + Scatter Demo".to_string(),
            description: None,
            seed: 42,
            exposed_parameters: vec![],
            host_bindings: Default::default(),
            nodes: vec![
                GraphNode {
                    id: "terrain".to_string(),
                    generator: "com.da.test.heightfield_demo".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::from([
                        ("size".to_string(), ParamValue::Float(24.0)),
                        ("resolution".to_string(), ParamValue::Int(17)),
                    ]),
                    ui: None,
                },
                GraphNode {
                    id: "crates".to_string(),
                    generator: "com.da.test.box_scatter".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 1,
                    params: BTreeMap::from([("count".to_string(), ParamValue::Int(scatter_count))]),
                    ui: None,
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".to_string(),
                from: EdgeSource::NodePort(NodePortRef {
                    node: "terrain".to_string(),
                    port: "heightfield".to_string(),
                }),
                to: NodePortRef {
                    node: "crates".to_string(),
                    port: "terrain".to_string(),
                },
                ui: None,
            }],
            outputs: vec![
                GraphOutput {
                    node: "terrain".to_string(),
                    port: "scene".to_string(),
                    layer: Some("terrain".to_string()),
                },
                GraphOutput {
                    node: "crates".to_string(),
                    port: "scene".to_string(),
                    layer: Some("props".to_string()),
                },
            ],
            groups: vec![],
            metadata: BTreeMap::new(),
        }
    }

    #[test]
    fn deterministic_execution_and_partial_l1_cache_hit() {
        let engine = DaEngine::with_builtins();
        let host_inputs = BTreeMap::new();

        // Run 1: both nodes miss cache.
        let g1 = two_node_demo_graph(10);
        let res1 = engine
            .execute_graph(&g1, &host_inputs, 0, CancelToken::new(), None)
            .expect("Run 1 failed");
        assert_eq!(res1.stats.cache_misses, 2);
        assert_eq!(res1.stats.cache_hits, 0);

        // Run 2 (fresh engine, identical graph): must produce identical content_hash.
        let fresh_engine = DaEngine::with_builtins();
        let res_fresh = fresh_engine
            .execute_graph(&g1, &host_inputs, 0, CancelToken::new(), None)
            .expect("Fresh run failed");
        assert_eq!(res1.scene.content_hash, res_fresh.scene.content_hash);

        // Run 3 (modify downstream scatter count): upstream terrain MUST hit L1 cache!
        let g2 = two_node_demo_graph(20);
        let res2 = engine
            .execute_graph(&g2, &host_inputs, 0, CancelToken::new(), None)
            .expect("Run 3 failed");
        assert_eq!(res2.stats.cache_hits, 1);
        assert_eq!(res2.stats.cache_misses, 1);
        assert!(res2.stats.cached_nodes.contains(&"terrain".to_string()));
        assert_ne!(res1.scene.content_hash, res2.scene.content_hash);
    }

    #[test]
    fn persistent_l2_disk_cache_survives_fresh_engine_restart() {
        let cache_dir =
            std::env::temp_dir().join(format!("da_l2_cache_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache_dir);

        let g = two_node_demo_graph(12);
        let host_inputs = BTreeMap::new();

        // Engine 1 populates L2 disk cache.
        let mut eng1 = DaEngine::with_builtins();
        eng1.enable_disk_cache(&cache_dir).unwrap();
        let r1 = eng1
            .execute_graph(&g, &host_inputs, 0, CancelToken::new(), None)
            .unwrap();
        assert_eq!(r1.stats.cache_misses, 2);
        assert_eq!(r1.stats.l2_cache_hits, 0);

        // Fresh Engine 2 (empty L1) pointing at the same cache_dir MUST hit L2 for both nodes!
        let mut eng2 = DaEngine::with_builtins();
        eng2.enable_disk_cache(&cache_dir).unwrap();
        let r2 = eng2
            .execute_graph(&g, &host_inputs, 0, CancelToken::new(), None)
            .unwrap();
        assert_eq!(r2.stats.l2_cache_hits, 2);
        assert_eq!(r2.stats.cache_misses, 0);
        assert_eq!(r1.scene.content_hash, r2.scene.content_hash);

        let _ = std::fs::remove_dir_all(&cache_dir);
    }
}
