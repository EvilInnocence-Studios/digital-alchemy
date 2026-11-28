//! Reference Landscape Generator (`com.da.landscape.erosion`).
//!
//! Synthesizes multi-octave FBM + ridged multifractal terrain, applies deterministic
//! hydraulic droplet erosion and thermal talus slippage, computes biome splat masks,
//! and emits both a `Heightfield` port (for downstream roads/buildings/plants) and
//! a quad `SceneIR` terrain mesh with optional water plane.

use std::collections::BTreeMap;
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_ir::{
    ColorChannel, HeightfieldData, MaterialDef, MeshData, NodePayload, SceneIr, SceneNode,
    Transform, UvSet,
};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec, VisibleWhen,
};
use da_stdlib::{compute_vertex_normals, fbm_2d, ridged_fbm_2d};
use rand::Rng;

pub struct LandscapeGenerator;

impl Generator for LandscapeGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.landscape.erosion".to_string(),
            version: "0.1.0".to_string(),
            name: "Eroded Landscape Generator".to_string(),
            category: "Environment/Landscape".to_string(),
            description: Some(
                "Generates eroded FBM/ridged terrain heightfields, biome masks, and quad meshes."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::Builtin,
                entry: None,
            },
            capabilities: vec!["ITerrainSurface".to_string()],
            inputs: vec![InputPortSpec {
                name: "guide_curves".to_string(),
                port_type: PortType::CurveSet,
                required: false,
                cardinality: PortCardinality::Single,
                description: Some("Optional guide splines to carve valleys or flatten paths".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![
                OutputPortSpec {
                    name: "heightfield".to_string(),
                    port_type: PortType::Heightfield,
                    description: Some("Canonical elevation grid + biome splat masks".to_string()),
                },
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: Some("Quad terrain mesh + optional water plane".to_string()),
                },
            ],
            parameters: vec![
                ParamSpec {
                    id: "size_x".to_string(),
                    label: "Width (X)".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(128.0),
                    min: Some(8.0),
                    max: Some(4096.0),
                    step: Some(4.0),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Dimensions".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "size_z".to_string(),
                    label: "Depth (Z)".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(128.0),
                    min: Some(8.0),
                    max: Some(4096.0),
                    step: Some(4.0),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Dimensions".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "resolution".to_string(),
                    label: "Grid Resolution".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(65),
                    min: Some(9.0),
                    max: Some(513.0),
                    step: Some(8.0),
                    unit: None,
                    options: vec![],
                    group: Some("Dimensions".to_string()),
                    hint: None,
                    description: Some("Vertices per side (e.g. 65, 129, 257)".to_string()),
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "elevation_scale".to_string(),
                    label: "Elevation Scale".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(24.0),
                    min: Some(0.0),
                    max: Some(500.0),
                    step: Some(1.0),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Terrain Shape".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "frequency".to_string(),
                    label: "Noise Frequency".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.018),
                    min: Some(0.001),
                    max: Some(0.2),
                    step: Some(0.002),
                    unit: None,
                    options: vec![],
                    group: Some("Terrain Shape".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "ridge_blend".to_string(),
                    label: "Mountain Ridge Blend".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.45),
                    min: Some(0.0),
                    max: Some(1.0),
                    step: Some(0.05),
                    unit: None,
                    options: vec![],
                    group: Some("Terrain Shape".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "octaves".to_string(),
                    label: "Noise Octaves".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(5),
                    min: Some(1.0),
                    max: Some(10.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Terrain Shape".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "erosion_iterations".to_string(),
                    label: "Hydraulic Droplets".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(12000),
                    min: Some(0.0),
                    max: Some(250000.0),
                    step: Some(1000.0),
                    unit: None,
                    options: vec![],
                    group: Some("Erosion".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "thermal_passes".to_string(),
                    label: "Thermal Slippage Passes".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(4),
                    min: Some(0.0),
                    max: Some(32.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Erosion".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "generate_water".to_string(),
                    label: "Generate Water Plane".to_string(),
                    param_type: ParamType::Bool,
                    default: ParamValue::Bool(true),
                    min: None,
                    max: None,
                    step: None,
                    unit: None,
                    options: vec![],
                    group: Some("Water & Biomes".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "water_level".to_string(),
                    label: "Water Level".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(4.0),
                    min: Some(-50.0),
                    max: Some(200.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Water & Biomes".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: Some(VisibleWhen {
                        param: "generate_water".to_string(),
                        eq: Some(ParamValue::Bool(true)),
                        ne: None,
                        one_of: None,
                        gt: None,
                        lt: None,
                    }),
                    advanced: true,
                },
                ParamSpec {
                    id: "snow_height".to_string(),
                    label: "Snowline Elevation".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(17.5),
                    min: Some(0.0),
                    max: Some(500.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Water & Biomes".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "cliff_slope".to_string(),
                    label: "Cliff Slope Threshold".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(0.45),
                    min: Some(0.05),
                    max: Some(0.95),
                    step: Some(0.05),
                    unit: None,
                    options: vec![],
                    group: Some("Water & Biomes".to_string()),
                    hint: None,
                    description: Some("1 - normal.y threshold above which faces become rock".to_string()),
                    visible_when: None,
                    advanced: true,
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
        let size_x = get_f32(params, "size_x", 128.0);
        let size_z = get_f32(params, "size_z", 128.0);
        let base_res = get_i64(params, "resolution", 65).clamp(9, 513) as u32;
        // Scale grid resolution down smoothly at higher LODs.
        let res = match ctx.lod {
            0 => base_res,
            1 => ((base_res - 1) / 2 + 1).max(9),
            _ => ((base_res - 1) / 4 + 1).max(9),
        };
        let elev_scale = get_f32(params, "elevation_scale", 24.0);
        let freq = get_f32(params, "frequency", 0.018) as f64;
        let ridge_blend = get_f32(params, "ridge_blend", 0.45).clamp(0.0, 1.0);
        let octaves = get_i64(params, "octaves", 5).clamp(1, 10) as u32;
        let erosion_iters = get_i64(params, "erosion_iterations", 12000).clamp(0, 250_000) as usize;
        let thermal_passes = get_i64(params, "thermal_passes", 4).clamp(0, 32) as usize;
        let generate_water = params
            .get("generate_water")
            .and_then(ParamValue::as_bool)
            .unwrap_or(true);
        let water_level = get_f32(params, "water_level", 4.0);
        let snow_height = get_f32(params, "snow_height", 17.5);
        let cliff_slope = get_f32(params, "cliff_slope", 0.45);

        ctx.report_progress(0.05, "Synthesizing base heightfield");
        let base_seed = ctx.seed.derive_str("base_noise").as_u64();
        let ridge_seed = ctx.seed.derive_str("ridge_noise").as_u64();

        let n = (res * res) as usize;
        let mut heights = vec![0.0f32; n];
        for iz in 0..res {
            if ctx.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let z = (iz as f32 / (res - 1) as f32) * size_z;
            for ix in 0..res {
                let x = (ix as f32 / (res - 1) as f32) * size_x;
                let fbm = (fbm_2d(x as f64 * freq, z as f64 * freq, base_seed, octaves, 2.05, 0.5)
                    * 0.5
                    + 0.5) as f32;
                let ridge = ridged_fbm_2d(
                    x as f64 * freq * 0.85,
                    z as f64 * freq * 0.85,
                    ridge_seed,
                    octaves,
                    2.1,
                    0.5,
                ) as f32;
                let combined = fbm * (1.0 - ridge_blend) + ridge * ridge_blend;
                heights[(iz * res + ix) as usize] = combined.clamp(0.0, 1.5) * elev_scale;
            }
        }

        // Hydraulic droplet erosion (deterministic).
        if erosion_iters > 0 {
            ctx.report_progress(0.25, "Running hydraulic erosion");
            apply_hydraulic_erosion(&mut heights, res, erosion_iters, ctx)?;
        }

        // Thermal talus slippage.
        if thermal_passes > 0 {
            ctx.report_progress(0.65, "Running thermal erosion");
            let cell_size = (size_x / (res - 1) as f32).min(size_z / (res - 1) as f32);
            apply_thermal_erosion(&mut heights, res, thermal_passes, cell_size * 0.7, ctx)?;
        }

        ctx.report_progress(0.80, "Building terrain mesh & biome masks");

        // Build quad mesh first so we get accurate area-weighted vertex normals for slope masks.
        let mut positions = Vec::with_capacity(n);
        let mut uvs = Vec::with_capacity(n);
        for iz in 0..res {
            let v = iz as f32 / (res - 1) as f32;
            let z = v * size_z;
            for ix in 0..res {
                let u = ix as f32 / (res - 1) as f32;
                let x = u * size_x;
                let y = heights[(iz * res + ix) as usize];
                positions.push([x, y, z]);
                uvs.push([u, v]);
            }
        }

        let quad_count = ((res - 1) * (res - 1)) as usize;
        let mut face_vertex_counts = Vec::with_capacity(quad_count);
        let mut face_vertex_indices = Vec::with_capacity(quad_count * 4);
        for iz in 0..(res - 1) {
            for ix in 0..(res - 1) {
                let i00 = iz * res + ix;
                let i10 = i00 + 1;
                let i01 = (iz + 1) * res + ix;
                let i11 = i01 + 1;
                face_vertex_counts.push(4);
                face_vertex_indices.extend_from_slice(&[i00, i01, i11, i10]);
            }
        }

        let mut terrain_mesh = MeshData {
            id: format!("{}_terrain_mesh", ctx.node_id),
            positions,
            uv_sets: vec![UvSet {
                name: "UVMap".to_string(),
                coords: uvs,
            }],
            face_vertex_counts,
            face_vertex_indices,
            ..Default::default()
        };
        compute_vertex_normals(&mut terrain_mesh);

        // Compute per-vertex biome splat masks (grass, rock, snow, sand).
        let mut mask_grass = vec![0.0f32; n];
        let mut mask_rock = vec![0.0f32; n];
        let mut mask_snow = vec![0.0f32; n];
        let mut mask_sand = vec![0.0f32; n];
        let mut vert_colors = Vec::with_capacity(n);

        for i in 0..n {
            let h = heights[i];
            let slope = (1.0 - terrain_mesh.normals[i][1]).clamp(0.0, 1.0);
            let rock_w = ((slope - cliff_slope * 0.6) / (cliff_slope * 0.6).max(0.05)).clamp(0.0, 1.0);
            let snow_w = (((h - snow_height) / 3.0).clamp(0.0, 1.0)) * (1.0 - rock_w * 0.7);
            let sand_w = if generate_water {
                (((water_level + 1.5 - h) / 2.0).clamp(0.0, 1.0)) * (1.0 - rock_w)
            } else {
                0.0
            };
            let grass_w = (1.0 - (rock_w + snow_w + sand_w).min(1.0)).max(0.0);

            mask_grass[i] = grass_w;
            mask_rock[i] = rock_w;
            mask_snow[i] = snow_w;
            mask_sand[i] = sand_w;

            // Encode biome weights into RGBA vertex colors for shader blending.
            vert_colors.push([grass_w, rock_w, snow_w, sand_w]);
        }

        terrain_mesh.vertex_colors.push(ColorChannel {
            name: "biome_weights".to_string(),
            colors: vert_colors,
        });

        // Assemble SceneIr with semantic biome material slots.
        let mut scene = SceneIr::new();
        let mat_grass = scene.add_material(MaterialDef {
            slot_name: "terrain_grass".to_string(),
            base_color: [0.24, 0.44, 0.19, 1.0],
            roughness: 0.88,
            ..Default::default()
        });
        let mat_rock = scene.add_material(MaterialDef {
            slot_name: "terrain_rock".to_string(),
            base_color: [0.42, 0.40, 0.38, 1.0],
            roughness: 0.92,
            ..Default::default()
        });
        let mat_snow = scene.add_material(MaterialDef {
            slot_name: "terrain_snow".to_string(),
            base_color: [0.92, 0.95, 0.98, 1.0],
            roughness: 0.45,
            ..Default::default()
        });
        let mat_sand = scene.add_material(MaterialDef {
            slot_name: "terrain_sand".to_string(),
            base_color: [0.76, 0.69, 0.50, 1.0],
            roughness: 0.85,
            ..Default::default()
        });

        // Assign dominant biome material per quad face for immediate multi-material lookdev.
        let mut face_mats = Vec::with_capacity(quad_count);
        for iz in 0..(res - 1) {
            for ix in 0..(res - 1) {
                let i = (iz * res + ix) as usize;
                let mat = if mask_rock[i] >= 0.45 {
                    mat_rock
                } else if mask_snow[i] >= 0.45 {
                    mat_snow
                } else if mask_sand[i] >= 0.45 {
                    mat_sand
                } else {
                    mat_grass
                };
                face_mats.push(mat);
            }
        }
        terrain_mesh.face_material_indices = face_mats;

        let mut masks = BTreeMap::new();
        masks.insert("grass".to_string(), mask_grass);
        masks.insert("rock".to_string(), mask_rock);
        masks.insert("snow".to_string(), mask_snow);
        masks.insert("sand".to_string(), mask_sand);

        let hf = Arc::new(HeightfieldData {
            id: format!("{}_heightfield", ctx.node_id),
            width: res,
            depth: res,
            world_size_xz: [size_x, size_z],
            origin: [0.0, 0.0, 0.0],
            heights,
            masks,
            tags: Vec::new(),
        });

        let terrain_mesh_idx = scene.add_mesh(terrain_mesh);
        scene.heightfields.push((*hf).clone());

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_root", ctx.node_id),
            parent: None,
            name: "Landscape".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::None,
            tags: BTreeMap::from([("domain".to_string(), "landscape".to_string())]),
            sockets: vec![],
        });

        scene.add_node(SceneNode {
            id: format!("{}_terrain", ctx.node_id),
            parent: Some(root_idx),
            name: "TerrainSurface".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(terrain_mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "terrain".to_string())]),
            sockets: vec![],
        });

        if generate_water {
            let mat_water = scene.add_material(MaterialDef {
                slot_name: "terrain_water".to_string(),
                base_color: [0.08, 0.30, 0.46, 0.85],
                metallic: 0.05,
                roughness: 0.08,
                double_sided: true,
                ..Default::default()
            });
            let water_mesh = MeshData {
                id: format!("{}_water_plane", ctx.node_id),
                positions: vec![
                    [0.0, water_level, 0.0],
                    [0.0, water_level, size_z],
                    [size_x, water_level, size_z],
                    [size_x, water_level, 0.0],
                ],
                normals: vec![[0.0, 1.0, 0.0]; 4],
                uv_sets: vec![UvSet {
                    name: "UVMap".to_string(),
                    coords: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                }],
                face_vertex_counts: vec![4],
                face_vertex_indices: vec![0, 1, 2, 3],
                face_material_indices: vec![mat_water],
                ..Default::default()
            };
            let water_idx = scene.add_mesh(water_mesh);
            scene.add_node(SceneNode {
                id: format!("{}_water", ctx.node_id),
                parent: Some(root_idx),
                name: "WaterPlane".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::Mesh(water_idx),
                tags: BTreeMap::from([("role".to_string(), "water".to_string())]),
                sockets: vec![],
            });
        }

        scene.finalize();
        ctx.report_progress(1.0, "Landscape complete");

        let mut out = PortMap::new();
        out.insert_single("heightfield", PortData::Heightfield(hf));
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

/// Particle-based hydraulic droplet erosion adapted from Beyer/Lague deterministic formulation.
fn apply_hydraulic_erosion(
    heights: &mut [f32],
    res: u32,
    iterations: usize,
    ctx: &ExecutionContext,
) -> Result<(), CoreError> {
    let mut rng = ctx.seed.derive_str("hydraulic").into_rng();
    let max_steps = 48usize;
    let inertia = 0.08f32;
    let sediment_capacity_factor = 4.0f32;
    let min_sediment_capacity = 0.01f32;
    let erode_speed = 0.25f32;
    let deposit_speed = 0.25f32;
    let evaporate_speed = 0.02f32;
    let gravity = 4.0f32;
    let res_f = (res - 1) as f32;

    for iter in 0..iterations {
        if iter % 2048 == 0 && ctx.is_cancelled() {
            return Err(CoreError::Cancelled);
        }

        let mut pos_x = rng.gen_range(1.0..(res_f - 1.0));
        let mut pos_z = rng.gen_range(1.0..(res_f - 1.0));
        let mut dir_x = 0.0f32;
        let mut dir_z = 0.0f32;
        let mut speed = 1.0f32;
        let mut water = 1.0f32;
        let mut sediment = 0.0f32;

        for _ in 0..max_steps {
            let cell_x = pos_x as u32;
            let cell_z = pos_z as u32;
            if cell_x >= res - 1 || cell_z >= res - 1 {
                break;
            }
            let u = pos_x - cell_x as f32;
            let v = pos_z - cell_z as f32;

            let (height, grad_x, grad_z) = sample_height_and_grad(heights, res, cell_x, cell_z, u, v);

            dir_x = dir_x * inertia - grad_x * (1.0 - inertia);
            dir_z = dir_z * inertia - grad_z * (1.0 - inertia);
            let len = (dir_x * dir_x + dir_z * dir_z).sqrt();
            if len < 1e-6 {
                break;
            }
            dir_x /= len;
            dir_z /= len;

            let next_x = pos_x + dir_x;
            let next_z = pos_z + dir_z;
            if next_x < 1.0 || next_x >= res_f - 1.0 || next_z < 1.0 || next_z >= res_f - 1.0 {
                break;
            }

            let nx = next_x as u32;
            let nz = next_z as u32;
            let (new_height, _, _) =
                sample_height_and_grad(heights, res, nx, nz, next_x - nx as f32, next_z - nz as f32);
            let delta_h = new_height - height;

            let capacity = (-delta_h * speed * water * sediment_capacity_factor)
                .max(min_sediment_capacity);

            let idx00 = (cell_z * res + cell_x) as usize;
            let idx10 = idx00 + 1;
            let idx01 = idx00 + res as usize;
            let idx11 = idx01 + 1;
            let w00 = (1.0 - u) * (1.0 - v);
            let w10 = u * (1.0 - v);
            let w01 = (1.0 - u) * v;
            let w11 = u * v;

            if sediment > capacity || delta_h > 0.0 {
                let deposit = if delta_h > 0.0 {
                    delta_h.min(sediment)
                } else {
                    (sediment - capacity) * deposit_speed
                };
                sediment -= deposit;
                heights[idx00] += deposit * w00;
                heights[idx10] += deposit * w10;
                heights[idx01] += deposit * w01;
                heights[idx11] += deposit * w11;
            } else {
                let erode = ((capacity - sediment) * erode_speed).min(-delta_h);
                sediment += erode;
                heights[idx00] -= erode * w00;
                heights[idx10] -= erode * w10;
                heights[idx01] -= erode * w01;
                heights[idx11] -= erode * w11;
            }

            speed = (speed * speed + (-delta_h) * gravity).max(0.05).sqrt();
            water *= 1.0 - evaporate_speed;
            pos_x = next_x;
            pos_z = next_z;
        }
    }
    Ok(())
}

fn sample_height_and_grad(
    heights: &[f32],
    res: u32,
    cx: u32,
    cz: u32,
    u: f32,
    v: f32,
) -> (f32, f32, f32) {
    let idx00 = (cz * res + cx) as usize;
    let h00 = heights[idx00];
    let h10 = heights[idx00 + 1];
    let h01 = heights[idx00 + res as usize];
    let h11 = heights[idx00 + res as usize + 1];

    let grad_x = (h10 - h00) * (1.0 - v) + (h11 - h01) * v;
    let grad_z = (h01 - h00) * (1.0 - u) + (h11 - h10) * u;
    let height = h00 * (1.0 - u) * (1.0 - v)
        + h10 * u * (1.0 - v)
        + h01 * (1.0 - u) * v
        + h11 * u * v;
    (height, grad_x, grad_z)
}

fn apply_thermal_erosion(
    heights: &mut [f32],
    res: u32,
    passes: usize,
    talus: f32,
    ctx: &ExecutionContext,
) -> Result<(), CoreError> {
    let mut delta = vec![0.0f32; heights.len()];
    let offsets: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

    for _ in 0..passes {
        if ctx.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        delta.fill(0.0);
        for z in 1..(res - 1) {
            for x in 1..(res - 1) {
                let idx = (z * res + x) as usize;
                let h = heights[idx];
                let mut max_diff = 0.0f32;
                let mut total_excess = 0.0f32;
                let mut neighbor_diffs = [0.0f32; 4];

                for (k, &(ox, oz)) in offsets.iter().enumerate() {
                    let ni = ((z as i32 + oz) as u32 * res + (x as i32 + ox) as u32) as usize;
                    let d = h - heights[ni];
                    if d > talus {
                        let excess = d - talus;
                        neighbor_diffs[k] = excess;
                        total_excess += excess;
                        if d > max_diff {
                            max_diff = d;
                        }
                    }
                }

                if total_excess > 0.0 {
                    let transfer = 0.35 * (max_diff - talus);
                    delta[idx] -= transfer;
                    for (k, &(ox, oz)) in offsets.iter().enumerate() {
                        if neighbor_diffs[k] > 0.0 {
                            let ni =
                                ((z as i32 + oz) as u32 * res + (x as i32 + ox) as u32) as usize;
                            delta[ni] += transfer * (neighbor_diffs[k] / total_excess);
                        }
                    }
                }
            }
        }
        for i in 0..heights.len() {
            heights[i] += delta[i];
        }
    }
    Ok(())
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
    use da_stdlib::SeedStream;

    #[test]
    fn eroded_landscape_is_deterministic_and_produces_masks() {
        let generator = LandscapeGenerator;
        let params = BTreeMap::from([
            ("size_x".to_string(), ParamValue::Float(64.0)),
            ("size_z".to_string(), ParamValue::Float(64.0)),
            ("resolution".to_string(), ParamValue::Int(33)),
            ("erosion_iterations".to_string(), ParamValue::Int(2000)),
        ]);
        let ctx1 = ExecutionContext {
            node_id: "land".to_string(),
            seed: SeedStream::from_u64(99),
            lod: 0,
            cancel: CancelToken::new(),
            progress: None,
        };
        let ctx2 = ExecutionContext {
            node_id: "land".to_string(),
            seed: SeedStream::from_u64(99),
            lod: 0,
            cancel: CancelToken::new(),
            progress: None,
        };

        let out1 = generator.generate(&PortMap::new(), &params, &ctx1).unwrap();
        let out2 = generator.generate(&PortMap::new(), &params, &ctx2).unwrap();

        let s1 = out1.get_scene("scene").unwrap();
        let s2 = out2.get_scene("scene").unwrap();
        assert_eq!(s1.content_hash, s2.content_hash);

        let hf = out1.get_heightfield("heightfield").unwrap();
        assert_eq!(hf.width, 33);
        assert!(hf.masks.contains_key("grass"));
        assert!(hf.masks.contains_key("rock"));
        assert!(hf.masks.contains_key("snow"));
    }
}
