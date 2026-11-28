//! Local IPC HTTP/JSON Daemon (`da-daemon`) for Daz Script, Poser fallback,
//! and future visual node editors.
//!
//! Security model:
//! - Binds strictly to `127.0.0.1:<port>`
//! - Generates a per-session random bearer token written to a discovery JSON file
//! - Rejects any request without `Authorization: Bearer <token>`

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use da_core::{CancelToken, DaEngine, PortData, ProgressReporter};
use da_gen_building::BuildingGenerator;
use da_gen_landscape::LandscapeGenerator;
use da_gen_room::RoomGenerator;
use da_ir::{CurveSetData, GraphData, Polygon2DData, export_duf, export_glb, export_obj, export_usda};
use da_schema::{AssetCatalog, GraphDocument};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DaemonError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Core error: {0}")]
    Core(#[from] da_core::CoreError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryInfo {
    pub host: String,
    pub port: u16,
    pub pid: u32,
    pub token: String,
    pub staging_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostInputsPayload {
    #[serde(default)]
    pub asset_catalogs: BTreeMap<String, AssetCatalog>,
    #[serde(default)]
    pub polygons_2d: BTreeMap<String, Vec<[f32; 2]>>,
    #[serde(default)]
    pub curve_sets: BTreeMap<String, CurveSetData>,
    #[serde(default)]
    pub graphs: BTreeMap<String, GraphData>,
}

impl HostInputsPayload {
    pub fn into_port_map(self) -> BTreeMap<String, PortData> {
        let mut map = BTreeMap::new();
        for (k, v) in self.asset_catalogs {
            map.insert(k, PortData::AssetCatalog(Arc::new(v)));
        }
        for (k, v) in self.polygons_2d {
            map.insert(k, PortData::Polygon2D(Arc::new(Polygon2DData::from(v))));
        }
        for (k, v) in self.curve_sets {
            map.insert(k, PortData::CurveSet(Arc::new(v)));
        }
        for (k, v) in self.graphs {
            map.insert(k, PortData::Graph(Arc::new(v)));
        }
        map
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSubmitRequest {
    pub graph: GraphDocument,
    #[serde(default)]
    pub host_inputs: HostInputsPayload,
    #[serde(default)]
    pub lod: u8,
    /// Output format: `"duf"`, `"glb"`, `"obj"`, or `"ir_json"`.
    #[serde(default = "default_export_format")]
    pub export_format: String,
    /// Optional explicit output file path (otherwise written inside `staging_dir`).
    #[serde(default)]
    pub out_path: Option<String>,
}

fn default_export_format() -> String {
    "duf".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub job_id: String,
    pub status: String,
    pub progress: f32,
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nodes_executed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_hits: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub l2_cache_hits: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Runs a single job synchronously to disk (used by both `da-daemon` worker threads
/// and the `da-cli run-job` `DzProcess` fallback for Daz Studio).
pub fn execute_job_sync(
    engine: &DaEngine,
    req: JobSubmitRequest,
    staging_dir: &Path,
    job_id: &str,
    cancel: CancelToken,
    progress: Option<ProgressReporter>,
) -> JobRecord {
    let host_inputs = req.host_inputs.into_port_map();
    let res = engine.execute_graph(&req.graph, &host_inputs, req.lod, cancel, progress);

    match res {
        Ok(output) => {
            if let Err(e) = fs::create_dir_all(staging_dir) {
                return JobRecord {
                    job_id: job_id.to_string(),
                    status: "failed".to_string(),
                    progress: 1.0,
                    stage: "error".to_string(),
                    output_path: None,
                    content_hash: None,
                    nodes_executed: None,
                    cache_hits: None,
                    l2_cache_hits: None,
                    error: Some(format!("Failed creating staging dir: {e}")),
                };
            }

            let fmt = req.export_format.to_ascii_lowercase();
            let ext = match fmt.as_str() {
                "duf" => "duf",
                "glb" => "glb",
                "obj" => "obj",
                "usda" | "usd" => "usda",
                "ir_json" | "json" => "json",
                other => {
                    return JobRecord {
                        job_id: job_id.to_string(),
                        status: "failed".to_string(),
                        progress: 1.0,
                        stage: "error".to_string(),
                        output_path: None,
                        content_hash: None,
                        nodes_executed: None,
                        cache_hits: None,
                        l2_cache_hits: None,
                        error: Some(format!("Unsupported export_format '{other}'")),
                    };
                }
            };

            let target = match req.out_path {
                Some(p) if !p.trim().is_empty() => PathBuf::from(p),
                _ => staging_dir.join(format!("{}_{}.{}", req.graph.graph_id, job_id, ext)),
            };
            if let Some(parent) = target.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }

            let write_res = match ext {
                "duf" => export_duf(&output.scene, &req.graph.graph_id)
                    .map_err(|e| e.to_string())
                    .and_then(|s| fs::write(&target, s).map_err(|e| e.to_string())),
                "glb" => export_glb(&output.scene)
                    .map_err(|e| e.to_string())
                    .and_then(|b| fs::write(&target, b).map_err(|e| e.to_string())),
                "obj" => export_obj(&output.scene)
                    .map_err(|e| e.to_string())
                    .and_then(|s| fs::write(&target, s).map_err(|e| e.to_string())),
                "usda" => export_usda(&output.scene, &req.graph.graph_id)
                    .map_err(|e| e.to_string())
                    .and_then(|s| fs::write(&target, s).map_err(|e| e.to_string())),
                _ => serde_json::to_string_pretty(&output.scene)
                    .map_err(|e| e.to_string())
                    .and_then(|s| fs::write(&target, s).map_err(|e| e.to_string())),
            };

            match write_res {
                Ok(()) => JobRecord {
                    job_id: job_id.to_string(),
                    status: "completed".to_string(),
                    progress: 1.0,
                    stage: "completed".to_string(),
                    output_path: Some(target.to_string_lossy().to_string()),
                    content_hash: Some(output.scene.content_hash_hex()),
                    nodes_executed: Some(output.stats.nodes_executed),
                    cache_hits: Some(output.stats.cache_hits),
                    l2_cache_hits: Some(output.stats.l2_cache_hits),
                    error: None,
                },
                Err(msg) => JobRecord {
                    job_id: job_id.to_string(),
                    status: "failed".to_string(),
                    progress: 1.0,
                    stage: "error".to_string(),
                    output_path: None,
                    content_hash: None,
                    nodes_executed: None,
                    cache_hits: None,
                    l2_cache_hits: None,
                    error: Some(msg),
                },
            }
        }
        Err(da_core::CoreError::Cancelled) => JobRecord {
            job_id: job_id.to_string(),
            status: "cancelled".to_string(),
            progress: 1.0,
            stage: "cancelled".to_string(),
            output_path: None,
            content_hash: None,
            nodes_executed: None,
            cache_hits: None,
            l2_cache_hits: None,
            error: None,
        },
        Err(e) => JobRecord {
            job_id: job_id.to_string(),
            status: "failed".to_string(),
            progress: 1.0,
            stage: "error".to_string(),
            output_path: None,
            content_hash: None,
            nodes_executed: None,
            cache_hits: None,
            l2_cache_hits: None,
            error: Some(e.to_string()),
        },
    }
}

/// Builds a `DaEngine` populated with built-ins, first-party generators, and optional WASM dir.
pub fn build_default_engine(plugin_dir: Option<&Path>) -> Result<DaEngine, DaemonError> {
    let mut engine = DaEngine::with_builtins();
    engine.registry_mut().register(Arc::new(LandscapeGenerator));
    engine.registry_mut().register(Arc::new(BuildingGenerator));
    engine.registry_mut().register(Arc::new(RoomGenerator));
    for g in da_gen_util::utility_generators() {
        engine.registry_mut().register(g);
    }
    if let Some(dir) = plugin_dir {
        engine.registry_mut().load_plugin_dir(dir)?;
    }
    Ok(engine)
}

struct SharedState {
    engine: Arc<DaEngine>,
    token: String,
    staging_dir: PathBuf,
    started_at: Instant,
    shutdown: AtomicBool,
    next_job_seq: AtomicU64,
    jobs: Mutex<BTreeMap<String, JobRecord>>,
    cancels: Mutex<BTreeMap<String, CancelToken>>,
}

/// Running local IPC daemon handle.
pub struct DaDaemonServer {
    addr: SocketAddr,
    discovery: DiscoveryInfo,
    discovery_file: Option<PathBuf>,
    state: Arc<SharedState>,
    join_handle: Option<thread::JoinHandle<()>>,
}

impl DaDaemonServer {
    /// Starts the local HTTP/JSON daemon bound strictly to `127.0.0.1:<port>` (pass `0` for ephemeral).
    pub fn start(
        port: u16,
        plugin_dir: Option<&Path>,
        staging_dir: PathBuf,
        discovery_file: Option<PathBuf>,
    ) -> Result<Self, DaemonError> {
        let engine = build_default_engine(plugin_dir)?;
        Self::start_with_engine(engine, port, staging_dir, discovery_file)
    }

    /// Starts the daemon using a pre-initialized `DaEngine` (avoids duplicate WASM compilation).
    pub fn start_with_engine(
        engine: DaEngine,
        port: u16,
        staging_dir: PathBuf,
        discovery_file: Option<PathBuf>,
    ) -> Result<Self, DaemonError> {
        fs::create_dir_all(&staging_dir)?;
        let engine = Arc::new(engine);
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;

        let token = generate_session_token();
        let discovery = DiscoveryInfo {
            host: "127.0.0.1".to_string(),
            port: addr.port(),
            pid: std::process::id(),
            token: token.clone(),
            staging_dir: staging_dir.to_string_lossy().to_string(),
        };

        if let Some(df) = &discovery_file {
            if let Some(parent) = df.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(df, serde_json::to_string_pretty(&discovery)?)?;
        }

        let state = Arc::new(SharedState {
            engine,
            token,
            staging_dir,
            started_at: Instant::now(),
            shutdown: AtomicBool::new(false),
            next_job_seq: AtomicU64::new(1),
            jobs: Mutex::new(BTreeMap::new()),
            cancels: Mutex::new(BTreeMap::new()),
        });

        let accept_state = state.clone();
        let join_handle = thread::spawn(move || {
            while !accept_state.shutdown.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _peer)) => {
                        let st = accept_state.clone();
                        thread::spawn(move || {
                            let _ = handle_connection(stream, &st);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(std::time::Duration::from_millis(15));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            addr,
            discovery,
            discovery_file,
            state,
            join_handle: Some(join_handle),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn discovery(&self) -> &DiscoveryInfo {
        &self.discovery
    }

    pub fn is_running(&self) -> bool {
        !self.state.shutdown.load(Ordering::Relaxed)
    }

    pub fn stop(&mut self) {
        self.state.shutdown.store(true, Ordering::SeqCst);
        if let Some(jh) = self.join_handle.take() {
            let _ = jh.join();
        }
        if let Some(df) = &self.discovery_file {
            let _ = fs::remove_file(df);
        }
    }
}

impl Drop for DaDaemonServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn generate_session_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"da-daemon-session:");
    hasher.update(&std::process::id().to_le_bytes());
    hasher.update(&nanos.to_le_bytes());
    hasher.finalize().to_hex().to_string()
}

fn handle_connection(mut stream: TcpStream, state: &Arc<SharedState>) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_json_response(&mut stream, 400, "Bad Request", &json!({"error": "Malformed HTTP request"}));
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or(parts[1]);

    // Read headers.
    let mut content_length: usize = 0;
    let mut auth_header: Option<String> = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if kl == "content-length" {
                content_length = val.parse().unwrap_or(0);
            } else if kl == "authorization" {
                auth_header = Some(val.to_string());
            }
        }
    }

    // Read body (cap at 64 MiB for safety).
    let mut body = vec![0u8; content_length.min(64 * 1024 * 1024)];
    if !body.is_empty() {
        reader.read_exact(&mut body)?;
    }

    // Serve the local Visual Node Editor HTML at GET / (injecting the localhost session token).
    if method == "GET" && (path == "/" || path == "/index.html") {
        let editor_html = load_editor_html(&state.token);
        return write_raw_response(
            &mut stream,
            200,
            "OK",
            "text/html; charset=utf-8",
            editor_html.as_bytes(),
        );
    }

    // Serve Vite-built static JS/CSS/font/icon assets from editor/dist/assets/ (strictly sandboxed).
    if method == "GET"
        && let Some(rel) = path.strip_prefix("/assets/")
    {
        if let Some((mime, bytes)) = load_editor_asset(rel) {
            return write_raw_response(&mut stream, 200, "OK", mime, &bytes);
        }
        return write_json_response(&mut stream, 404, "Not Found", &json!({"error": "Asset not found"}));
    }

    // Enforce Bearer token auth on all API endpoints.
    let expected = format!("Bearer {}", state.token);
    if auth_header.as_deref() != Some(expected.as_str()) {
        return write_json_response(
            &mut stream,
            401,
            "Unauthorized",
            &json!({"error": "Missing or invalid Bearer token"}),
        );
    }

    match (method, path) {
        ("GET", "/v1/health") => {
            let active_jobs = state
                .jobs
                .lock()
                .map(|m| m.values().filter(|j| j.status == "running" || j.status == "queued").count())
                .unwrap_or(0);
            let plugin_count = state.engine.registry().manifests().len();
            write_json_response(
                &mut stream,
                200,
                "OK",
                &json!({
                    "status": "ok",
                    "abi_version": 1,
                    "uptime_secs": state.started_at.elapsed().as_secs_f64(),
                    "plugin_count": plugin_count,
                    "active_jobs": active_jobs
                }),
            )
        }

        ("GET", "/v1/plugins") => {
            let manifests = state.engine.registry().manifests();
            write_json_response(&mut stream, 200, "OK", &json!(manifests))
        }

        ("GET", "/v1/examples") => {
            let examples = load_example_graphs();
            write_json_response(&mut stream, 200, "OK", &json!(examples))
        }

        ("POST", "/v1/graphs/validate") => match serde_json::from_slice::<GraphDocument>(&body) {
            Ok(graph) => {
                let diags = state.engine.validate(&graph);
                write_json_response(&mut stream, 200, "OK", &json!({ "diagnostics": diags }))
            }
            Err(e) => write_json_response(
                &mut stream,
                400,
                "Bad Request",
                &json!({ "error": format!("Invalid graph JSON: {e}") }),
            ),
        },

        ("POST", "/v1/jobs") => match serde_json::from_slice::<JobSubmitRequest>(&body) {
            Ok(req) => {
                let seq = state.next_job_seq.fetch_add(1, Ordering::Relaxed);
                let job_id = format!("job_{seq}");
                let cancel = CancelToken::new();
                let initial = JobRecord {
                    job_id: job_id.clone(),
                    status: "running".to_string(),
                    progress: 0.0,
                    stage: "queued".to_string(),
                    output_path: None,
                    content_hash: None,
                    nodes_executed: None,
                    cache_hits: None,
                    l2_cache_hits: None,
                    error: None,
                };
                if let Ok(mut jobs) = state.jobs.lock() {
                    jobs.insert(job_id.clone(), initial.clone());
                }
                if let Ok(mut cancels) = state.cancels.lock() {
                    cancels.insert(job_id.clone(), cancel.clone());
                }

                let worker_state = state.clone();
                let worker_job_id = job_id.clone();
                thread::spawn(move || {
                    let progress_state = worker_state.clone();
                    let progress_job_id = worker_job_id.clone();
                    let reporter: ProgressReporter = Arc::new(move |frac: f32, stage: &str| {
                        if let Ok(mut jobs) = progress_state.jobs.lock()
                            && let Some(rec) = jobs.get_mut(&progress_job_id)
                        {
                            rec.progress = frac;
                            rec.stage = stage.to_string();
                        }
                    });
                    let final_record = execute_job_sync(
                        &worker_state.engine,
                        req,
                        &worker_state.staging_dir,
                        &worker_job_id,
                        cancel,
                        Some(reporter),
                    );
                    if let Ok(mut jobs) = worker_state.jobs.lock() {
                        jobs.insert(worker_job_id.clone(), final_record);
                    }
                    if let Ok(mut cancels) = worker_state.cancels.lock() {
                        cancels.remove(&worker_job_id);
                    }
                });

                write_json_response(&mut stream, 202, "Accepted", &json!(initial))
            }
            Err(e) => write_json_response(
                &mut stream,
                400,
                "Bad Request",
                &json!({ "error": format!("Invalid job payload: {e}") }),
            ),
        },

        ("GET", p) if p.starts_with("/v1/jobs/") && p.ends_with("/artifact") => {
            let job_id = &p["/v1/jobs/".len()..(p.len() - "/artifact".len())];
            let out_path = state
                .jobs
                .lock()
                .ok()
                .and_then(|m| m.get(job_id).and_then(|j| j.output_path.clone()));
            match out_path.and_then(|fp| fs::read(&fp).ok().map(|b| (fp, b))) {
                Some((fp, bytes)) => {
                    let mime = if fp.ends_with(".glb") {
                        "model/gltf-binary"
                    } else if fp.ends_with(".duf") || fp.ends_with(".json") {
                        "application/json; charset=utf-8"
                    } else {
                        "text/plain; charset=utf-8"
                    };
                    write_raw_response(&mut stream, 200, "OK", mime, &bytes)
                }
                None => write_json_response(
                    &mut stream,
                    404,
                    "Not Found",
                    &json!({ "error": format!("Artifact not available for job '{job_id}'") }),
                ),
            }
        }

        ("GET", p) if p.starts_with("/v1/jobs/") => {
            let job_id = &p["/v1/jobs/".len()..];
            let rec = state.jobs.lock().ok().and_then(|m| m.get(job_id).cloned());
            match rec {
                Some(r) => write_json_response(&mut stream, 200, "OK", &json!(r)),
                None => write_json_response(
                    &mut stream,
                    404,
                    "Not Found",
                    &json!({ "error": format!("Unknown job '{job_id}'") }),
                ),
            }
        }

        ("DELETE", p) if p.starts_with("/v1/jobs/") => {
            let job_id = &p["/v1/jobs/".len()..];
            if let Ok(cancels) = state.cancels.lock()
                && let Some(tok) = cancels.get(job_id)
            {
                tok.cancel();
            }
            write_json_response(
                &mut stream,
                200,
                "OK",
                &json!({ "job_id": job_id, "cancelled": true }),
            )
        }

        ("POST", "/v1/shutdown") => {
            state.shutdown.store(true, Ordering::SeqCst);
            write_json_response(&mut stream, 200, "OK", &json!({ "shutting_down": true }))
        }

        _ => write_json_response(
            &mut stream,
            404,
            "Not Found",
            &json!({ "error": format!("No route for {method} {path}") }),
        ),
    }
}

fn write_json_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    payload: &Value,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    write_raw_response(
        stream,
        status_code,
        reason,
        "application/json; charset=utf-8",
        &body,
    )
}

fn write_raw_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn load_editor_html(token: &str) -> String {
    let candidates = [
        PathBuf::from("editor/dist/index.html"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../editor/dist/index.html"),
        PathBuf::from("editor/index.html"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../editor/index.html"),
    ];
    for p in candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            return raw.replace("__DA_DAEMON_TOKEN__", token);
        }
    }
    "<!doctype html><html><body><h1>DA Daemon Running</h1><p>editor/dist/index.html not found.</p></body></html>"
        .to_string()
}

fn load_editor_asset(rel_path: &str) -> Option<(&'static str, Vec<u8>)> {
    // Reject empty paths, path traversal, or subdirectories outside assets/.
    if rel_path.is_empty()
        || rel_path.contains("..")
        || rel_path.contains('/')
        || rel_path.contains('\\')
    {
        return None;
    }
    let asset_dirs = [
        PathBuf::from("editor/dist/assets"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../editor/dist/assets"),
    ];
    for dir in asset_dirs {
        let candidate = dir.join(rel_path);
        if candidate.is_file()
            && let Ok(bytes) = fs::read(&candidate)
        {
            let mime = match candidate.extension().and_then(|e| e.to_str()) {
                Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("woff2") => "font/woff2",
                Some("wasm") => "application/wasm",
                Some("map") | Some("json") => "application/json; charset=utf-8",
                _ => "application/octet-stream",
            };
            return Some((mime, bytes));
        }
    }
    None
}

fn load_example_graphs() -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let dirs = [
        PathBuf::from("examples"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples"),
    ];
    for dir in dirs {
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json")
                    && let Ok(text) = fs::read_to_string(&p)
                    && let Ok(val) = serde_json::from_str::<Value>(&text)
                    && let Some(stem) = p.file_name().and_then(|s| s.to_str())
                {
                    out.insert(stem.to_string(), val);
                }
            }
            if !out.is_empty() {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_request(
        addr: SocketAddr,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<&str>,
    ) -> (u16, Value) {
        let mut stream = TcpStream::connect(addr).unwrap();
        let body_bytes = body.unwrap_or("").as_bytes();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n",
            body_bytes.len()
        );
        if let Some(tok) = token {
            req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        stream.write_all(body_bytes).unwrap();
        stream.flush().unwrap();

        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        let (head, body_part) = resp.split_once("\r\n\r\n").unwrap();
        let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let parsed: Value = serde_json::from_str(body_part).unwrap();
        (status, parsed)
    }

    #[test]
    fn daemon_enforces_auth_and_runs_duf_job() {
        let staging = std::env::temp_dir().join(format!("da_daemon_test_{}", std::process::id()));
        let mut server = DaDaemonServer::start(0, None, staging.clone(), None).unwrap();
        let addr = server.addr();
        let token = server.discovery().token.clone();

        // 1. Unauthorized request must fail with 401.
        let (code, _) = http_request(addr, "GET", "/v1/health", None, None);
        assert_eq!(code, 401);

        // 2. Authorized health & plugins check.
        let (code, health) = http_request(addr, "GET", "/v1/health", Some(&token), None);
        assert_eq!(code, 200);
        assert_eq!(health["status"], "ok");

        let (code, plugins) = http_request(addr, "GET", "/v1/plugins", Some(&token), None);
        assert_eq!(code, 200);
        assert!(plugins.get("com.da.building.modular").is_some());

        // 3. Submit a .duf generation job and poll until complete.
        let job_body = r#"{
            "export_format": "duf",
            "graph": {
                "schema_version": "1.0.0",
                "graph_id": "daemon_duf_test",
                "name": "Daemon DUF Test",
                "seed": 11,
                "nodes": [{
                    "id": "b1",
                    "generator": "com.da.building.modular",
                    "version_req": "^0.1",
                    "params": { "floors": 2, "roof_style": "hip" }
                }],
                "edges": [],
                "outputs": [{ "node": "b1", "port": "scene", "layer": "buildings" }]
            }
        }"#;
        let (code, submit) = http_request(addr, "POST", "/v1/jobs", Some(&token), Some(job_body));
        assert_eq!(code, 202);
        let job_id = submit["job_id"].as_str().unwrap().to_string();

        let mut final_job = Value::Null;
        for _ in 0..100 {
            let (c, j) = http_request(addr, "GET", &format!("/v1/jobs/{job_id}"), Some(&token), None);
            assert_eq!(c, 200);
            if j["status"] == "completed" || j["status"] == "failed" {
                final_job = j;
                break;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(final_job["status"], "completed", "Job failed: {final_job}");
        let duf_path = final_job["output_path"].as_str().unwrap();
        let duf_text = fs::read_to_string(duf_path).unwrap();
        let duf_json: Value = serde_json::from_str(&duf_text).unwrap();
        assert_eq!(duf_json["file_version"], "0.6.0.0");

        server.stop();
        let _ = fs::remove_dir_all(&staging);
    }
}
