//! Portable WebAssembly Skyscraper Generator (`com.da.building.skyscraper`).
//!
//! Given a 2D city lot footprint (or parametric lot dimensions), generates a
//! lot-adapted building footprint, optional urban plaza & sky-terrace landscaping,
//! and a multi-profile high-rise tower with instanced modular facades, mechanical
//! louver bands, and sculpted crown/spire.

mod facade;
mod landscaping;
mod massing;

use std::collections::BTreeMap;

use serde::Deserialize;

use da_ir::{
    FloorplanGraphData, MaterialDef, NodePayload, PortalDef, PortalKind, RoomDef, SceneIr,
    SceneNode, Transform,
};
use da_plugin_sdk::{PluginContext, WasmGenerator, WirePortData, export_wasm_generator};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec, VisibleWhen,
};
use da_stdlib::{
    ensure_ccw_xz, oriented_frame_2d, polygon_bounds_2d, rect_polygon_2d,
};
use rand::Rng;

use crate::facade::build_facade_and_entrance;
use crate::landscaping::append_lot_landscaping;
use crate::massing::{
    MaterialSlots, SkyscraperConfig, build_massing_and_crown_meshes, build_tower_tiers,
    generate_building_footprint,
};

pub const PROFILE_STYLE_MIME: &str = "da.skyscraper.profile";
pub const FACADE_STYLE_MIME: &str = "da.skyscraper.facade";
pub const CROWN_STYLE_MIME: &str = "da.skyscraper.crown";

