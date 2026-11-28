use std::collections::BTreeMap;
use std::sync::Arc;

use glam::Quat;
use da_ir::{
    EdgeCrease, HeightfieldData, InstanceBatch, InstancePrototype, MaterialDef, NodePayload,
    SceneIr, SceneNode, SocketDef, SubdHint, Transform,
};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec,
};
use da_stdlib::{box_mesh, fbm_2d, grid_mesh, merge_meshes};
use rand::Rng;

use crate::engine::CoreError;
use crate::generator::{ExecutionContext, Generator};
use crate::port::{PortData, PortMap};

/// Registers all built-in Phase 0 verification & reference demo generators.
pub fn builtin_generators() -> Vec<Arc<dyn Generator>> {
    vec![
        Arc::new(CanonicalFixtureGenerator),
        Arc::new(HeightfieldDemoGenerator),
        Arc::new(BoxScatterGenerator),
    ]
}

/// Asymmetric canonical verification fixture:
/// - 1m x 2m x 3m L-shaped structure distinguishing +X (red), +Y (green), -Z (blue)
/// - SubD-hinted cube with edge creases
/// - Rotated `InstanceBatch` of marker pillars
pub struct CanonicalFixtureGenerator;

impl Generator for CanonicalFixtureGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.test.canonical_fixture".to_string(),
            version: "0.1.0".to_string(),
            name: "Canonical Orientation Fixture".to_string(),
            category: "Testing/Fixtures".to_string(),
            description: Some(
                "Asymmetric coordinate, scale, winding, SubD, and instancing verification fixture."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::Builtin,
                entry: None,
            },
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Asymmetric fixture Scene IR".to_string()),
            }],
            parameters: vec![
                ParamSpec {
                    id: "scale".to_string(),
                    label: "Uniform Scale".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(1.0),
                    min: Some(0.1),
                    max: Some(10.0),
                    step: Some(0.1),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Fixture".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "instance_count".to_string(),
                    label: "Pillar Instances".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(3),
                    min: Some(1.0),
                    max: Some(32.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Fixture".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let s = params
            .get("scale")
            .and_then(ParamValue::as_f64)
            .unwrap_or(1.0) as f32;
        let inst_count = params
            .get("instance_count")
            .and_then(ParamValue::as_i64)
            .unwrap_or(3)
            .max(1) as usize;

        let mut scene = SceneIr::new();
        let mat_base = scene.add_material(MaterialDef {
            slot_name: "fixture_base_grey".to_string(),
            base_color: [0.75, 0.75, 0.78, 1.0],
            roughness: 0.6,
            ..Default::default()
        });
        let mat_x = scene.add_material(MaterialDef {
            slot_name: "fixture_axis_x_red".to_string(),
            base_color: [0.85, 0.15, 0.15, 1.0],
            roughness: 0.4,
            ..Default::default()
        });
        let mat_y = scene.add_material(MaterialDef {
            slot_name: "fixture_axis_y_green".to_string(),
            base_color: [0.15, 0.80, 0.25, 1.0],
            roughness: 0.4,
            ..Default::default()
        });
        let mat_z = scene.add_material(MaterialDef {
            slot_name: "fixture_axis_negz_blue".to_string(),
            base_color: [0.15, 0.35, 0.90, 1.0],
            roughness: 0.4,
            ..Default::default()
        });

        // Asymmetric L-shape: base slab, +X arm (red), +Y tower (green), -Z forward nose (blue).
        let base_slab = box_mesh("base", [0.0, 0.0, -3.0 * s], [s, 0.4 * s, 0.0], mat_base);
        let x_arm = box_mesh("x_arm", [s, 0.0, -s], [2.0 * s, 0.4 * s, 0.0], mat_x);
        let y_tower = box_mesh(
            "y_tower",
            [0.0, 0.4 * s, -0.8 * s],
            [0.8 * s, 2.0 * s, 0.0],
            mat_y,
        );
        let neg_z_nose = box_mesh(
            "neg_z_nose",
            [0.2 * s, 0.4 * s, -3.0 * s],
            [0.8 * s, 0.9 * s, -2.2 * s],
            mat_z,
        );
        let l_mesh = merge_meshes(
            "canonical_l_structure",
            &[&base_slab, &x_arm, &y_tower, &neg_z_nose],
        );
        let l_mesh_idx = scene.add_mesh(l_mesh);

        // SubD-hinted cube with edge creases.
        let mut subd_cube = box_mesh(
            "subd_cube",
            [-0.4 * s, 0.0, -0.4 * s],
            [0.4 * s, 0.8 * s, 0.4 * s],
            mat_y,
        );
        subd_cube.subd_hint = SubdHint::CatmullClark { level: 2 };
        subd_cube.edge_creases.push(EdgeCrease {
            v0: 0,
            v1: 1,
            weight: 0.75,
        });
        let subd_idx = scene.add_mesh(subd_cube);

        // Pillar prototype for InstanceBatch.
        let pillar = box_mesh(
            "pillar_proto",
            [-0.12 * s, 0.0, -0.12 * s],
            [0.12 * s, 1.2 * s, 0.12 * s],
            mat_z,
        );
        let pillar_idx = scene.add_mesh(pillar);

        let mut batch = InstanceBatch {
            id: format!("{}_pillars", ctx.node_id),
            prototype: InstancePrototype::Mesh(pillar_idx),
            translations: Vec::with_capacity(inst_count),
            rotations_xyzw: Vec::with_capacity(inst_count),
            scales: Vec::with_capacity(inst_count),
            per_instance_seed: Vec::with_capacity(inst_count),
            per_instance_tint: None,
        };
        for i in 0..inst_count {
            let elem_seed = ctx.seed.derive_u64(i as u64);
            let angle = (i as f32) * 0.55;
            let q = Quat::from_rotation_y(angle);
            batch.push_transform(
                Transform {
                    translation: [(2.6 + i as f32 * 0.75) * s, 0.0, -1.5 * s],
                    rotation_xyzw: q.to_array(),
                    scale: [1.0, 0.8 + 0.25 * (i as f32), 1.0],
                },
                elem_seed.as_u32(),
            );
        }
        let batch_idx = scene.instance_batches.len() as u32;
        scene.instance_batches.push(batch);

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_root", ctx.node_id),
            parent: None,
            name: "CanonicalFixtureRoot".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::None,
            tags: BTreeMap::from([("fixture".to_string(), "canonical".to_string())]),
            sockets: vec![SocketDef {
                name: "top_mount".to_string(),
                transform: Transform::from_translation([0.4 * s, 2.0 * s, -0.4 * s]),
                tags: BTreeMap::new(),
            }],
        });
        scene.add_node(SceneNode {
            id: format!("{}_l_structure", ctx.node_id),
            parent: Some(root_idx),
            name: "AsymmetricLStructure".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(l_mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "orientation_reference".to_string())]),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: format!("{}_subd_cube", ctx.node_id),
            parent: Some(root_idx),
            name: "SubDCube".to_string(),
            transform: Transform::from_translation([-1.4 * s, 0.0, -s]),
            payload: NodePayload::Mesh(subd_idx),
            tags: BTreeMap::from([("role".to_string(), "subd_reference".to_string())]),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: format!("{}_pillar_instances", ctx.node_id),
            parent: Some(root_idx),
            name: "PillarInstances".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(batch_idx),
            tags: BTreeMap::from([("role".to_string(), "instance_reference".to_string())]),
            sockets: vec![],
        });

        scene.finalize();

        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

