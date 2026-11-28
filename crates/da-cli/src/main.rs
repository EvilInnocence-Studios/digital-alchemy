use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use da_core::{CancelToken, DaEngine};
use da_daemon::{JobSubmitRequest, DaDaemonServer, execute_job_sync};
use da_gen_building::BuildingGenerator;
use da_gen_landscape::LandscapeGenerator;
use da_gen_room::RoomGenerator;
use da_ir::{export_duf, export_glb, export_obj, export_usda};
use da_schema::{
    GraphDocument, Severity, asset_catalog_json_schema, graph_json_schema, manifest_json_schema,
};

#[derive(Parser)]
#[command(
    name = "da",
    version,
    about = "Digital Alchemy — Procedural 3D Content Generation Framework CLI"
)]
struct Cli {
    /// Optional directory containing `.wasm` or `*.dapkg/plugin.wasm` generator plugins.
    #[arg(long, global = true)]
    plugin_dir: Option<PathBuf>,

    /// Optional persistent L2 disk cache directory for cross-session node caching.
    #[arg(long, global = true)]
    cache_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Validate a *.dagraph.json file against registered generator manifests.
    Validate {
        /// Path to the graph JSON file.
        graph: PathBuf,
    },
    /// Execute a *.dagraph.json file and export Scene IR (.glb, .obj, or .ir.json).
    Run {
        /// Path to the graph JSON file.
        graph: PathBuf,
        /// Output file path (.glb, .obj, or .json).
        #[arg(short, long)]
        out: PathBuf,
        /// Optional seed override.
        #[arg(long)]
        seed: Option<u64>,
        /// Level of detail (0 = highest).
        #[arg(long, default_value_t = 0)]
        lod: u8,
    },
    /// Inspect a graph's structure, exposed parameters, and outputs.
    Inspect {
        /// Path to the graph JSON file.
        graph: PathBuf,
    },
    /// List registered generator plugins and their ports/parameters.
    Plugins {
        /// Emit full manifests as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Export v1 JSON Schemas (graph, manifest, asset-catalog) to a directory.
    ExportSchemas {
        /// Output directory (e.g., ./schemas).
        #[arg(short, long, default_value = "schemas")]
        out_dir: PathBuf,
    },
    /// Scaffold a new Rust WASM generator plugin crate.
    InitPlugin {
        /// Crate/plugin directory name (e.g., my-prop-gen).
        name: String,
        /// Target parent directory (defaults to ./plugins).
        #[arg(short, long, default_value = "plugins")]
        out_dir: PathBuf,
    },
    /// Execute a JSON JobSubmitRequest file synchronously (Daz Script DzProcess fallback).
    RunJob {
        /// Input JobSubmitRequest JSON file.
        #[arg(long)]
        job_file: PathBuf,
        /// Output JobRecord JSON response file.
        #[arg(long)]
        out_file: PathBuf,
        /// Staging directory for generated artifacts when out_path is omitted.
        #[arg(long, default_value = "target/da-staging")]
        staging_dir: PathBuf,
    },
    /// Start the local authenticated HTTP/JSON IPC daemon (127.0.0.1).
    Daemon {
        /// Port to bind on 127.0.0.1 (0 = ephemeral port).
        #[arg(long, default_value_t = 8765)]
        port: u16,
        /// Staging directory for exported .duf/.glb/.obj artifacts.
        #[arg(long, default_value = "target/da-staging")]
        staging_dir: PathBuf,
        /// Path to write daemon discovery JSON (host, port, pid, token).
        #[arg(long)]
        discovery_file: Option<PathBuf>,
        /// Automatically open the Visual Node Editor in the default web browser.
        #[arg(long, default_value_t = false)]
        open: bool,
    },
}

fn load_graph(path: &Path) -> Result<GraphDocument> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("Failed to read graph file '{}'", path.display()))?;
    let graph: GraphDocument = serde_json::from_str(&text)
        .with_context(|| format!("Failed to parse GraphDocument JSON '{}'", path.display()))?;
    Ok(graph)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut engine = DaEngine::with_builtins();
    engine.registry_mut().register(Arc::new(LandscapeGenerator));
    engine.registry_mut().register(Arc::new(BuildingGenerator));
    engine.registry_mut().register(Arc::new(RoomGenerator));
    for g in da_gen_util::utility_generators() {
        engine.registry_mut().register(g);
    }
    let resolved_plugin_dir = cli.plugin_dir.clone().or_else(auto_discover_plugin_dir);
    if let Some(dir) = &resolved_plugin_dir {
        let count = engine
            .registry_mut()
            .load_plugin_dir(dir)
            .with_context(|| format!("Failed loading plugins from '{}'", dir.display()))?;
        if count > 0 {
            eprintln!("Loaded {count} WASM plugin(s) from {}", dir.display());
        }
    }
    if let Some(cdir) = &cli.cache_dir {
        engine
            .enable_disk_cache(cdir)
            .with_context(|| format!("Failed initializing L2 cache dir '{}'", cdir.display()))?;
    }

    match cli.command {
        Commands::Validate { graph: path } => {
            let graph = load_graph(&path)?;
            let diags = engine.validate(&graph);
            let mut error_count = 0usize;
            for d in &diags {
                let sev = match d.severity {
                    Severity::Error => {
                        error_count += 1;
                        "ERROR"
                    }
                    Severity::Warning => "WARN",
                };
                println!("[{sev}] {}: {}", d.code, d.message);
            }
            if error_count > 0 {
                bail!("Validation failed with {error_count} error(s)");
            }
            println!(
                "OK: '{}' ({} nodes, {} edges) is valid.",
                graph.name,
                graph.nodes.len(),
                graph.edges.len()
            );
        }

        Commands::Run {
            graph: path,
            out,
            seed,
            lod,
        } => {
            let mut graph = load_graph(&path)?;
            if let Some(s) = seed {
                graph.seed = s;
            }
            let result = engine
                .execute_graph(&graph, &BTreeMap::new(), lod, CancelToken::new(), None)
                .context("Graph execution failed")?;

            if let Some(parent) = out.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }

            let ext = out
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            match ext.as_str() {
                "glb" => {
                    let bytes = export_glb(&result.scene)?;
                    fs::write(&out, bytes)?;
                }
                "obj" => {
                    let obj_text = export_obj(&result.scene)?;
                    fs::write(&out, obj_text)?;
                }
                "duf" => {
                    let duf_text = export_duf(&result.scene, &graph.graph_id)?;
                    fs::write(&out, duf_text)?;
                }
                "usda" | "usd" => {
                    let usd_text = export_usda(&result.scene, &graph.graph_id)?;
                    fs::write(&out, usd_text)?;
                }
                "json" => {
                    let json_text = serde_json::to_string_pretty(&result.scene)?;
                    fs::write(&out, json_text)?;
                }
                other => {
                    bail!(
                        "Unsupported output format '.{other}'. Expected .glb, .obj, .duf, .usda, or .json"
                    );
                }
            }

            println!(
                "Generated '{}' -> {}\n  Nodes executed: {} (cache hits: {}, l2 hits: {}, misses: {})\n  Scene: {} nodes, {} meshes, {} instance batches, {} materials\n  Bounds: min={:?}, max={:?}\n  Content Hash: {}",
                graph.name,
                out.display(),
                result.stats.nodes_executed,
                result.stats.cache_hits,
                result.stats.l2_cache_hits,
                result.stats.cache_misses,
                result.scene.nodes.len(),
                result.scene.meshes.len(),
                result.scene.instance_batches.len(),
                result.scene.materials.len(),
                result.scene.bounds.min,
                result.scene.bounds.max,
                result.scene.content_hash_hex()
            );
        }

        Commands::Inspect { graph: path } => {
            let graph = load_graph(&path)?;
            println!("Graph: {} ({})", graph.name, graph.graph_id);
            println!("Schema: v{}, Seed: {}", graph.schema_version, graph.seed);
            println!("Nodes ({}):", graph.nodes.len());
            for n in &graph.nodes {
                println!(
                    "  - {} [{}] (enabled={}, params={})",
                    n.id,
                    n.generator,
                    n.enabled,
                    n.params.len()
                );
            }
            println!("Edges ({}):", graph.edges.len());
            for e in &graph.edges {
                println!("  - {}: {:?} -> {}.{}", e.id, e.from, e.to.node, e.to.port);
            }
            println!("Outputs ({}):", graph.outputs.len());
            for o in &graph.outputs {
                println!(
                    "  - {}.{} (layer={})",
                    o.node,
                    o.port,
                    o.layer.as_deref().unwrap_or("default")
                );
            }
        }

        Commands::Plugins { json } => {
            let manifests = engine.registry().manifests();
            if json {
                println!("{}", serde_json::to_string_pretty(&manifests)?);
            } else {
                println!("Registered generators ({}):", manifests.len());
                for m in manifests.values() {
                    println!("  - {} v{} [{}] — {}", m.id, m.version, m.category, m.name);
                }
            }
        }

        Commands::ExportSchemas { out_dir } => {
            fs::create_dir_all(&out_dir)?;
            let files = [
                ("graph.v1.schema.json", serde_json::to_string_pretty(&graph_json_schema())?),
                (
                    "manifest.v1.schema.json",
                    serde_json::to_string_pretty(&manifest_json_schema())?,
                ),
                (
                    "asset-catalog.v1.schema.json",
                    serde_json::to_string_pretty(&asset_catalog_json_schema())?,
                ),
            ];
            for (name, content) in files {
                let target = out_dir.join(name);
                fs::write(&target, content)?;
                println!("Wrote {}", target.display());
            }
        }

        Commands::InitPlugin { name, out_dir } => {
            let pkg_dir = out_dir.join(&name);
            let src_dir = pkg_dir.join("src");
            fs::create_dir_all(&src_dir)?;
            let cargo_toml = format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\nda-ir = {{ path = \"../../crates/da-ir\" }}\nda-plugin-sdk = {{ path = \"../../crates/da-plugin-sdk\" }}\nda-schema = {{ path = \"../../crates/da-schema\" }}\nda-stdlib = {{ path = \"../../crates/da-stdlib\" }}\n"
            );
            let lib_rs = format!(
                "use std::collections::BTreeMap;\nuse da_ir::SceneIr;\nuse da_plugin_sdk::{{PluginContext, WasmGenerator, WirePortData, export_wasm_generator}};\nuse da_schema::{{GeneratorManifest, OutputPortSpec, ParamValue, PortType, RuntimeKind, RuntimeSpec}};\n\n#[derive(Default)]\npub struct CustomGenerator;\n\nexport_wasm_generator!(CustomGenerator);\n\nimpl WasmGenerator for CustomGenerator {{\n    fn manifest(&self) -> GeneratorManifest {{\n        GeneratorManifest {{\n            json_schema: None,\n            schema_version: \"1.0.0\".to_string(),\n            id: \"com.custom.{name}\".to_string(),\n            version: \"0.1.0\".to_string(),\n            name: \"{name}\".to_string(),\n            category: \"Custom\".to_string(),\n            description: None,\n            runtime: RuntimeSpec {{ kind: RuntimeKind::WasmComponent, entry: Some(\"plugin.wasm\".to_string()) }},\n            capabilities: vec![],\n            inputs: vec![],\n            outputs: vec![OutputPortSpec {{ name: \"scene\".to_string(), port_type: PortType::SceneIr, description: None }}],\n            parameters: vec![],\n        }}\n    }}\n\n    fn generate(\n        &self,\n        _inputs: &BTreeMap<String, Vec<WirePortData>>,\n        _params: &BTreeMap<String, ParamValue>,\n        _ctx: &PluginContext,\n    ) -> Result<BTreeMap<String, Vec<WirePortData>>, String> {{\n        let mut scene = SceneIr::new();\n        scene.finalize();\n        let mut out = BTreeMap::new();\n        out.insert(\"scene\".to_string(), vec![WirePortData::SceneIr(scene)]);\n        Ok(out)\n    }}\n}}\n"
            );
            fs::write(pkg_dir.join("Cargo.toml"), cargo_toml)?;
            fs::write(src_dir.join("lib.rs"), lib_rs)?;
            println!("Scaffolded WASM plugin crate at {}", pkg_dir.display());
        }

        Commands::RunJob {
            job_file,
            out_file,
            staging_dir,
        } => {
            let job_text = fs::read_to_string(&job_file)
                .with_context(|| format!("Failed to read job file '{}'", job_file.display()))?;
            let req: JobSubmitRequest = serde_json::from_str(&job_text)
                .with_context(|| format!("Failed to parse JobSubmitRequest '{}'", job_file.display()))?;
            let record = execute_job_sync(
                &engine,
                req,
                &staging_dir,
                "cli_job",
                CancelToken::new(),
                None,
            );
            if let Some(parent) = out_file.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&out_file, serde_json::to_string_pretty(&record)?)?;
            if record.status != "completed" {
                bail!(
                    "Job finished with status '{}': {}",
                    record.status,
                    record.error.unwrap_or_default()
                );
            }
            println!(
                "Job completed -> {} (hash: {})",
                record.output_path.unwrap_or_default(),
                record.content_hash.unwrap_or_default()
            );
        }

        Commands::Daemon {
            port,
            staging_dir,
            discovery_file,
            open,
        } => {
            let df = discovery_file.or_else(default_discovery_path);
            let server = DaDaemonServer::start_with_engine(
                engine,
                port,
                staging_dir,
                df.clone(),
            )?;
            let url = format!("http://{}/", server.addr());
            println!("Digital Alchemy is running at {url}");
            println!("Keep this window open while using the Visual Editor, Daz Studio, or Poser.");
            println!("Press Ctrl+C to stop.");
            if open {
                open_in_browser(&url);
            }
            while server.is_running() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            println!("DA Daemon stopped.");
        }
    }

    Ok(())
}

fn auto_discover_plugin_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("plugins"));
    }
    candidates.push(PathBuf::from("dist/plugins"));
    candidates.push(PathBuf::from("target/wasm-plugins"));
    candidates.into_iter().find(|p| p.is_dir())
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn default_discovery_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join(".da").join("daemon.json"))
}