#[derive(Debug, Clone, Deserialize)]
struct ProfileStylePayload {
    style: String,
    #[serde(default)]
    tier_count: Option<i64>,
    #[serde(default)]
    setback_strength: Option<f32>,
    #[serde(default)]
    twist_total_deg: Option<f32>,
    #[serde(default)]
    mechanical_interval: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
struct FacadeStylePayload {
    style: String,
    #[serde(default)]
    bay_width: Option<f32>,
    #[serde(default)]
    glass_material: Option<String>,
    #[serde(default)]
    structure_material: Option<String>,
    #[serde(default)]
    metal_material: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct CrownStylePayload {
    style: String,
    #[serde(default)]
    spire_height: Option<f32>,
}

#[derive(Default)]
pub struct SkyscraperGenerator;

export_wasm_generator!(SkyscraperGenerator);

impl WasmGenerator for SkyscraperGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.building.skyscraper".to_string(),
            version: "0.1.0".to_string(),
            name: "Skyscraper & Urban Plaza Generator (WASM)".to_string(),
            category: "Architecture/Buildings".to_string(),
            description: Some(
                "Generates a multi-profile high-rise tower from a lot footprint with instanced facades, setbacks/morphs, crown/spire, and optional lot landscaping."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::WasmComponent,
                entry: Some("plugin.wasm".to_string()),
            },
            capabilities: vec!["IBuildingShell".to_string()],
            inputs: vec![
                InputPortSpec {
                    name: "lot_footprint".to_string(),
                    port_type: PortType::Polygon2D,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional 2D city lot boundary polygon in canonical XZ meters".to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec![
                        "pos_x".to_string(),
                        "pos_z".to_string(),
                        "lot_width".to_string(),
                        "lot_depth".to_string(),
                    ],
                },
                InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional terrain heightfield for plaza seating and retaining foundation skirt"
                            .to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "asset_catalog".to_string(),
                    port_type: PortType::AssetCatalog,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional host AssetCatalog for native plaza benches, planters, and urban props"
                            .to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "profile".to_string(),
                    port_type: PortType::Custom(PROFILE_STYLE_MIME.to_string()),
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional Skyscraper Profile style node (or Random Chooser) overriding vertical silhouette & tier parameters"
                            .to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec![
                        "profile_style".to_string(),
                        "tier_count".to_string(),
                        "setback_strength".to_string(),
                        "twist_total_deg".to_string(),
                        "mechanical_interval".to_string(),
                    ],
                },
                InputPortSpec {
                    name: "facade".to_string(),
                    port_type: PortType::Custom(FACADE_STYLE_MIME.to_string()),
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional Skyscraper Facade style node (or Random Chooser) overriding facade system & bay width"
                            .to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec!["facade_style".to_string(), "bay_width".to_string()],
                },
                InputPortSpec {
                    name: "crown".to_string(),
                    port_type: PortType::Custom(CROWN_STYLE_MIME.to_string()),
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some(
                        "Optional Skyscraper Crown style node (or Random Chooser) overriding rooftop crown & spire height"
                            .to_string(),
                    ),
                    default_param: None,
                    fallback_params: vec!["crown_style".to_string(), "spire_height".to_string()],
                },
            ],
            outputs: vec![
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: Some("Skyscraper tiers, instanced facades, crown, and optional plaza".to_string()),
                },
                OutputPortSpec {
                    name: "building_footprint".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Derived ground-level building footprint polygon inside the lot".to_string()),
                },
                OutputPortSpec {
                    name: "exclusion_mask".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Full lot exclusion polygon for downstream vegetation/scatter".to_string()),
                },
                OutputPortSpec {
                    name: "floorplan".to_string(),
                    port_type: PortType::FloorplanGraph,
                    description: Some("Lobby and penthouse floorplates for Room generators".to_string()),
                },
            ],
            parameters: vec![
                // --- Lot & Placement ---
                param_float("pos_x", "Site X", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Lot & Placement", None),
                param_float("pos_z", "Site Z", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Lot & Placement", None),
                param_float("lot_width", "Lot Width (X)", 46.0, 16.0, 200.0, 2.0, Some("meters"), "Lot & Placement", None),
                param_float("lot_depth", "Lot Depth (Z)", 38.0, 16.0, 200.0, 2.0, Some("meters"), "Lot & Placement", None),
                // --- Footprint & Podium ---
                param_enum(
                    "footprint_style",
                    "Footprint Style",
                    "auto",
                    &["auto", "lot_inset", "rectangle", "chamfered", "l_shape", "cruciform"],
                    "Footprint & Podium",
                    None,
                )
                .as_advanced(),
                param_float("lot_coverage", "Lot Coverage", 0.68, 0.35, 0.95, 0.05, None, "Footprint & Podium", None)
                    .as_advanced(),
                param_int("podium_floors", "Podium Floors", 3, 0, 8, "Footprint & Podium", None)
                    .as_advanced(),
                param_float(
                    "lobby_height",
                    "Lobby Floor Height",
                    6.0,
                    3.5,
                    12.0,
                    0.5,
                    Some("meters"),
                    "Footprint & Podium",
                    Some(VisibleWhen {
                        param: "podium_floors".to_string(),
                        eq: None,
                        ne: None,
                        one_of: None,
                        gt: Some(0.0),
                        lt: None,
                    }),
                )
                .as_advanced(),
                // --- Tower Profile & Tiers ---
                param_int("total_floors", "Total Floors", 36, 8, 120, "Tower Profile", None),
                param_float("floor_height", "Typical Floor Height", 3.6, 2.8, 5.5, 0.1, Some("meters"), "Tower Profile", None)
                    .as_advanced(),
                param_enum(
                    "profile_style",
                    "Profile Style",
                    "auto",
                    &[
                        "auto",
                        "setback_art_deco",
                        "tapered_modern",
                        "cantilever_shift",
                        "bundled_tubes",
                        "twisted_sculptural",
                        "mixed",
                    ],
                    "Tower Profile",
                    None,
                ),
                param_int("tier_count", "Profile Changes (Tiers)", 4, 2, 6, "Tower Profile", None)
                    .as_advanced(),
                param_float("setback_strength", "Setback / Morph Strength", 0.22, 0.05, 0.45, 0.02, None, "Tower Profile", None)
                    .as_advanced(),
                param_float(
                    "twist_total_deg",
                    "Total Twist Angle",
                    30.0,
                    -90.0,
                    90.0,
                    5.0,
                    Some("degrees"),
                    "Tower Profile",
                    Some(VisibleWhen {
                        param: "profile_style".to_string(),
                        eq: None,
                        ne: None,
                        one_of: Some(vec![
                            ParamValue::String("auto".to_string()),
                            ParamValue::String("twisted_sculptural".to_string()),
                            ParamValue::String("mixed".to_string()),
                        ]),
                        gt: None,
                        lt: None,
                    }),
                )
                .as_advanced(),
                param_int("mechanical_interval", "Mechanical Band Interval", 16, 0, 40, "Tower Profile", None)
                    .as_advanced(),
                // --- Facade & Crown ---
                param_enum(
                    "facade_style",
                    "Facade System",
                    "auto",
                    &["auto", "glass_curtain", "art_deco_stone", "diagrid_modern", "brutalist_grid"],
                    "Facade & Crown",
                    None,
                ),
                param_float("bay_width", "Facade Bay Width", 2.8, 1.8, 6.0, 0.2, Some("meters"), "Facade & Crown", None)
                    .as_advanced(),
                param_enum(
                    "crown_style",
                    "Crown Style",
                    "auto",
                    &["auto", "flat_parapet", "stepped_deco", "sloped_glass", "spire", "helipad"],
                    "Facade & Crown",
                    None,
                ),
                param_float(
                    "spire_height",
                    "Spire Height",
                    24.0,
                    5.0,
                    80.0,
                    1.0,
                    Some("meters"),
                    "Facade & Crown",
                    Some(VisibleWhen {
                        param: "crown_style".to_string(),
                        eq: None,
                        ne: None,
                        one_of: Some(vec![
                            ParamValue::String("auto".to_string()),
                            ParamValue::String("spire".to_string()),
                        ]),
                        gt: None,
                        lt: None,
                    }),
                )
                .as_advanced(),
                // --- Landscaping & Plaza ---
                param_bool("enable_landscaping", "Enable Lot Landscaping", true, "Landscaping & Plaza", None)
                    .as_advanced(),
                param_bool(
                    "include_water_feature",
                    "Include Reflecting Pool",
                    true,
                    "Landscaping & Plaza",
                    Some(bool_true("enable_landscaping")),
                )
                .as_advanced(),
                param_float(
                    "tree_density",
                    "Plaza Tree Density",
                    0.65,
                    0.0,
                    1.5,
                    0.05,
                    None,
                    "Landscaping & Plaza",
                    Some(bool_true("enable_landscaping")),
                )
                .as_advanced(),
                param_bool(
                    "enable_terrace_greenery",
                    "Setback Sky-Terrace Greenery",
                    true,
                    "Landscaping & Plaza",
                    Some(bool_true("enable_landscaping")),
                )
                .as_advanced(),
                // --- Materials ---
                param_mat("glass_material", "Glass Material Slot", "skyscraper_glass_curtain").as_advanced(),
                param_mat("structure_material", "Structure Material Slot", "skyscraper_stone_cladding").as_advanced(),
                param_mat("metal_material", "Metal Trim Material Slot", "skyscraper_dark_aluminum").as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &BTreeMap<String, Vec<WirePortData>>,
        params: &BTreeMap<String, ParamValue>,
        ctx: &PluginContext,
    ) -> Result<BTreeMap<String, Vec<WirePortData>>, String> {
        if ctx.is_cancelled() {
            return Err("Cancelled".to_string());
        }
        ctx.report_progress(0.05, "Analyzing lot footprint");

        let pos_x = get_f32(params, "pos_x", 0.0);
        let pos_z = get_f32(params, "pos_z", 0.0);
        let lot_w = get_f32(params, "lot_width", 46.0).max(16.0);
        let lot_d = get_f32(params, "lot_depth", 38.0).max(16.0);

        let lot_poly = inputs
            .get("lot_footprint")
            .and_then(|v| v.first())
            .and_then(|d| match d {
                WirePortData::Polygon2D(p) if p.len() >= 3 => Some(ensure_ccw_xz(p)),
                _ => None,
            })
            .unwrap_or_else(|| rect_polygon_2d([pos_x, pos_z], lot_w, lot_d));

        let terrain = inputs
            .get("terrain")
            .and_then(|v| v.first())
            .and_then(|d| match d {
                WirePortData::Heightfield(hf) => Some(hf),
                _ => None,
            });
        let catalog = inputs
            .get("asset_catalog")
            .and_then(|v| v.first())
            .and_then(|d| match d {
                WirePortData::AssetCatalog(cat) => Some(cat),
                _ => None,
            });

        // Compute plaza base elevation & retaining skirt depth on sloped terrain.
        let (site_y, skirt_depth) = if let Some(hf) = terrain {
            let mut min_h = f32::INFINITY;
            let mut max_h = f32::NEG_INFINITY;
            for &p in &lot_poly {
                let h = hf.sample_height(p[0], p[1]);
                min_h = min_h.min(h);
                max_h = max_h.max(h);
            }
            let base = max_h + 0.18;
            (base, (base - min_h + 1.5).max(1.2))
        } else {
            (0.18, 0.6)
        };

        // Read optional wired Profile, Facade, and Crown style nodes before falling back to inline params.
        let wired_profile = inputs.get("profile").and_then(|v| v.first()).and_then(|d| match d {
            WirePortData::Custom { mime, bytes, .. } if mime == PROFILE_STYLE_MIME => {
                serde_json::from_slice::<ProfileStylePayload>(bytes).ok()
            }
            WirePortData::Param {
                value: ParamValue::String(s),
                ..
            } => Some(ProfileStylePayload {
                style: s.clone(),
                tier_count: None,
                setback_strength: None,
                twist_total_deg: None,
                mechanical_interval: None,
            }),
            _ => None,
        });
        let wired_facade = inputs.get("facade").and_then(|v| v.first()).and_then(|d| match d {
            WirePortData::Custom { mime, bytes, .. } if mime == FACADE_STYLE_MIME => {
                serde_json::from_slice::<FacadeStylePayload>(bytes).ok()
            }
            WirePortData::Param {
                value: ParamValue::String(s),
                ..
            } => Some(FacadeStylePayload {
                style: s.clone(),
                bay_width: None,
                glass_material: None,
                structure_material: None,
                metal_material: None,
            }),
            _ => None,
        });
        let wired_crown = inputs.get("crown").and_then(|v| v.first()).and_then(|d| match d {
            WirePortData::Custom { mime, bytes, .. } if mime == CROWN_STYLE_MIME => {
                serde_json::from_slice::<CrownStylePayload>(bytes).ok()
            }
            WirePortData::Param {
                value: ParamValue::String(s),
                ..
            } => Some(CrownStylePayload {
                style: s.clone(),
                spire_height: None,
            }),
            _ => None,
        });

        let mut style_rng = ctx.seed.derive_str("style").into_rng();
        let raw_profile = wired_profile
            .as_ref()
            .map(|p| p.style.as_str())
            .unwrap_or_else(|| get_str(params, "profile_style", "auto"));
        let resolved_profile = if raw_profile == "auto" {
            let choices = [
                "setback_art_deco",
                "tapered_modern",
                "cantilever_shift",
                "bundled_tubes",
                "twisted_sculptural",
                "mixed",
            ];
            choices[style_rng.gen_range(0..choices.len())]
        } else {
            raw_profile
        };
        let raw_facade = wired_facade
            .as_ref()
            .map(|f| f.style.as_str())
            .unwrap_or_else(|| get_str(params, "facade_style", "auto"));
        let facade_style = if raw_facade == "auto" {
            let choices = ["glass_curtain", "art_deco_stone", "diagrid_modern", "brutalist_grid"];
            choices[style_rng.gen_range(0..choices.len())]
        } else {
            raw_facade
        };
        let raw_crown = wired_crown
            .as_ref()
            .map(|c| c.style.as_str())
            .unwrap_or_else(|| get_str(params, "crown_style", "auto"));
        let resolved_crown = if raw_crown == "auto" {
            let choices = ["flat_parapet", "stepped_deco", "sloped_glass", "spire", "helipad"];
            choices[style_rng.gen_range(0..choices.len())]
        } else {
            raw_crown
        };

        let cfg = SkyscraperConfig {
            footprint_style: get_str(params, "footprint_style", "auto").to_string(),
            lot_coverage: get_f32(params, "lot_coverage", 0.68),
            podium_floors: get_i64(params, "podium_floors", 3).clamp(0, 8) as usize,
            lobby_height: get_f32(params, "lobby_height", 6.0).clamp(3.5, 12.0),
            total_floors: get_i64(params, "total_floors", 36).clamp(8, 120) as usize,
            floor_height: get_f32(params, "floor_height", 3.6).clamp(2.8, 5.5),
            profile_style: resolved_profile.to_string(),
            tier_count: wired_profile
                .as_ref()
                .and_then(|p| p.tier_count)
                .unwrap_or_else(|| get_i64(params, "tier_count", 4))
                .clamp(2, 6) as usize,
            setback_strength: wired_profile
                .as_ref()
                .and_then(|p| p.setback_strength)
                .unwrap_or_else(|| get_f32(params, "setback_strength", 0.22))
                .clamp(0.05, 0.45),
            twist_total_deg: wired_profile
                .as_ref()
                .and_then(|p| p.twist_total_deg)
                .unwrap_or_else(|| get_f32(params, "twist_total_deg", 30.0))
                .clamp(-90.0, 90.0),
            mechanical_interval: wired_profile
                .as_ref()
                .and_then(|p| p.mechanical_interval)
                .unwrap_or_else(|| get_i64(params, "mechanical_interval", 16))
                .clamp(0, 40) as usize,
            crown_style: resolved_crown.to_string(),
            spire_height: wired_crown
                .as_ref()
                .and_then(|c| c.spire_height)
                .unwrap_or_else(|| get_f32(params, "spire_height", 24.0))
                .clamp(5.0, 80.0),
        };
        let bay_width = wired_facade
            .as_ref()
            .and_then(|f| f.bay_width)
            .unwrap_or_else(|| get_f32(params, "bay_width", 2.8))
            .clamp(1.8, 6.0);
        let glass_mat_slot = wired_facade
            .as_ref()
            .and_then(|f| f.glass_material.as_deref())
            .unwrap_or_else(|| get_str(params, "glass_material", "skyscraper_glass_curtain"));
        let structure_mat_slot = wired_facade
            .as_ref()
            .and_then(|f| f.structure_material.as_deref())
            .unwrap_or_else(|| get_str(params, "structure_material", "skyscraper_stone_cladding"));
        let metal_mat_slot = wired_facade
            .as_ref()
            .and_then(|f| f.metal_material.as_deref())
            .unwrap_or_else(|| get_str(params, "metal_material", "skyscraper_dark_aluminum"));
        let enable_landscaping = get_bool(params, "enable_landscaping", true);
        let include_water_feature = get_bool(params, "include_water_feature", true);
        let tree_density = get_f32(params, "tree_density", 0.65);
        let enable_terrace_greenery = get_bool(params, "enable_terrace_greenery", true);

        // Stage 1: Lot frame & ground-level building footprint.
        let frame = oriented_frame_2d(&lot_poly);
        let building_poly = generate_building_footprint(
            &lot_poly,
            &frame,
            &cfg.footprint_style,
            cfg.lot_coverage,
            ctx.seed,
        );

        // Stage 2: Vertical multi-profile tiers.
        ctx.report_progress(0.25, "Generating multi-profile tower tiers");
        let tiers = build_tower_tiers(&building_poly, &frame, &cfg, ctx.seed);

        let mut scene = SceneIr::new();
        let mats = MaterialSlots {
            glass: scene.add_material(MaterialDef {
                slot_name: glass_mat_slot.to_string(),
                base_color: [0.16, 0.30, 0.42, 0.94],
                metallic: 0.25,
                roughness: 0.09,
                ..Default::default()
            }),
            structure: scene.add_material(MaterialDef {
                slot_name: structure_mat_slot.to_string(),
                base_color: [0.74, 0.72, 0.69, 1.0],
                roughness: 0.72,
                ..Default::default()
            }),
            metal: scene.add_material(MaterialDef {
                slot_name: metal_mat_slot.to_string(),
                base_color: [0.24, 0.26, 0.30, 1.0],
                metallic: 0.85,
                roughness: 0.32,
                ..Default::default()
            }),
            dark_louver: scene.add_material(MaterialDef {
                slot_name: "skyscraper_mechanical_louvers".to_string(),
                base_color: [0.14, 0.16, 0.19, 1.0],
                metallic: 0.65,
                roughness: 0.55,
                ..Default::default()
            }),
            roof: scene.add_material(MaterialDef {
                slot_name: "skyscraper_roof_membrane".to_string(),
                base_color: [0.38, 0.39, 0.41, 1.0],
                roughness: 0.85,
                ..Default::default()
            }),
            crown_accent: scene.add_material(MaterialDef {
                slot_name: "skyscraper_crown_accent".to_string(),
                base_color: [0.85, 0.87, 0.90, 1.0],
                metallic: 0.75,
                roughness: 0.22,
                emissive: [0.12, 0.16, 0.24],
                ..Default::default()
            }),
        };

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_root", ctx.node_id),
            parent: None,
            name: "Skyscraper".to_string(),
            transform: Transform::from_translation([0.0, site_y, 0.0]),
            payload: NodePayload::None,
            tags: BTreeMap::from([
                ("domain".to_string(), "skyscraper".to_string()),
                ("profile_style".to_string(), cfg.profile_style.clone()),
                ("facade_style".to_string(), facade_style.to_string()),
                ("crown_style".to_string(), cfg.crown_style.clone()),
                ("tier_count".to_string(), tiers.len().to_string()),
            ]),
            sockets: vec![],
        });

        let (massing_mesh, crown_mesh) =
            build_massing_and_crown_meshes(&tiers, &frame, &cfg, mats, ctx.lod, ctx.seed);
        let massing_idx = scene.add_mesh(massing_mesh);
        let crown_idx = scene.add_mesh(crown_mesh);

        scene.add_node(SceneNode {
            id: format!("{}_tower_massing", ctx.node_id),
            parent: Some(root_idx),
            name: "TowerMassing".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(massing_idx),
            tags: BTreeMap::from([("role".to_string(), "tower_massing".to_string())]),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: format!("{}_crown", ctx.node_id),
            parent: Some(root_idx),
            name: "TowerCrown".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(crown_idx),
            tags: BTreeMap::from([("role".to_string(), "crown".to_string())]),
            sockets: vec![],
        });

        // Stage 3: Instanced Modular Facades & Street Entrance.
        ctx.report_progress(0.55, "Detailing modular facade bays");
        let bay_proto_idx = scene.meshes.len() as u32;
        let facade_out = build_facade_and_entrance(
            &ctx.node_id,
            &tiers,
            facade_style,
            bay_width,
            cfg.floor_height,
            mats,
            bay_proto_idx,
            ctx.lod,
            ctx.seed.derive_str("facade"),
        );
        let actual_proto_idx = scene.add_mesh(facade_out.bay_prototype);
        debug_assert_eq!(actual_proto_idx, bay_proto_idx);
        let entrance_idx = scene.add_mesh(facade_out.entrance_mesh);

        scene.add_node(SceneNode {
            id: format!("{}_entrance", ctx.node_id),
            parent: Some(root_idx),
            name: "LobbyEntrance".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(entrance_idx),
            tags: BTreeMap::from([("role".to_string(), "entrance".to_string())]),
            sockets: vec![],
        });

        if !facade_out.bay_instances.is_empty() {
            let batch_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(facade_out.bay_instances);
            scene.add_node(SceneNode {
                id: format!("{}_facade_bays", ctx.node_id),
                parent: Some(root_idx),
                name: "FacadeBays".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(batch_idx),
                tags: BTreeMap::from([("role".to_string(), "facade_detail".to_string())]),
                sockets: vec![],
            });
        }

        // Stage 4: Optional Lot & Sky-Terrace Landscaping.
        if enable_landscaping {
            ctx.report_progress(0.80, "Generating lot plaza & landscaping");
            append_lot_landscaping(
                &mut scene,
                root_idx,
                &ctx.node_id,
                &lot_poly,
                &building_poly,
                &frame,
                &tiers,
                facade_out.entrance_center_xz,
                facade_out.entrance_outward_xz,
                skirt_depth,
                include_water_feature,
                tree_density,
                enable_terrace_greenery,
                catalog,
                ctx.lod,
                ctx.seed.derive_str("landscaping"),
            );
        }

        scene.finalize();

        // Emit lobby + top penthouse floorplan graph for optional Room furnishing.
        let (bmin, bmax) = polygon_bounds_2d(&building_poly);
        let lobby_room = RoomDef {
            id: format!("{}_lobby", ctx.node_id),
            floor_index: 0,
            room_type: "living".to_string(),
            origin_y: 0.0,
            ceiling_height: cfg.lobby_height - 0.3,
            bounds_min_xz: [bmin[0] + 0.6, bmin[1] + 0.6],
            bounds_max_xz: [bmax[0] - 0.6, bmax[1] - 0.6],
            portals: vec![PortalDef {
                position: [facade_out.entrance_center_xz[0], 0.0, facade_out.entrance_center_xz[1]],
                normal_xz: [-facade_out.entrance_outward_xz[0], -facade_out.entrance_outward_xz[1]],
                width: 3.0,
                height: 3.5,
                kind: PortalKind::Door,
            }],
        };
        let floorplan = FloorplanGraphData {
            id: format!("{}_floorplan", ctx.node_id),
            world_origin: [0.0, site_y, 0.0],
            rooms: vec![lobby_room],
            tags: Vec::new(),
        };

        ctx.report_progress(1.0, "Skyscraper complete");

        let mut outputs = BTreeMap::new();
        outputs.insert("scene".to_string(), vec![WirePortData::SceneIr(scene)]);
        outputs.insert(
            "building_footprint".to_string(),
            vec![WirePortData::Polygon2D(da_ir::Polygon2DData::new(building_poly))],
        );
        outputs.insert(
            "exclusion_mask".to_string(),
            vec![WirePortData::Polygon2D(da_ir::Polygon2DData::new(lot_poly))],
        );
        outputs.insert(
            "floorplan".to_string(),
            vec![WirePortData::FloorplanGraph(floorplan)],
        );
        Ok(outputs)
    }
}