/// Lightweight Phase 0 FBM heightfield generator used to test DAG composition & L1 caching.
pub struct HeightfieldDemoGenerator;

impl Generator for HeightfieldDemoGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.test.heightfield_demo".to_string(),
            version: "0.1.0".to_string(),
            name: "Heightfield Demo Generator".to_string(),
            category: "Testing/Fixtures".to_string(),
            description: Some("Generates a deterministic FBM heightfield and quad terrain mesh.".to_string()),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![
                OutputPortSpec {
                    name: "heightfield".to_string(),
                    port_type: PortType::Heightfield,
                    description: None,
                },
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: None,
                },
            ],
            parameters: vec![
                ParamSpec {
                    id: "size".to_string(),
                    label: "Size".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(32.0),
                    min: Some(4.0),
                    max: Some(512.0),
                    step: Some(1.0),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Terrain".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "resolution".to_string(),
                    label: "Resolution".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(33),
                    min: Some(4.0),
                    max: Some(513.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Terrain".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "amplitude".to_string(),
                    label: "Amplitude".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(6.0),
                    min: Some(0.0),
                    max: Some(100.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Terrain".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let size = params
            .get("size")
            .and_then(ParamValue::as_f64)
            .unwrap_or(32.0) as f32;
        let res = params
            .get("resolution")
            .and_then(ParamValue::as_i64)
            .unwrap_or(33)
            .clamp(2, 513) as u32;
        let amp = params
            .get("amplitude")
            .and_then(ParamValue::as_f64)
            .unwrap_or(6.0) as f32;

        let noise_seed = ctx.seed.derive_str("fbm").as_u64();
        let mut heights = Vec::with_capacity((res * res) as usize);
        for iz in 0..res {
            if ctx.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let z = (iz as f32 / (res - 1) as f32) * size;
            for ix in 0..res {
                let x = (ix as f32 / (res - 1) as f32) * size;
                let n = fbm_2d(x as f64 * 0.06, z as f64 * 0.06, noise_seed, 4, 2.0, 0.5);
                heights.push((n as f32 * 0.5 + 0.5) * amp);
            }
        }

        let hf = Arc::new(HeightfieldData {
            id: format!("{}_hf", ctx.node_id),
            width: res,
            depth: res,
            world_size_xz: [size, size],
            origin: [0.0, 0.0, 0.0],
            heights,
            masks: BTreeMap::new(),
            tags: Vec::new(),
        });

        let mut scene = SceneIr::new();
        let mat_idx = scene.add_material(MaterialDef {
            slot_name: "terrain_grass".to_string(),
            base_color: [0.28, 0.48, 0.22, 1.0],
            roughness: 0.85,
            ..Default::default()
        });
        let mesh = grid_mesh(
            format!("{}_mesh", ctx.node_id),
            size,
            size,
            res - 1,
            res - 1,
            |x, z| hf.sample_height(x, z),
            mat_idx,
        );
        let mesh_idx = scene.add_mesh(mesh);
        scene.heightfields.push((*hf).clone());
        scene.add_node(SceneNode {
            id: format!("{}_terrain", ctx.node_id),
            parent: None,
            name: "DemoTerrain".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "terrain".to_string())]),
            sockets: vec![],
        });
        scene.finalize();

        let mut out = PortMap::new();
        out.insert_single("heightfield", PortData::Heightfield(hf));
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

/// Scatters instanced boxes onto an optional incoming `Heightfield` surface.
pub struct BoxScatterGenerator;

impl Generator for BoxScatterGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.test.box_scatter".to_string(),
            version: "0.1.0".to_string(),
            name: "Terrain Box Scatter".to_string(),
            category: "Testing/Fixtures".to_string(),
            description: Some("Scatters instanced crate boxes seated on an optional heightfield.".to_string()),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "terrain".to_string(),
                port_type: PortType::Heightfield,
                required: false,
                cardinality: PortCardinality::Single,
                description: Some("Optional heightfield to seat instances onto".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: None,
            }],
            parameters: vec![
                ParamSpec {
                    id: "count".to_string(),
                    label: "Instance Count".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(12),
                    min: Some(1.0),
                    max: Some(1000.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Scatter".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "box_size".to_string(),
                    label: "Box Size".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(1.0),
                    min: Some(0.1),
                    max: Some(10.0),
                    step: Some(0.1),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Scatter".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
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
        let count = params
            .get("count")
            .and_then(ParamValue::as_i64)
            .unwrap_or(12)
            .clamp(1, 1000) as usize;
        let box_size = params
            .get("box_size")
            .and_then(ParamValue::as_f64)
            .unwrap_or(1.0) as f32;
        let terrain = inputs.get_heightfield("terrain");

        let (area_x, area_z, origin_x, origin_z) = if let Some(hf) = terrain {
            (hf.world_size_xz[0], hf.world_size_xz[1], hf.origin[0], hf.origin[2])
        } else {
            (20.0, 20.0, 0.0, 0.0)
        };

        let mut scene = SceneIr::new();
        let mat_idx = scene.add_material(MaterialDef {
            slot_name: "crate_wood".to_string(),
            base_color: [0.62, 0.42, 0.22, 1.0],
            roughness: 0.75,
            ..Default::default()
        });
        let half = box_size * 0.5;
        let proto = box_mesh(
            format!("{}_crate_proto", ctx.node_id),
            [-half, 0.0, -half],
            [half, box_size, half],
            mat_idx,
        );
        let proto_idx = scene.add_mesh(proto);

        let mut batch = InstanceBatch {
            id: format!("{}_crates", ctx.node_id),
            prototype: InstancePrototype::Mesh(proto_idx),
            translations: Vec::with_capacity(count),
            rotations_xyzw: Vec::with_capacity(count),
            scales: Vec::with_capacity(count),
            per_instance_seed: Vec::with_capacity(count),
            per_instance_tint: None,
        };

        for i in 0..count {
            let elem_seed = ctx.seed.derive_u64(i as u64);
            let mut rng = elem_seed.into_rng();
            let x = origin_x + rng.gen_range(0.05..0.95) * area_x;
            let z = origin_z + rng.gen_range(0.05..0.95) * area_z;
            let y = terrain.map(|hf| hf.sample_height(x, z)).unwrap_or(0.0);
            let yaw = rng.gen_range(0.0..std::f32::consts::TAU);
            let sc = rng.gen_range(0.75..1.35);
            batch.push_transform(
                Transform {
                    translation: [x, y, z],
                    rotation_xyzw: Quat::from_rotation_y(yaw).to_array(),
                    scale: [sc, sc, sc],
                },
                elem_seed.as_u32(),
            );
        }

        let batch_idx = scene.instance_batches.len() as u32;
        scene.instance_batches.push(batch);
        scene.add_node(SceneNode {
            id: format!("{}_scatter_root", ctx.node_id),
            parent: None,
            name: "ScatteredCrates".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(batch_idx),
            tags: BTreeMap::from([("role".to_string(), "scatter".to_string())]),
            sockets: vec![],
        });
        scene.finalize();

        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}
