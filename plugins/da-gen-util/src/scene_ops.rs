//! Scene composition (`Scene Merge`, `Scene Transform / Snap`) and
//! Terrain modifier (`Terrain Flatten / Grade Pad`) utility nodes.

use std::collections::BTreeMap;
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_ir::{HeightfieldData, MaterialDef, NodePayload, SceneIr, SceneNode, Transform};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamValue, PortCardinality, PortType,
    RuntimeSpec,
};
use da_stdlib::{grid_mesh, point_in_polygon_2d, polygon_bounds_2d};
use glam::Quat;

use crate::params::{get_bool, get_f32, get_str, param_bool, param_enum, param_float, param_str};

/// Merges multiple incoming `SceneIR` streams into one unified `SceneIR`.
pub struct SceneMergeGenerator;

impl Generator for SceneMergeGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.scene_merge".to_string(),
            version: "0.1.0".to_string(),
            name: "Scene Merge".to_string(),
            category: "Utilities/Scene".to_string(),
            description: Some(
                "Combines multiple SceneIR streams into a single composable scene layer."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "scenes".to_string(),
                port_type: PortType::SceneIr,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("One or more SceneIR streams to merge".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Combined SceneIR".to_string()),
            }],
            parameters: vec![param_str("layer_name", "Layer Group Name", "", "Scene")],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let layer = get_str(params, "layer_name", "").trim();
        let layer_opt = if layer.is_empty() { None } else { Some(layer) };
        let mut merged = SceneIr::new();
        for item in inputs.get_all("scenes") {
            if let PortData::SceneIr(sc) = item {
                merged.merge(sc, layer_opt);
            }
        }
        merged.finalize();
        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(merged)));
        Ok(out)
    }
}

/// Translates, rotates, scales, and optionally snaps an incoming `SceneIR` onto a `Heightfield`.
pub struct SceneTransformGenerator;

