//! Reference Modular Building Generator (`com.da.building.modular`).
//!
//! Generates a terrain-seated multi-story architectural structure with a stone
//! foundation skirt, quad exterior walls, configurable roof style (`gable`, `hip`,
//! `flat`), front entrance door assembly, modular instanced windows (`InstanceBatch`),
//! and semantic interior/exterior sockets + exclusion footprint for downstream generators.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::Quat;
use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_ir::{
    FloorplanGraphData, InstanceBatch, InstancePrototype, MaterialDef, MeshData, NodePayload,
    SceneIr, SceneNode, SocketDef, Transform, UvSet,
};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec, VisibleWhen,
};
use da_stdlib::{box_mesh, compute_vertex_normals, merge_meshes, subdivide_floor_rooms};

pub struct BuildingGenerator;

impl Generator for BuildingGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.building.modular".to_string(),
            version: "0.1.0".to_string(),
            name: "Modular Building Generator".to_string(),
            category: "Architecture/Buildings".to_string(),
            description: Some(
                "Generates a terrain-adapted modular building shell with gable/hip/flat roofs and instanced windows."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::Builtin,
                entry: None,
            },
            capabilities: vec!["IBuildingShell".to_string()],
            inputs: vec![
                InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional heightfield used to seat the foundation skirt".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "footprint".to_string(),
                    port_type: PortType::Polygon2D,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional 2D footprint polygon overriding width/depth".to_string()),
                    default_param: None,
                    fallback_params: vec![
                        "pos_x".to_string(),
                        "pos_z".to_string(),
                        "width".to_string(),
                        "depth".to_string(),
                    ],
                },
            ],
            outputs: vec![
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: Some("Building shell, roof, door, and instanced windows".to_string()),
                },
                OutputPortSpec {
                    name: "floorplan".to_string(),
                    port_type: PortType::FloorplanGraph,
                    description: Some("Subdivided interior room volumes & door portals for Room generators".to_string()),
                },
                OutputPortSpec {
                    name: "exclusion_mask".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("2D building footprint polygon for vegetation exclusion".to_string()),
                },
            ],
            parameters: vec![
                ParamSpec {
                    id: "pos_x".to_string(),
                    label: "Site X".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.0),
                    min: Some(-2048.0),
                    max: Some(2048.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Placement".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "pos_z".to_string(),
                    label: "Site Z".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.0),
                    min: Some(-2048.0),
                    max: Some(2048.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Placement".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "width".to_string(),
                    label: "Width (X)".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(10.0),
                    min: Some(3.0),
                    max: Some(60.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Structure".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "depth".to_string(),
                    label: "Depth (Z)".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(8.0),
                    min: Some(3.0),
                    max: Some(60.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Structure".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "floors".to_string(),
                    label: "Floor Count".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(2),
                    min: Some(1.0),
                    max: Some(12.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Structure".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "floor_height".to_string(),
                    label: "Floor Height".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(3.0),
                    min: Some(2.2),
                    max: Some(6.0),
                    step: Some(0.1),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Structure".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "roof_style".to_string(),
                    label: "Roof Style".to_string(),
                    param_type: ParamType::Enum,
                    default: ParamValue::String("gable".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    unit: None,
                    options: vec!["gable".to_string(), "hip".to_string(), "flat".to_string()],
                    group: Some("Roof".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "roof_pitch_deg".to_string(),
                    label: "Roof Pitch".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(32.0),
                    min: Some(10.0),
                    max: Some(60.0),
                    step: Some(1.0),
                    unit: Some("degrees".to_string()),
                    options: vec![],
                    group: Some("Roof".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: Some(VisibleWhen {
                        param: "roof_style".to_string(),
                        eq: None,
                        ne: Some(ParamValue::String("flat".to_string())),
                        one_of: None,
                        gt: None,
                        lt: None,
                    }),
                    advanced: true,
                },
                ParamSpec {
                    id: "roof_overhang".to_string(),
                    label: "Roof Overhang".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.45),
                    min: Some(0.0),
                    max: Some(1.5),
                    step: Some(0.05),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Roof".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "window_spacing".to_string(),
                    label: "Window Spacing".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(2.6),
                    min: Some(1.5),
                    max: Some(8.0),
                    step: Some(0.1),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Facade".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "wall_material".to_string(),
                    label: "Wall Material Slot".to_string(),
                    param_type: ParamType::MaterialRef,
                    default: ParamValue::String("building_plaster_wall".to_string()),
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
                ParamSpec {
                    id: "roof_material".to_string(),
                    label: "Roof Material Slot".to_string(),
                    param_type: ParamType::MaterialRef,
                    default: ParamValue::String("building_roof_tile".to_string()),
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
        let mut site_x = get_f32(params, "pos_x", 0.0);
        let mut site_z = get_f32(params, "pos_z", 0.0);
        let mut width = get_f32(params, "width", 10.0).max(3.0);
        let mut depth = get_f32(params, "depth", 8.0).max(3.0);
        let floors = get_i64(params, "floors", 2).clamp(1, 12) as usize;
        let floor_h = get_f32(params, "floor_height", 3.0).max(2.2);
        let roof_style = params
            .get("roof_style")
            .and_then(ParamValue::as_str)
            .unwrap_or("gable");
        let roof_pitch_deg = get_f32(params, "roof_pitch_deg", 32.0).clamp(10.0, 60.0);
        let overhang = get_f32(params, "roof_overhang", 0.45).max(0.0);
        let window_spacing = get_f32(params, "window_spacing", 2.6).max(1.5);
        let wall_mat_name = params
            .get("wall_material")
            .and_then(ParamValue::as_str)
            .unwrap_or("building_plaster_wall");
        let roof_mat_name = params
            .get("roof_material")
            .and_then(ParamValue::as_str)
            .unwrap_or("building_roof_tile");

        // Optional Polygon2D footprint overrides placement and extents.
        if let Some(PortData::Polygon2D(poly)) = inputs.get_single("footprint")
            && poly.len() >= 3
        {
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut min_z = f32::INFINITY;
            let mut max_z = f32::NEG_INFINITY;
            for &[px, pz] in poly.iter() {
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_z = min_z.min(pz);
                max_z = max_z.max(pz);
            }
            site_x = 0.5 * (min_x + max_x);
            site_z = 0.5 * (min_z + max_z);
            width = (max_x - min_x).max(3.0);
            depth = (max_z - min_z).max(3.0);
        }

        let hw = width * 0.5;
        let hd = depth * 0.5;

        // Terrain seating: sample the 4 footprint corners + center to compute ground floor Y
        // and foundation skirt depth so the building never floats on slopes.
        let (ground_y, skirt_depth) = if let Some(hf) = inputs.get_heightfield("terrain") {
            let samples = [
                hf.sample_height(site_x, site_z),
                hf.sample_height(site_x - hw, site_z - hd),
                hf.sample_height(site_x + hw, site_z - hd),
                hf.sample_height(site_x - hw, site_z + hd),
                hf.sample_height(site_x + hw, site_z + hd),
            ];
            let min_h = samples.iter().copied().fold(f32::INFINITY, f32::min);
            let max_h = samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let floor0_y = max_h + 0.15;
            let skirt = (floor0_y - min_h + 1.0).max(0.8);
            (floor0_y, skirt)
        } else {
            (0.35, 0.35)
        };

        let mut scene = SceneIr::new();
        let mat_wall = scene.add_material(MaterialDef {
            slot_name: wall_mat_name.to_string(),
            base_color: [0.85, 0.80, 0.72, 1.0],
            roughness: 0.82,
            ..Default::default()
        });
        let mat_roof = scene.add_material(MaterialDef {
            slot_name: roof_mat_name.to_string(),
            base_color: [0.52, 0.22, 0.16, 1.0],
            roughness: 0.72,
            ..Default::default()
        });
        let mat_foundation = scene.add_material(MaterialDef {
            slot_name: "building_stone_foundation".to_string(),
            base_color: [0.46, 0.45, 0.43, 1.0],
            roughness: 0.90,
            ..Default::default()
        });
        let mat_trim = scene.add_material(MaterialDef {
            slot_name: "building_wood_trim".to_string(),
            base_color: [0.34, 0.23, 0.14, 1.0],
            roughness: 0.65,
            ..Default::default()
        });
        let mat_glass = scene.add_material(MaterialDef {
            slot_name: "building_window_glass".to_string(),
            base_color: [0.22, 0.36, 0.48, 0.9],
            metallic: 0.1,
            roughness: 0.08,
            ..Default::default()
        });

        let total_wall_h = floors as f32 * floor_h;

        // 1. Foundation skirt + main building shell + story belt ledges.
        let foundation = box_mesh(
            "foundation",
            [-hw - 0.12, -skirt_depth, -hd - 0.12],
            [hw + 0.12, 0.0, hd + 0.12],
            mat_foundation,
        );
        let wall_body = box_mesh("walls", [-hw, 0.0, -hd], [hw, total_wall_h, hd], mat_wall);

        let mut shell_parts = vec![foundation, wall_body];
        // Architectural floor belt courses between floors.
        for f in 1..floors {
            let by = f as f32 * floor_h;
            shell_parts.push(box_mesh(
                format!("belt_{f}"),
                [-hw - 0.08, by - 0.10, -hd - 0.08],
                [hw + 0.08, by + 0.06, hd + 0.08],
                mat_trim,
            ));
        }

        // Front entrance door (+Z face) + doorstep.
        let door_w = 1.15f32;
        let door_h = 2.15f32;
        shell_parts.push(box_mesh(
            "door_frame",
            [-door_w * 0.5 - 0.1, 0.0, hd - 0.02],
            [door_w * 0.5 + 0.1, door_h + 0.12, hd + 0.12],
            mat_trim,
        ));
        shell_parts.push(box_mesh(
            "door_panel",
            [-door_w * 0.5, 0.0, hd + 0.01],
            [door_w * 0.5, door_h, hd + 0.09],
            mat_trim,
        ));
        shell_parts.push(box_mesh(
            "door_step",
            [-door_w * 0.7, -0.25, hd],
            [door_w * 0.7, 0.02, hd + 0.75],
            mat_foundation,
        ));

        let part_refs: Vec<&MeshData> = shell_parts.iter().collect();
        let shell_mesh = merge_meshes(format!("{}_shell", ctx.node_id), &part_refs);
        let shell_mesh_idx = scene.add_mesh(shell_mesh);

        // 2. Roof geometry (`gable`, `hip`, or `flat`).
        let roof_mesh = build_roof_mesh(
            format!("{}_roof", ctx.node_id),
            width,
            depth,
            total_wall_h,
            roof_style,
            roof_pitch_deg,
            overhang,
            mat_roof,
            mat_wall,
            mat_trim,
        );
        let roof_mesh_idx = scene.add_mesh(roof_mesh);

        // 3. Modular instanced window prototype + per-facade `InstanceBatch`.
        let win_w = 1.05f32;
        let win_h = 1.35f32;
        let win_frame = box_mesh(
            "win_frame",
            [-win_w * 0.5 - 0.07, -win_h * 0.5 - 0.07, -0.04],
            [win_w * 0.5 + 0.07, win_h * 0.5 + 0.07, 0.08],
            mat_trim,
        );
        let win_sill = box_mesh(
            "win_sill",
            [-win_w * 0.5 - 0.12, -win_h * 0.5 - 0.12, -0.02],
            [win_w * 0.5 + 0.12, -win_h * 0.5 - 0.03, 0.16],
            mat_foundation,
        );
        let win_pane = box_mesh(
            "win_pane",
            [-win_w * 0.5, -win_h * 0.5, 0.01],
            [win_w * 0.5, win_h * 0.5, 0.09],
            mat_glass,
        );
        let win_proto = merge_meshes(
            format!("{}_window_proto", ctx.node_id),
            &[&win_frame, &win_sill, &win_pane],
        );
        let win_proto_idx = scene.add_mesh(win_proto);

        let mut win_batch = InstanceBatch {
            id: format!("{}_windows", ctx.node_id),
            prototype: InstancePrototype::Mesh(win_proto_idx),
            translations: Vec::new(),
            rotations_xyzw: Vec::new(),
            scales: Vec::new(),
            per_instance_seed: Vec::new(),
            per_instance_tint: None,
        };

        let mut win_idx = 0u64;
        for f in 0..floors {
            let cy = f as f32 * floor_h + floor_h * 0.54;
            // Front (+Z) and Back (-Z) walls.
            let cols_x = ((width - 1.6) / window_spacing).floor().max(1.0) as usize;
            for c in 0..cols_x {
                let t = (c as f32 + 0.5) / cols_x as f32;
                let wx = -hw + 0.8 + t * (width - 1.6);
                // Front wall (+Z): skip ground-floor center door zone.
                if !(f == 0 && wx.abs() < door_w * 0.95) {
                    win_batch.push_transform(
                        Transform {
                            translation: [wx, cy, hd],
                            rotation_xyzw: Quat::IDENTITY.to_array(),
                            scale: [1.0, 1.0, 1.0],
                        },
                        ctx.seed.derive_u64(win_idx).as_u32(),
                    );
                    win_idx += 1;
                }
                // Back wall (-Z).
                win_batch.push_transform(
                    Transform {
                        translation: [wx, cy, -hd],
                        rotation_xyzw: Quat::from_rotation_y(std::f32::consts::PI).to_array(),
                        scale: [1.0, 1.0, 1.0],
                    },
                    ctx.seed.derive_u64(win_idx).as_u32(),
                );
                win_idx += 1;
            }

            // Right (+X) and Left (-X) walls.
            let cols_z = ((depth - 1.6) / window_spacing).floor().max(1.0) as usize;
            for c in 0..cols_z {
                let t = (c as f32 + 0.5) / cols_z as f32;
                let wz = -hd + 0.8 + t * (depth - 1.6);
                win_batch.push_transform(
                    Transform {
                        translation: [hw, cy, wz],
                        rotation_xyzw: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array(),
                        scale: [1.0, 1.0, 1.0],
                    },
                    ctx.seed.derive_u64(win_idx).as_u32(),
                );
                win_idx += 1;

                win_batch.push_transform(
                    Transform {
                        translation: [-hw, cy, wz],
                        rotation_xyzw: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)
                            .to_array(),
                        scale: [1.0, 1.0, 1.0],
                    },
                    ctx.seed.derive_u64(win_idx).as_u32(),
                );
                win_idx += 1;
            }
        }

        let win_batch_idx = scene.instance_batches.len() as u32;
        scene.instance_batches.push(win_batch);

        // Build scene hierarchy with semantic sockets.
        let mut sockets = vec![SocketDef {
            name: "front_door".to_string(),
            transform: Transform::from_translation([0.0, 0.0, hd]),
            tags: BTreeMap::from([("portal".to_string(), "entrance".to_string())]),
        }];
        for f in 0..floors {
            sockets.push(SocketDef {
                name: format!("floor_{f}_center"),
                transform: Transform::from_translation([0.0, f as f32 * floor_h, 0.0]),
                tags: BTreeMap::from([("floor".to_string(), f.to_string())]),
            });
        }

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_root", ctx.node_id),
            parent: None,
            name: "Building".to_string(),
            transform: Transform::from_translation([site_x, ground_y, site_z]),
            payload: NodePayload::None,
            tags: BTreeMap::from([
                ("domain".to_string(), "building".to_string()),
                ("roof_style".to_string(), roof_style.to_string()),
            ]),
            sockets,
        });
        scene.add_node(SceneNode {
            id: format!("{}_shell", ctx.node_id),
            parent: Some(root_idx),
            name: "BuildingShell".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(shell_mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "structure".to_string())]),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: format!("{}_roof", ctx.node_id),
            parent: Some(root_idx),
            name: "BuildingRoof".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(roof_mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "roof".to_string())]),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: format!("{}_windows", ctx.node_id),
            parent: Some(root_idx),
            name: "BuildingWindows".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(win_batch_idx),
            tags: BTreeMap::from([("role".to_string(), "windows".to_string())]),
            sockets: vec![],
        });

        scene.finalize();

        // Emit interior floorplan rooms for downstream Room/Interior generators.
        let mut rooms = Vec::new();
        let wall_thickness = 0.35f32;
        for f in 0..floors {
            let mut floor_rng = ctx.seed.derive_str("floorplan").derive_u64(f as u64).into_rng();
            rooms.extend(subdivide_floor_rooms(
                f as u32,
                f as f32 * floor_h,
                floor_h - 0.15,
                (width - wall_thickness * 2.0).max(2.0),
                (depth - wall_thickness * 2.0).max(2.0),
                &mut floor_rng,
            ));
        }
        let floorplan = Arc::new(FloorplanGraphData {
            id: format!("{}_floorplan", ctx.node_id),
            world_origin: [site_x, ground_y, site_z],
            rooms,
            tags: Vec::new(),
        });

        // Emit world-space exclusion polygon (footprint + 1m clearance margin).
        let margin = 1.0f32;
        let exclusion = Arc::new(da_ir::Polygon2DData::new(vec![
            [site_x - hw - margin, site_z - hd - margin],
            [site_x + hw + margin, site_z - hd - margin],
            [site_x + hw + margin, site_z + hd + margin],
            [site_x - hw - margin, site_z + hd + margin],
        ]));

        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        out.insert_single("floorplan", PortData::FloorplanGraph(floorplan));
        out.insert_single("exclusion_mask", PortData::Polygon2D(exclusion));
        Ok(out)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_roof_mesh(
    id: String,
    width: f32,
    depth: f32,
    eave_y: f32,
    roof_style: &str,
    pitch_deg: f32,
    overhang: f32,
    mat_roof: u32,
    mat_wall: u32,
    mat_trim: u32,
) -> MeshData {
    let hw = width * 0.5;
    let hd = depth * 0.5;

    if roof_style == "flat" {
        let slab = box_mesh(
            "flat_slab",
            [-hw - overhang * 0.5, eave_y, -hd - overhang * 0.5],
            [hw + overhang * 0.5, eave_y + 0.35, hd + overhang * 0.5],
            mat_roof,
        );
        let parapet_n = box_mesh(
            "parapet_n",
            [-hw, eave_y + 0.35, -hd],
            [hw, eave_y + 0.95, -hd + 0.25],
            mat_trim,
        );
        let parapet_s = box_mesh(
            "parapet_s",
            [-hw, eave_y + 0.35, hd - 0.25],
            [hw, eave_y + 0.95, hd],
            mat_trim,
        );
        let parapet_w = box_mesh(
            "parapet_w",
            [-hw, eave_y + 0.35, -hd + 0.25],
            [-hw + 0.25, eave_y + 0.95, hd - 0.25],
            mat_trim,
        );
        let parapet_e = box_mesh(
            "parapet_e",
            [hw - 0.25, eave_y + 0.35, -hd + 0.25],
            [hw, eave_y + 0.95, hd - 0.25],
            mat_trim,
        );
        return merge_meshes(
            id,
            &[&slab, &parapet_n, &parapet_s, &parapet_w, &parapet_e],
        );
    }

    let oh_w = hw + overhang;
    let oh_d = hd + overhang;
    let ridge_h = (oh_d * pitch_deg.to_radians().tan()).clamp(0.6, 8.0);
    let peak_y = eave_y + ridge_h;

    if roof_style == "hip" {
        // Hip roof ridge runs along X (or shrinks to a pyramid peak if width <= depth).
        let ridge_half_x = (oh_w - oh_d * 0.65).max(0.05);
        let p0 = [-oh_w, eave_y, oh_d]; // front-left
        let p1 = [oh_w, eave_y, oh_d]; // front-right
        let p2 = [oh_w, eave_y, -oh_d]; // back-right
        let p3 = [-oh_w, eave_y, -oh_d]; // back-left
        let r0 = [-ridge_half_x, peak_y, 0.0];
        let r1 = [ridge_half_x, peak_y, 0.0];

        let mut mesh = MeshData {
            id,
            positions: vec![p0, p1, p2, p3, r0, r1],
            uv_sets: vec![UvSet {
                name: "UVMap".to_string(),
                coords: vec![
                    [0.0, 0.0],
                    [1.0, 0.0],
                    [1.0, 1.0],
                    [0.0, 1.0],
                    [0.25, 0.5],
                    [0.75, 0.5],
                ],
            }],
            face_vertex_counts: vec![4, 4, 3, 3, 4],
            face_vertex_indices: vec![
                0, 1, 5, 4, // Front slope (+Z)
                2, 3, 4, 5, // Back slope (-Z)
                1, 2, 5, // Right hip (+X)
                3, 0, 4, // Left hip (-X)
                0, 3, 2, 1, // Bottom soffit
            ],
            face_material_indices: vec![mat_roof, mat_roof, mat_roof, mat_roof, mat_trim],
            ..Default::default()
        };
        compute_vertex_normals(&mut mesh);
        return mesh;
    }

    // Default: Gable roof with overhang slopes + solid gable end triangles.
    let p0 = [-oh_w, eave_y, oh_d];
    let p1 = [oh_w, eave_y, oh_d];
    let p2 = [oh_w, eave_y, -oh_d];
    let p3 = [-oh_w, eave_y, -oh_d];
    let r0 = [-oh_w, peak_y, 0.0];
    let r1 = [oh_w, peak_y, 0.0];

    // Gable wall infill triangles flush with walls (+X/-X).
    let gw_p0 = [hw, eave_y, hd];
    let gw_p1 = [hw, eave_y, -hd];
    let gw_pk = [hw, eave_y + (hd * pitch_deg.to_radians().tan()).min(ridge_h), 0.0];
    let gw_l0 = [-hw, eave_y, -hd];
    let gw_l1 = [-hw, eave_y, hd];
    let gw_lk = [-hw, eave_y + (hd * pitch_deg.to_radians().tan()).min(ridge_h), 0.0];

    let mut mesh = MeshData {
        id,
        positions: vec![p0, p1, p2, p3, r0, r1, gw_p0, gw_p1, gw_pk, gw_l0, gw_l1, gw_lk],
        uv_sets: vec![UvSet {
            name: "UVMap".to_string(),
            coords: vec![
                [0.0, 0.0],
                [1.0, 0.0],
                [1.0, 1.0],
                [0.0, 1.0],
                [0.0, 0.5],
                [1.0, 0.5],
                [0.0, 0.0],
                [1.0, 0.0],
                [0.5, 1.0],
                [0.0, 0.0],
                [1.0, 0.0],
                [0.5, 1.0],
            ],
        }],
        face_vertex_counts: vec![4, 4, 4, 3, 3],
        face_vertex_indices: vec![
            0, 1, 5, 4, // Front slope (+Z)
            2, 3, 4, 5, // Back slope (-Z)
            0, 3, 2, 1, // Bottom soffit
            6, 7, 8, // +X gable triangle
            9, 10, 11, // -X gable triangle
        ],
        face_material_indices: vec![mat_roof, mat_roof, mat_trim, mat_wall, mat_wall],
        ..Default::default()
    };
    compute_vertex_normals(&mut mesh);
    mesh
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

#[cfg(test)]
mod tests {
    use super::*;
    use da_core::CancelToken;
    use da_ir::HeightfieldData;
    use da_stdlib::SeedStream;

    #[test]
    fn generates_all_roof_styles_and_adapts_to_terrain() {
        let generator = BuildingGenerator;
        let hf = Arc::new(HeightfieldData {
            id: "sloped".to_string(),
            width: 2,
            depth: 2,
            world_size_xz: [100.0, 100.0],
            origin: [-50.0, 0.0, -50.0],
            heights: vec![5.0, 9.0, 5.0, 9.0],
            masks: BTreeMap::new(),
            tags: Vec::new(),
        });
        let mut inputs = PortMap::new();
        inputs.insert_single("terrain", PortData::Heightfield(hf));

        for style in ["gable", "hip", "flat"] {
            let params = BTreeMap::from([
                ("roof_style".to_string(), ParamValue::String(style.to_string())),
                ("floors".to_string(), ParamValue::Int(2)),
            ]);
            let ctx = ExecutionContext {
                node_id: format!("bldg_{style}"),
                seed: SeedStream::from_u64(42),
                lod: 0,
                cancel: CancelToken::new(),
                progress: None,
            };
            let out = generator.generate(&inputs, &params, &ctx).unwrap();
            let scene = out.get_scene("scene").unwrap();
            scene.validate().unwrap();
            assert!(!scene.instance_batches.is_empty());
            assert!(scene.bounds.min[1] < 7.0); // Foundation skirt extends into slope
            assert!(scene.bounds.max[1] > 12.0);
        }
    }
}