fn bool_true(param: &str) -> VisibleWhen {
    VisibleWhen {
        param: param.to_string(),
        eq: Some(ParamValue::Bool(true)),
        ne: None,
        one_of: None,
        gt: None,
        lt: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn param_float(
    id: &str,
    label: &str,
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    unit: Option<&str>,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Float,
        default: ParamValue::Float(default),
        min: Some(min),
        max: Some(max),
        step: Some(step),
        unit: unit.map(str::to_string),
        options: vec![],
        group: Some(group.to_string()),
        hint: Some("slider".to_string()),
        description: None,
        visible_when,
        advanced: false,
    }
}

fn param_int(
    id: &str,
    label: &str,
    default: i64,
    min: i64,
    max: i64,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Int,
        default: ParamValue::Int(default),
        min: Some(min as f64),
        max: Some(max as f64),
        step: Some(1.0),
        unit: None,
        options: vec![],
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

fn param_bool(
    id: &str,
    label: &str,
    default: bool,
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Bool,
        default: ParamValue::Bool(default),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: vec![],
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

fn param_enum(
    id: &str,
    label: &str,
    default: &str,
    options: &[&str],
    group: &str,
    visible_when: Option<VisibleWhen>,
) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::Enum,
        default: ParamValue::String(default.to_string()),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: options.iter().map(|s| (*s).to_string()).collect(),
        group: Some(group.to_string()),
        hint: None,
        description: None,
        visible_when,
        advanced: false,
    }
}

fn param_mat(id: &str, label: &str, default: &str) -> ParamSpec {
    ParamSpec {
        id: id.to_string(),
        label: label.to_string(),
        param_type: ParamType::MaterialRef,
        default: ParamValue::String(default.to_string()),
        min: None,
        max: None,
        step: None,
        unit: None,
        options: vec![],
        group: Some("Materials".to_string()),
        hint: None,
        description: None,
        visible_when: None,
        advanced: false,
    }
}

fn get_f32(params: &BTreeMap<String, ParamValue>, key: &str, default: f32) -> f32 {
    params
        .get(key)
        .and_then(ParamValue::as_f64)
        .unwrap_or(default as f64) as f32
}

fn get_i64(params: &BTreeMap<String, ParamValue>, key: &str, default: i64) -> i64 {
    params
        .get(key)
        .and_then(ParamValue::as_i64)
        .unwrap_or(default)
}

fn get_bool(params: &BTreeMap<String, ParamValue>, key: &str, default: bool) -> bool {
    params
        .get(key)
        .and_then(ParamValue::as_bool)
        .unwrap_or(default)
}

fn get_str<'a>(params: &'a BTreeMap<String, ParamValue>, key: &str, default: &'a str) -> &'a str {
    params
        .get(key)
        .and_then(ParamValue::as_str)
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_stdlib::SeedStream;

    #[test]
    fn generates_all_six_profile_styles_deterministically_from_custom_lot() {
        let generator = SkyscraperGenerator;
        // Rotated / trapezoidal urban parcel!
        let custom_lot = vec![
            [-24.0, -18.0],
            [-20.0, 22.0],
            [26.0, 19.0],
            [22.0, -21.0],
        ];
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "lot_footprint".to_string(),
            vec![WirePortData::Polygon2D(da_ir::Polygon2DData::new(custom_lot))],
        );

        for style in [
            "setback_art_deco",
            "tapered_modern",
            "cantilever_shift",
            "bundled_tubes",
            "twisted_sculptural",
            "mixed",
        ] {
            let params = BTreeMap::from([
                ("profile_style".to_string(), ParamValue::String(style.to_string())),
                ("total_floors".to_string(), ParamValue::Int(28)),
                ("tier_count".to_string(), ParamValue::Int(4)),
                ("enable_landscaping".to_string(), ParamValue::Bool(true)),
            ]);
            let ctx1 = PluginContext {
                node_id: format!("sky_{style}"),
                seed: SeedStream::from_u64(42),
                lod: 0,
            };
            let ctx2 = PluginContext {
                node_id: format!("sky_{style}"),
                seed: SeedStream::from_u64(42),
                lod: 0,
            };

            let out1 = generator.generate(&inputs, &params, &ctx1).unwrap();
            let out2 = generator.generate(&inputs, &params, &ctx2).unwrap();

            let Some(WirePortData::SceneIr(s1)) = out1.get("scene").and_then(|v| v.first()) else {
                panic!("Missing scene output");
            };
            let Some(WirePortData::SceneIr(s2)) = out2.get("scene").and_then(|v| v.first()) else {
                panic!("Missing scene output");
            };
            s1.validate().unwrap();
            assert_eq!(s1.content_hash, s2.content_hash, "Non-deterministic for style {style}");
            assert!(s1.bounds.max[1] > 90.0, "Expected tall skyscraper for {style}");
            assert!(!s1.instance_batches.is_empty(), "Expected instanced facade/trees for {style}");
            assert!(out1.contains_key("building_footprint"));
            assert!(out1.contains_key("exclusion_mask"));
            assert!(out1.contains_key("floorplan"));
        }
    }

    #[test]
    fn landscaping_toggle_cleanly_omits_plaza_when_disabled() {
        let generator = SkyscraperGenerator;
        let params_on = BTreeMap::from([
            ("total_floors".to_string(), ParamValue::Int(20)),
            ("enable_landscaping".to_string(), ParamValue::Bool(true)),
        ]);
        let params_off = BTreeMap::from([
            ("total_floors".to_string(), ParamValue::Int(20)),
            ("enable_landscaping".to_string(), ParamValue::Bool(false)),
        ]);
        let ctx = PluginContext {
            node_id: "sky_land".to_string(),
            seed: SeedStream::from_u64(7),
            lod: 0,
        };
        let out_on = generator.generate(&BTreeMap::new(), &params_on, &ctx).unwrap();
        let out_off = generator.generate(&BTreeMap::new(), &params_off, &ctx).unwrap();

        let Some(WirePortData::SceneIr(s_on)) = out_on.get("scene").and_then(|v| v.first()) else {
            panic!();
        };
        let Some(WirePortData::SceneIr(s_off)) = out_off.get("scene").and_then(|v| v.first()) else {
            panic!();
        };
        assert!(s_on.nodes.iter().any(|n| n.name == "LandscapedPlaza"));
        assert!(!s_off.nodes.iter().any(|n| n.name == "LandscapedPlaza"));
    }

    #[test]
    fn different_seeds_produce_distinct_tower_shapes_and_profiles() {
        let generator = SkyscraperGenerator;
        // 1. Even with every architectural style pinned and landscaping disabled,
        //    different seeds must produce distinct footprints, tier profiles, and tower meshes.
        let pinned = BTreeMap::from([
            ("footprint_style".to_string(), ParamValue::String("chamfered".to_string())),
            ("profile_style".to_string(), ParamValue::String("setback_art_deco".to_string())),
            ("facade_style".to_string(), ParamValue::String("art_deco_stone".to_string())),
            ("crown_style".to_string(), ParamValue::String("spire".to_string())),
            ("total_floors".to_string(), ParamValue::Int(36)),
            ("tier_count".to_string(), ParamValue::Int(4)),
            ("enable_landscaping".to_string(), ParamValue::Bool(false)),
        ]);

        let out_a = generator
            .generate(
                &BTreeMap::new(),
                &pinned,
                &PluginContext {
                    node_id: "tower".to_string(),
                    seed: SeedStream::from_u64(101),
                    lod: 0,
                },
            )
            .unwrap();
        let out_b = generator
            .generate(
                &BTreeMap::new(),
                &pinned,
                &PluginContext {
                    node_id: "tower".to_string(),
                    seed: SeedStream::from_u64(202),
                    lod: 0,
                },
            )
            .unwrap();

        let Some(WirePortData::Polygon2D(fp_a)) = out_a.get("building_footprint").and_then(|v| v.first()) else {
            panic!("Missing footprint A");
        };
        let Some(WirePortData::Polygon2D(fp_b)) = out_b.get("building_footprint").and_then(|v| v.first()) else {
            panic!("Missing footprint B");
        };
        assert_ne!(fp_a, fp_b, "Building footprints must vary across seeds");

        let Some(WirePortData::SceneIr(s_a)) = out_a.get("scene").and_then(|v| v.first()) else {
            panic!();
        };
        let Some(WirePortData::SceneIr(s_b)) = out_b.get("scene").and_then(|v| v.first()) else {
            panic!();
        };
        assert_ne!(s_a.content_hash, s_b.content_hash, "Tower scene must vary across seeds");
        assert_ne!(
            s_a.meshes[0].positions, s_b.meshes[0].positions,
            "Tower massing geometry must change across seeds"
        );

        // 2. With "auto" styles, varying seeds should explore multiple profile archetypes.
        let auto_params = BTreeMap::from([
            ("footprint_style".to_string(), ParamValue::String("auto".to_string())),
            ("profile_style".to_string(), ParamValue::String("auto".to_string())),
            ("facade_style".to_string(), ParamValue::String("auto".to_string())),
            ("crown_style".to_string(), ParamValue::String("auto".to_string())),
            ("total_floors".to_string(), ParamValue::Int(32)),
            ("enable_landscaping".to_string(), ParamValue::Bool(false)),
        ]);
        let mut profiles_seen = std::collections::BTreeSet::new();
        for seed_val in 1..=12u64 {
            let out = generator
                .generate(
                    &BTreeMap::new(),
                    &auto_params,
                    &PluginContext {
                        node_id: "tower_auto".to_string(),
                        seed: SeedStream::from_u64(seed_val),
                        lod: 0,
                    },
                )
                .unwrap();
            let Some(WirePortData::SceneIr(sc)) = out.get("scene").and_then(|v| v.first()) else {
                panic!();
            };
            if let Some(p) = sc.nodes[0].tags.get("profile_style") {
                profiles_seen.insert(p.clone());
            }
        }
        assert!(
            profiles_seen.len() >= 3,
            "Expected auto profile_style to select >=3 distinct profiles across 12 seeds, got {:?}",
            profiles_seen
        );
    }

    #[test]
    fn wired_profile_facade_and_crown_style_nodes_override_inline_params() {
        let generator = SkyscraperGenerator;
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "profile".to_string(),
            vec![WirePortData::Custom {
                mime: PROFILE_STYLE_MIME.to_string(),
                bytes: br#"{"style":"twisted_sculptural","tier_count":5,"twist_total_deg":45.0}"#
                    .to_vec(),
                tags: vec!["twisted_sculptural".to_string()],
            }],
        );
        inputs.insert(
            "facade".to_string(),
            vec![WirePortData::Custom {
                mime: FACADE_STYLE_MIME.to_string(),
                bytes: br#"{"style":"diagrid_modern","bay_width":4.2}"#.to_vec(),
                tags: vec!["diagrid_modern".to_string()],
            }],
        );
        inputs.insert(
            "crown".to_string(),
            vec![WirePortData::Custom {
                mime: CROWN_STYLE_MIME.to_string(),
                bytes: br#"{"style":"helipad","spire_height":0.0}"#.to_vec(),
                tags: vec!["helipad".to_string()],
            }],
        );

        // Inline fallback params set to completely different styles — wired inputs must win!
        let params = BTreeMap::from([
            ("profile_style".to_string(), ParamValue::String("setback_art_deco".to_string())),
            ("facade_style".to_string(), ParamValue::String("brutalist_grid".to_string())),
            ("crown_style".to_string(), ParamValue::String("spire".to_string())),
            ("total_floors".to_string(), ParamValue::Int(24)),
            ("enable_landscaping".to_string(), ParamValue::Bool(false)),
        ]);

        let out = generator
            .generate(
                &inputs,
                &params,
                &PluginContext {
                    node_id: "wired_tower".to_string(),
                    seed: SeedStream::from_u64(55),
                    lod: 0,
                },
            )
            .unwrap();
        let Some(WirePortData::SceneIr(sc)) = out.get("scene").and_then(|v| v.first()) else {
            panic!("Missing scene");
        };
        sc.validate().unwrap();
        assert_eq!(sc.nodes[0].tags.get("profile_style").map(String::as_str), Some("twisted_sculptural"));
        assert_eq!(sc.nodes[0].tags.get("facade_style").map(String::as_str), Some("diagrid_modern"));
        assert_eq!(sc.nodes[0].tags.get("crown_style").map(String::as_str), Some("helipad"));
    }
}