impl Generator for SceneTransformGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.scene_transform".to_string(),
            version: "0.1.0".to_string(),
            name: "Scene Transform / Snap".to_string(),
            category: "Utilities/Scene".to_string(),
            description: Some(
                "Translates, rotates, scales, or snaps any SceneIR onto a Heightfield surface."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![
                InputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    required: true,
                    cardinality: PortCardinality::Single,
                    description: Some("Input SceneIR to transform".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional heightfield used when Snap to Terrain is enabled".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
            ],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Transformed SceneIR".to_string()),
            }],
            parameters: vec![
                param_float("offset_x", "Offset X", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Transform", None),
                param_float("offset_y", "Offset Y", 0.0, -512.0, 512.0, 0.5, Some("meters"), "Transform", None),
                param_float("offset_z", "Offset Z", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Transform", None),
                param_float("rotate_y_deg", "Rotate Y", 0.0, -180.0, 180.0, 5.0, Some("degrees"), "Transform", None)
                    .as_advanced(),
                param_float("uniform_scale", "Uniform Scale", 1.0, 0.05, 10.0, 0.05, None, "Transform", None)
                    .as_advanced(),
                param_bool("snap_to_terrain", "Snap Base to Terrain", false, "Terrain", None),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let Some(src) = inputs.get_scene("scene") else {
            return Ok(PortMap::new());
        };
        let tx = get_f32(params, "offset_x", 0.0);
        let mut ty = get_f32(params, "offset_y", 0.0);
        let tz = get_f32(params, "offset_z", 0.0);
        let rot_y = get_f32(params, "rotate_y_deg", 0.0).to_radians();
        let scale = get_f32(params, "uniform_scale", 1.0).max(0.01);
        let snap = get_bool(params, "snap_to_terrain", false);

        if snap
            && let Some(hf) = inputs.get_heightfield("terrain")
        {
            let base_y = if !src.bounds.is_empty() {
                src.bounds.min[1] * scale
            } else {
                0.0
            };
            let cx = if !src.bounds.is_empty() {
                tx + 0.5 * (src.bounds.min[0] + src.bounds.max[0]) * scale
            } else {
                tx
            };
            let cz = if !src.bounds.is_empty() {
                tz + 0.5 * (src.bounds.min[2] + src.bounds.max[2]) * scale
            } else {
                tz
            };
            ty += hf.sample_height(cx, cz) - base_y;
        }

        let mut wrapped = SceneIr::new();
        let root_idx = wrapped.add_node(SceneNode {
            id: format!("{}_xform", ctx.node_id),
            parent: None,
            name: "TransformedScene".to_string(),
            transform: Transform {
                translation: [tx, ty, tz],
                rotation_xyzw: Quat::from_rotation_y(rot_y).to_array(),
                scale: [scale, scale, scale],
            },
            payload: NodePayload::None,
            tags: BTreeMap::new(),
            sockets: Vec::new(),
        });
        let base_nodes = wrapped.nodes.len();
        wrapped.merge(src, None);
        // Reparent merged roots under our transform root.
        for node in wrapped.nodes.iter_mut().skip(base_nodes) {
            if node.parent.is_none() {
                node.parent = Some(root_idx);
            }
        }
        wrapped.tags = src.tags.clone();
        wrapped.finalize();

        let mut out = PortMap::new();
        out.insert_single("scene", PortData::SceneIr(Arc::new(wrapped)));
        Ok(out)
    }
}

/// Smoothly grades flat building pads or urban plazas into a `Heightfield` for one or more `Polygon2D` footprints.
pub struct TerrainFlattenGenerator;

impl Generator for TerrainFlattenGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.terrain_flatten".to_string(),
            version: "0.1.0".to_string(),
            name: "Terrain Flatten / Grade Pad".to_string(),
            category: "Utilities/Terrain".to_string(),
            description: Some(
                "Grades smooth flat pads into a terrain heightfield for one or more Polygon2D footprints."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec!["ITerrainSurface".to_string()],
            inputs: vec![
                InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: true,
                    cardinality: PortCardinality::Single,
                    description: Some("Upstream terrain heightfield to grade".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "footprints".to_string(),
                    port_type: PortType::Polygon2D,
                    required: false,
                    cardinality: PortCardinality::Many,
                    description: Some("One or more Polygon2D footprints to flatten into pads".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
            ],
            outputs: vec![
                OutputPortSpec {
                    name: "heightfield".to_string(),
                    port_type: PortType::Heightfield,
                    description: Some("Graded heightfield".to_string()),
                },
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: Some("Updated quad terrain mesh".to_string()),
                },
            ],
            parameters: vec![
                param_float("blend_radius", "Falloff Blend Radius", 8.0, 0.5, 64.0, 0.5, Some("meters"), "Grading", None),
                param_enum("elevation_mode", "Pad Elevation", "average", &["average", "max", "min", "fixed"], "Grading", None),
                param_float("elevation_offset", "Elevation Offset / Fixed Y", 0.0, -50.0, 100.0, 0.25, Some("meters"), "Grading", None)
                    .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let Some(src_hf) = inputs.get_heightfield("terrain") else {
            return Ok(PortMap::new());
        };
        let blend_r = get_f32(params, "blend_radius", 8.0).max(0.25);
        let mode = get_str(params, "elevation_mode", "average");
        let offset = get_f32(params, "elevation_offset", 0.0);

        let mut hf: HeightfieldData = (**src_hf).clone();
        hf.id = format!("{}_graded", ctx.node_id);

        let footprints = inputs.get_polygons("footprints");
        let w = hf.width as usize;
        let d = hf.depth as usize;

        if !footprints.is_empty() && w >= 2 && d >= 2 {
            struct PadTarget<'a> {
                poly: &'a [[f32; 2]],
                bmin: [f32; 2],
                bmax: [f32; 2],
                target_h: f32,
            }
            // Compute each pad's target elevation cleanly from the unmodified source heightfield.
            let mut pad_targets: Vec<PadTarget<'_>> = Vec::new();
            for fp in &footprints {
                if fp.points.len() < 3 {
                    continue;
                }
                let (bmin, bmax) = polygon_bounds_2d(&fp.points);
                let mut sum = 0.0f32;
                let mut count = 0u32;
                let mut h_min = f32::INFINITY;
                let mut h_max = f32::NEG_INFINITY;
                for &p in &fp.points {
                    let h = src_hf.sample_height(p[0], p[1]) - src_hf.origin[1];
                    sum += h;
                    count += 1;
                    h_min = h_min.min(h);
                    h_max = h_max.max(h);
                }
                let center_h = src_hf.sample_height(
                    0.5 * (bmin[0] + bmax[0]),
                    0.5 * (bmin[1] + bmax[1]),
                ) - src_hf.origin[1];
                sum += center_h;
                count += 1;
                h_min = h_min.min(center_h);
                h_max = h_max.max(center_h);

                let target_h = match mode {
                    "max" => h_max + offset,
                    "min" => h_min + offset,
                    "fixed" => offset - src_hf.origin[1],
                    _ => (sum / count.max(1) as f32) + offset,
                };
                pad_targets.push(PadTarget {
                    poly: &fp.points,
                    bmin,
                    bmax,
                    target_h,
                });
            }

            let step_x = hf.world_size_xz[0] / (w - 1) as f32;
            let step_z = hf.world_size_xz[1] / (d - 1) as f32;

            for iz in 0..d {
                let wz = hf.origin[2] + iz as f32 * step_z;
                for ix in 0..w {
                    let wx = hf.origin[0] + ix as f32 * step_x;
                    let idx = iz * w + ix;
                    let orig_h = hf.heights[idx];

                    let mut best_weight = 0.0f32;
                    let mut blended_target = orig_h;
                    for pad in &pad_targets {
                        if wx < pad.bmin[0] - blend_r
                            || wx > pad.bmax[0] + blend_r
                            || wz < pad.bmin[1] - blend_r
                            || wz > pad.bmax[1] + blend_r
                        {
                            continue;
                        }
                        let weight = if point_in_polygon_2d([wx, wz], pad.poly) {
                            1.0
                        } else {
                            let dist = dist_point_to_polygon_edges([wx, wz], pad.poly);
                            if dist < blend_r {
                                let t = 1.0 - dist / blend_r;
                                // Smoothstep C1 falloff.
                                t * t * (3.0 - 2.0 * t)
                            } else {
                                0.0
                            }
                        };
                        if weight > best_weight {
                            best_weight = weight;
                            blended_target = pad.target_h;
                        }
                    }
                    if best_weight > 0.0 {
                        hf.heights[idx] = orig_h + (blended_target - orig_h) * best_weight;
                    }
                }
            }
        }

        // Rebuild quad terrain mesh for preview/export.
        let mut scene = SceneIr::new();
        let mat_grass = scene.add_material(MaterialDef {
            slot_name: "terrain_grass".to_string(),
            base_color: [0.30, 0.48, 0.24, 1.0],
            roughness: 0.86,
            ..Default::default()
        });
        let hf_ref = &hf;
        let mut mesh = grid_mesh(
            format!("{}_graded_mesh", ctx.node_id),
            hf.world_size_xz[0],
            hf.world_size_xz[1],
            (hf.width - 1).max(1),
            (hf.depth - 1).max(1),
            |lx, lz| hf_ref.sample_height(hf_ref.origin[0] + lx, hf_ref.origin[2] + lz),
            mat_grass,
        );
        for p in &mut mesh.positions {
            p[0] += hf.origin[0];
            p[2] += hf.origin[2];
        }
        let mesh_idx = scene.add_mesh(mesh);
        scene.heightfields.push(hf.clone());
        scene.add_node(SceneNode {
            id: format!("{}_terrain", ctx.node_id),
            parent: None,
            name: "GradedTerrain".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(mesh_idx),
            tags: BTreeMap::from([("role".to_string(), "graded_terrain".to_string())]),
            sockets: Vec::new(),
        });
        scene.finalize();

        let mut out = PortMap::new();
        out.insert_single("heightfield", PortData::Heightfield(Arc::new(hf)));
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

fn dist_point_to_polygon_edges(p: [f32; 2], poly: &[[f32; 2]]) -> f32 {
    let n = poly.len();
    let mut best_sq = f32::INFINITY;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let ab_len_sq = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-8);
        let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / ab_len_sq).clamp(0.0, 1.0);
        let proj = [a[0] + ab[0] * t, a[1] + ab[1] * t];
        let dx = p[0] - proj[0];
        let dz = p[1] - proj[1];
        best_sq = best_sq.min(dx * dx + dz * dz);
    }
    best_sq.sqrt()
}
