//! Reference Room / Interior Generator (`com.da.room.interior`).
//!
//! Consumes an optional `FloorplanGraph` (from `da-gen-building`) and an optional
//! host `AssetCatalog` (Blender Assets, Unity Prefabs, Daz Props, Poser Runtime).
//! Emits floorboards, baseboards, ceiling light sockets, constraint-placed furniture
//! (`AssetRefData` with procedural proxy fallbacks), and tabletop clutter.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::Quat;
use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_ir::{
    Aabb3, AssetRefData, FloorplanGraphData, MaterialDef, MeshData, NodePayload, PortalDef,
    PortalKind, RoomDef, SceneIr, SceneNode, SocketDef, Transform,
};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec,
};
use da_stdlib::{box_mesh, merge_meshes, query_catalog, solve_room_layout};
use rand::Rng;

pub struct RoomGenerator;

impl Generator for RoomGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.room.interior".to_string(),
            version: "0.1.0".to_string(),
            name: "Room & Interior Generator".to_string(),
            category: "Architecture/Interiors".to_string(),
            description: Some(
                "Populates interior rooms with flooring, baseboards, light sockets, and AssetCatalog-aware furniture."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::Builtin,
                entry: None,
            },
            capabilities: vec!["IPropPopulator".to_string()],
            inputs: vec![
                InputPortSpec {
                    name: "floorplan".to_string(),
                    port_type: PortType::FloorplanGraph,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional building floorplan rooms & portals".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "asset_catalog".to_string(),
                    port_type: PortType::AssetCatalog,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional host native furniture catalog for kitbash placement".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
            ],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Interior architectural trim and placed furniture/props".to_string()),
            }],
            parameters: vec![
                ParamSpec {
                    id: "room_type".to_string(),
                    label: "Room Type Override".to_string(),
                    param_type: ParamType::Enum,
                    default: ParamValue::String("auto".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    unit: None,
                    options: vec![
                        "auto".to_string(),
                        "living".to_string(),
                        "bedroom".to_string(),
                        "kitchen".to_string(),
                        "office".to_string(),
                    ],
                    group: Some("Layout".to_string()),
                    hint: None,
                    description: Some("Use 'auto' to honor room types from incoming FloorplanGraph".to_string()),
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "furniture_density".to_string(),
                    label: "Furniture Density".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(1.0),
                    min: Some(0.25),
                    max: Some(1.5),
                    step: Some(0.1),
                    unit: None,
                    options: vec![],
                    group: Some("Layout".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "clutter_density".to_string(),
                    label: "Tabletop Clutter".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.5),
                    min: Some(0.0),
                    max: Some(1.0),
                    step: Some(0.1),
                    unit: None,
                    options: vec![],
                    group: Some("Layout".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "floor_material".to_string(),
                    label: "Floor Material Slot".to_string(),
                    param_type: ParamType::MaterialRef,
                    default: ParamValue::String("interior_hardwood_floor".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    unit: None,
                    options: vec![],
                    group: Some("Materials".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let room_type_override = params
            .get("room_type")
            .and_then(ParamValue::as_str)
            .unwrap_or("auto");
        let furniture_density = params
            .get("furniture_density")
            .and_then(ParamValue::as_f64)
            .unwrap_or(1.0) as f32;
        let clutter_density = params
            .get("clutter_density")
            .and_then(ParamValue::as_f64)
            .unwrap_or(0.5) as f32;
        let floor_mat_name = params
            .get("floor_material")
            .and_then(ParamValue::as_str)
            .unwrap_or("interior_hardwood_floor");

        let catalog = inputs.get_catalog("asset_catalog");

        // Use incoming FloorplanGraph or synthesize a standalone 6m x 5m room.
        let floorplan = match inputs.get_floorplan("floorplan") {
            Some(fp) => (**fp).clone(),
            None => FloorplanGraphData {
                id: format!("{}_standalone", ctx.node_id),
                world_origin: [0.0, 0.0, 0.0],
                rooms: vec![RoomDef {
                    id: "room_0".to_string(),
                    floor_index: 0,
                    room_type: if room_type_override == "auto" {
                        "living".to_string()
                    } else {
                        room_type_override.to_string()
                    },
                    origin_y: 0.0,
                    ceiling_height: 2.85,
                    bounds_min_xz: [-3.0, -2.5],
                    bounds_max_xz: [3.0, 2.5],
                    portals: vec![PortalDef {
                        position: [0.0, 0.0, 2.5],
                        normal_xz: [0.0, -1.0],
                        width: 1.1,
                        height: 2.1,
                        kind: PortalKind::Door,
                    }],
                }],
                tags: Vec::new(),
            },
        };

        let mut scene = SceneIr::new();
        let mat_floor = scene.add_material(MaterialDef {
            slot_name: floor_mat_name.to_string(),
            base_color: [0.56, 0.39, 0.24, 1.0],
            roughness: 0.55,
            ..Default::default()
        });
        let mat_trim = scene.add_material(MaterialDef {
            slot_name: "interior_baseboard_trim".to_string(),
            base_color: [0.90, 0.89, 0.86, 1.0],
            roughness: 0.45,
            ..Default::default()
        });
        let mat_wood = scene.add_material(MaterialDef {
            slot_name: "furniture_wood".to_string(),
            base_color: [0.44, 0.28, 0.16, 1.0],
            roughness: 0.60,
            ..Default::default()
        });
        let mat_fabric = scene.add_material(MaterialDef {
            slot_name: "furniture_fabric".to_string(),
            base_color: [0.28, 0.36, 0.48, 1.0],
            roughness: 0.90,
            ..Default::default()
        });
        let mat_clutter = scene.add_material(MaterialDef {
            slot_name: "prop_ceramic_accent".to_string(),
            base_color: [0.78, 0.38, 0.22, 1.0],
            roughness: 0.35,
            ..Default::default()
        });

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_interiors_root", ctx.node_id),
            parent: None,
            name: "BuildingInteriors".to_string(),
            transform: Transform::from_translation(floorplan.world_origin),
            payload: NodePayload::None,
            tags: BTreeMap::from([("domain".to_string(), "interior".to_string())]),
            sockets: vec![],
        });

        let mut proxy_cache: BTreeMap<String, u32> = BTreeMap::new();

        for room in &floorplan.rooms {
            if ctx.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let mut effective_room = room.clone();
            if room_type_override != "auto" {
                effective_room.room_type = room_type_override.to_string();
            }

            let room_seed = ctx.seed.derive_str(&effective_room.id);
            let mut rng = room_seed.into_rng();

            // 1. Floor slab + perimeter baseboards.
            let [x0, z0] = effective_room.bounds_min_xz;
            let [x1, z1] = effective_room.bounds_max_xz;
            let y0 = effective_room.origin_y;
            let floor_slab = box_mesh("floor", [x0, y0, z0], [x1, y0 + 0.04, z1], mat_floor);
            let bb_h = 0.12f32;
            let bb_t = 0.03f32;
            let bb_n = box_mesh("bb_n", [x0, y0 + 0.04, z0], [x1, y0 + 0.04 + bb_h, z0 + bb_t], mat_trim);
            let bb_s = box_mesh("bb_s", [x0, y0 + 0.04, z1 - bb_t], [x1, y0 + 0.04 + bb_h, z1], mat_trim);
            let bb_w = box_mesh("bb_w", [x0, y0 + 0.04, z0], [x0 + bb_t, y0 + 0.04 + bb_h, z1], mat_trim);
            let bb_e = box_mesh("bb_e", [x1 - bb_t, y0 + 0.04, z0], [x1, y0 + 0.04 + bb_h, z1], mat_trim);
            let room_arch_mesh = merge_meshes(
                format!("{}_{}_arch", ctx.node_id, effective_room.id),
                &[&floor_slab, &bb_n, &bb_s, &bb_w, &bb_e],
            );
            let arch_mesh_idx = scene.add_mesh(room_arch_mesh);

            let room_cx = 0.5 * (x0 + x1);
            let room_cz = 0.5 * (z0 + z1);
            let room_node_idx = scene.add_node(SceneNode {
                id: format!("{}_{}", ctx.node_id, effective_room.id),
                parent: Some(root_idx),
                name: format!("Room_{}", effective_room.id),
                transform: Transform::IDENTITY,
                payload: NodePayload::Mesh(arch_mesh_idx),
                tags: BTreeMap::from([
                    ("role".to_string(), "room".to_string()),
                    ("room_type".to_string(), effective_room.room_type.clone()),
                ]),
                sockets: vec![SocketDef {
                    name: "ceiling_light_mount".to_string(),
                    transform: Transform::from_translation([
                        room_cx,
                        y0 + effective_room.ceiling_height - 0.05,
                        room_cz,
                    ]),
                    tags: BTreeMap::from([("fixture".to_string(), "light".to_string())]),
                }],
            });

            // 2. Constraint-based furniture placement + AssetCatalog lookup.
            let placed_items = solve_room_layout(&effective_room, furniture_density, &mut rng);
            for item in placed_items {
                let tag_refs: Vec<&str> = item.tags.iter().map(String::as_str).collect();
                let matched_entry = catalog.and_then(|cat| {
                    query_catalog(
                        cat,
                        &tag_refs[..tag_refs.len().min(2)],
                        Some([item.extents[0] * 1.25, item.extents[1] * 1.25, item.extents[2] * 1.25]),
                        &mut rng,
                    )
                });

                let fallback_idx = *proxy_cache.entry(item.category.clone()).or_insert_with(|| {
                    let proxy = build_furniture_proxy(
                        &item.category,
                        item.extents,
                        mat_wood,
                        mat_fabric,
                    );
                    scene.add_mesh(proxy)
                });

                let (uri, bounds) = if let Some(entry) = matched_entry {
                    (
                        entry.uri.clone(),
                        Aabb3::new(entry.bounds_min, entry.bounds_max),
                    )
                } else {
                    (
                        format!("procedural://furniture/{}", item.category),
                        Aabb3::new(
                            [-item.extents[0] * 0.5, 0.0, -item.extents[2] * 0.5],
                            [item.extents[0] * 0.5, item.extents[1], item.extents[2] * 0.5],
                        ),
                    )
                };

                let asset_ref_idx = scene.asset_refs.len() as u32;
                scene.asset_refs.push(AssetRefData {
                    uri,
                    query_tags: item.tags.clone(),
                    expected_bounds: bounds,
                    fallback_mesh: Some(fallback_idx),
                });

                scene.add_node(SceneNode {
                    id: format!("{}_{}", ctx.node_id, item.item_id),
                    parent: Some(room_node_idx),
                    name: item.item_id.clone(),
                    transform: Transform {
                        translation: [item.position[0], item.position[1] + 0.04, item.position[2]],
                        rotation_xyzw: Quat::from_rotation_y(item.yaw).to_array(),
                        scale: [1.0, 1.0, 1.0],
                    },
                    payload: NodePayload::AssetRef(asset_ref_idx),
                    tags: BTreeMap::from([
                        ("role".to_string(), "furniture".to_string()),
                        ("category".to_string(), item.category.clone()),
                    ]),
                    sockets: vec![],
                });

                // 3. Optional tabletop clutter on tables/desks/counters.
                if let Some(top_y) = item.surface_top_y
                    && clutter_density > 0.0
                    && rng.gen_bool(clutter_density.clamp(0.0, 1.0) as f64)
                {
                    let clutter_idx = *proxy_cache.entry("clutter_lamp".to_string()).or_insert_with(|| {
                        let c = box_mesh("clutter_prop", [-0.10, 0.0, -0.10], [0.10, 0.28, 0.10], mat_clutter);
                        scene.add_mesh(c)
                    });
                    let ox = rng.gen_range(-0.2..0.2) * item.extents[0];
                    let oz = rng.gen_range(-0.2..0.2) * item.extents[2];
                    scene.add_node(SceneNode {
                        id: format!("{}_{}_clutter", ctx.node_id, item.item_id),
                        parent: Some(room_node_idx),
                        name: format!("{}_clutter", item.item_id),
                        transform: Transform::from_translation([
                            item.position[0] + ox,
                            top_y + 0.04,
                            item.position[2] + oz,
                        ]),
                        payload: NodePayload::Mesh(clutter_idx),
                        tags: BTreeMap::from([("role".to_string(), "clutter".to_string())]),
                        sockets: vec![],
                    });
                }
            }
        }

        scene.finalize();

        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

/// Builds recognizable multi-part procedural proxy geometry for common furniture categories
/// (used in headless mode or when no host AssetCatalog entry matches).
fn build_furniture_proxy(category: &str, ext: [f32; 3], mat_wood: u32, mat_fabric: u32) -> MeshData {
    let hw = ext[0] * 0.5;
    let h = ext[1];
    let hd = ext[2] * 0.5;

    match category {
        "sofa" | "armchair" => {
            let seat = box_mesh("seat", [-hw, 0.0, -hd], [hw, h * 0.45, hd], mat_fabric);
            let back = box_mesh("back", [-hw, h * 0.45, -hd], [hw, h, -hd + 0.22], mat_fabric);
            let arm_l = box_mesh("arm_l", [-hw, h * 0.45, -hd], [-hw + 0.16, h * 0.72, hd], mat_fabric);
            let arm_r = box_mesh("arm_r", [hw - 0.16, h * 0.45, -hd], [hw, h * 0.72, hd], mat_fabric);
            merge_meshes(format!("proxy_{category}"), &[&seat, &back, &arm_l, &arm_r])
        }
        "bed" => {
            let frame = box_mesh("frame", [-hw, 0.0, -hd], [hw, h * 0.35, hd], mat_wood);
            let mattress = box_mesh("mattress", [-hw + 0.05, h * 0.35, -hd + 0.05], [hw - 0.05, h * 0.82, hd - 0.05], mat_fabric);
            let headboard = box_mesh("head", [-hw, h * 0.35, -hd], [hw, h * 1.45, -hd + 0.12], mat_wood);
            merge_meshes("proxy_bed", &[&frame, &mattress, &headboard])
        }
        "dining_table" | "coffee_table" | "desk" | "side_table" => {
            let top = box_mesh("top", [-hw, h - 0.07, -hd], [hw, h, hd], mat_wood);
            let lw = 0.07f32;
            let l1 = box_mesh("l1", [-hw + 0.04, 0.0, -hd + 0.04], [-hw + 0.04 + lw, h - 0.07, -hd + 0.04 + lw], mat_wood);
            let l2 = box_mesh("l2", [hw - 0.04 - lw, 0.0, -hd + 0.04], [hw - 0.04, h - 0.07, -hd + 0.04 + lw], mat_wood);
            let l3 = box_mesh("l3", [-hw + 0.04, 0.0, hd - 0.04 - lw], [-hw + 0.04 + lw, h - 0.07, hd - 0.04], mat_wood);
            let l4 = box_mesh("l4", [hw - 0.04 - lw, 0.0, hd - 0.04 - lw], [hw - 0.04, h - 0.07, hd - 0.04], mat_wood);
            merge_meshes(format!("proxy_{category}"), &[&top, &l1, &l2, &l3, &l4])
        }
        "chair" => {
            let seat = box_mesh("seat", [-hw, h * 0.45, -hd], [hw, h * 0.52, hd], mat_wood);
            let back = box_mesh("back", [-hw, h * 0.52, -hd], [hw, h, -hd + 0.07], mat_wood);
            let base = box_mesh("legs", [-hw + 0.05, 0.0, -hd + 0.05], [hw - 0.05, h * 0.45, hd - 0.05], mat_wood);
            merge_meshes("proxy_chair", &[&seat, &back, &base])
        }
        _ => box_mesh(format!("proxy_{category}"), [-hw, 0.0, -hd], [hw, h, hd], mat_wood),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_core::CancelToken;
    use da_schema::{AssetCatalog, AssetCatalogEntry};
    use da_stdlib::SeedStream;

    #[test]
    fn room_matches_host_asset_catalog_when_provided() {
        let generator = RoomGenerator;
        let catalog = Arc::new(AssetCatalog {
            schema_version: "1.0.0".to_string(),
            host: "daz".to_string(),
            assets: vec![AssetCatalogEntry {
                uri: "daz://Props/Living/RusticSofa.duf".to_string(),
                name: "RusticSofa".to_string(),
                tags: vec!["furniture".to_string(), "sofa".to_string(), "living".to_string()],
                bounds_min: [-1.0, 0.0, -0.45],
                bounds_max: [1.0, 0.82, 0.45],
                pivot: [0.0, 0.0, 0.0],
                forward_axis: None,
                metadata: BTreeMap::new(),
            }],
            tags: Vec::new(),
        });

        let mut inputs = PortMap::new();
        inputs.insert_single("asset_catalog", PortData::AssetCatalog(catalog));
        let ctx = ExecutionContext {
            node_id: "room_test".to_string(),
            seed: SeedStream::from_u64(42),
            lod: 0,
            cancel: CancelToken::new(),
            progress: None,
        };
        let out = generator.generate(&inputs, &BTreeMap::new(), &ctx).unwrap();
        let scene = out.get_scene("scene").unwrap();
        scene.validate().unwrap();
        assert!(
            scene
                .asset_refs
                .iter()
                .any(|a| a.uri == "daz://Props/Living/RusticSofa.duf"),
            "Expected RoomGenerator to bind matching AssetCatalog URI"
        );
    }
}
