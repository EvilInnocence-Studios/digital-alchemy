//! Portable WebAssembly Plant & Vegetation Generator (`com.da.plant.vegetation`).
//!
//! Authored using `da-plugin-sdk` and compiled directly to `wasm32-unknown-unknown`
//! (`plugin.wasm`) so the exact same binary runs safely across Windows/macOS/Linux
//! inside CLI, Blender, Unity, Daz Studio, and Poser.

use std::collections::BTreeMap;

use glam::Quat;
use da_ir::{
    InstanceBatch, InstancePrototype, MaterialDef, NodePayload, SceneIr, SceneNode, Transform,
};
use da_plugin_sdk::{PluginContext, WasmGenerator, WirePortData, export_wasm_generator};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, ParamValue,
    PortCardinality, PortType, RuntimeKind, RuntimeSpec,
};
use da_stdlib::{TreeSpecies, build_tree_prototype, point_in_polygon_2d, poisson_disk_2d};
use rand::Rng;

#[derive(Default)]
pub struct PlantGenerator;

export_wasm_generator!(PlantGenerator);

impl WasmGenerator for PlantGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.plant.vegetation".to_string(),
            version: "0.1.0".to_string(),
            name: "Botanical Plant & Forest Generator (WASM)".to_string(),
            category: "Environment/Vegetation".to_string(),
            description: Some(
                "Write-once WASM generator creating branching trees/shrubs with wind skeletons, leaf instances, and biome-aware forest scattering."
                    .to_string(),
            ),
            runtime: RuntimeSpec {
                kind: RuntimeKind::WasmComponent,
                entry: Some("plugin.wasm".to_string()),
            },
            capabilities: vec!["IFoliageProvider".to_string()],
            inputs: vec![
                InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional heightfield for elevation & slope-filtered scattering".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "exclusion_mask".to_string(),
                    port_type: PortType::Polygon2D,
                    required: false,
                    cardinality: PortCardinality::Many,
                    description: Some("One or more 2D exclusion polygons (buildings, roads) to keep clear".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
            ],
            outputs: vec![OutputPortSpec {
                name: "scene".to_string(),
                port_type: PortType::SceneIr,
                description: Some("Tree/shrub prototypes, skeletons, and scattered forest instances".to_string()),
            }],
            parameters: vec![
                ParamSpec {
                    id: "species".to_string(),
                    label: "Species".to_string(),
                    param_type: ParamType::Enum,
                    default: ParamValue::String("oak".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    unit: None,
                    options: vec!["oak".to_string(), "pine".to_string(), "shrub".to_string()],
                    group: Some("Botany".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "age".to_string(),
                    label: "Maturity / Scale".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(1.0),
                    min: Some(0.3),
                    max: Some(2.5),
                    step: Some(0.1),
                    unit: None,
                    options: vec![],
                    group: Some("Botany".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "branch_levels".to_string(),
                    label: "Branching Depth".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(3),
                    min: Some(1.0),
                    max: Some(4.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Botany".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "leaf_density".to_string(),
                    label: "Canopy Density".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(1.0),
                    min: Some(0.25),
                    max: Some(2.5),
                    step: Some(0.1),
                    unit: None,
                    options: vec![],
                    group: Some("Botany".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "scatter_count".to_string(),
                    label: "Forest Instance Count".to_string(),
                    param_type: ParamType::Int,
                    default: ParamValue::Int(24),
                    min: Some(1.0),
                    max: Some(500.0),
                    step: Some(1.0),
                    unit: None,
                    options: vec![],
                    group: Some("Scattering".to_string()),
                    hint: Some("slider".to_string()),
                    description: None,
                    visible_when: None,
                    advanced: false,
                },
                ParamSpec {
                    id: "min_spacing".to_string(),
                    label: "Minimum Spacing".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(6.5),
                    min: Some(1.5),
                    max: Some(40.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Scattering".to_string()),
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "min_elevation".to_string(),
                    label: "Minimum Elevation".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(5.0),
                    min: Some(-50.0),
                    max: Some(500.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Scattering".to_string()),
                    hint: None,
                    description: Some("Avoids placing trees underwater or below shoreline".to_string()),
                    visible_when: None,
                    advanced: true,
                },
                ParamSpec {
                    id: "max_elevation".to_string(),
                    label: "Maximum Elevation".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(16.5),
                    min: Some(0.0),
                    max: Some(500.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: Some("Scattering".to_string()),
                    hint: None,
                    description: Some("Treeline altitude above which vegetation stops".to_string()),
                    visible_when: None,
                    advanced: true,
                },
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
        ctx.report_progress(0.1, "Building botanical tree prototype (WASM)");

        let species_str = params
            .get("species")
            .and_then(ParamValue::as_str)
            .unwrap_or("oak");
        let species = TreeSpecies::parse(species_str);
        let age = params.get("age").and_then(ParamValue::as_f64).unwrap_or(1.0) as f32;
        let branch_levels = params
            .get("branch_levels")
            .and_then(ParamValue::as_i64)
            .unwrap_or(3)
            .clamp(1, 4) as u32;
        let leaf_density = params
            .get("leaf_density")
            .and_then(ParamValue::as_f64)
            .unwrap_or(1.0) as f32;
        let scatter_count = params
            .get("scatter_count")
            .and_then(ParamValue::as_i64)
            .unwrap_or(24)
            .clamp(1, 500) as usize;
        let min_spacing = params
            .get("min_spacing")
            .and_then(ParamValue::as_f64)
            .unwrap_or(6.5) as f32;
        let min_elev = params
            .get("min_elevation")
            .and_then(ParamValue::as_f64)
            .unwrap_or(5.0) as f32;
        let max_elev = params
            .get("max_elevation")
            .and_then(ParamValue::as_f64)
            .unwrap_or(16.5) as f32;

        // Extract optional Heightfield & Exclusion Polygons from inputs.
        let terrain = inputs
            .get("terrain")
            .and_then(|v| v.first())
            .and_then(|d| match d {
                WirePortData::Heightfield(hf) => Some(hf),
                _ => None,
            });
        let exclusions: Vec<&Vec<[f32; 2]>> = inputs
            .get("exclusion_mask")
            .map(|v| {
                v.iter()
                    .filter_map(|d| match d {
                        WirePortData::Polygon2D(p) => Some(&p.points),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut scene = SceneIr::new();
        let mat_bark = scene.add_material(MaterialDef {
            slot_name: format!("plant_{species_str}_bark"),
            base_color: [0.32, 0.22, 0.14, 1.0],
            roughness: 0.90,
            ..Default::default()
        });
        let leaf_color = match species {
            TreeSpecies::Pine => [0.11, 0.28, 0.15, 1.0],
            TreeSpecies::Shrub => [0.22, 0.44, 0.18, 1.0],
            TreeSpecies::Oak => [0.18, 0.40, 0.14, 1.0],
        };
        let mat_leaf = scene.add_material(MaterialDef {
            slot_name: format!("plant_{species_str}_foliage"),
            base_color: leaf_color,
            roughness: 0.72,
            double_sided: true,
            ..Default::default()
        });

        // Reserve mesh index 1 for leaf prototype (trunk will be index 0).
        let tree = build_tree_prototype(
            &ctx.node_id,
            species,
            age,
            branch_levels,
            leaf_density,
            mat_bark,
            mat_leaf,
            1,
            ctx.seed,
        );
        let trunk_mesh_idx = scene.add_mesh(tree.trunk_mesh);
        let leaf_mesh_idx = scene.add_mesh(tree.leaf_prototype_mesh);
        debug_assert_eq!(leaf_mesh_idx, 1);
        scene.skeletons.push(tree.skeleton);

        let root_idx = scene.add_node(SceneNode {
            id: format!("{}_vegetation_root", ctx.node_id),
            parent: None,
            name: format!("Vegetation_{species_str}"),
            transform: Transform::IDENTITY,
            payload: NodePayload::None,
            tags: BTreeMap::from([
                ("domain".to_string(), "vegetation".to_string()),
                ("species".to_string(), species_str.to_string()),
            ]),
            sockets: vec![],
        });

        // If standalone (scatter_count == 1 and no terrain), emit a single hero tree at origin.
        if scatter_count == 1 && terrain.is_none() {
            let leaf_batch_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(tree.leaf_instances);

            let hero_idx = scene.add_node(SceneNode {
                id: format!("{}_hero_tree", ctx.node_id),
                parent: Some(root_idx),
                name: format!("HeroTree_{species_str}"),
                transform: Transform::IDENTITY,
                payload: NodePayload::Mesh(trunk_mesh_idx),
                tags: BTreeMap::from([("role".to_string(), "tree_trunk".to_string())]),
                sockets: vec![],
            });
            scene.add_node(SceneNode {
                id: format!("{}_hero_leaves", ctx.node_id),
                parent: Some(hero_idx),
                name: format!("HeroLeaves_{species_str}"),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(leaf_batch_idx),
                tags: BTreeMap::from([("role".to_string(), "tree_leaves".to_string())]),
                sockets: vec![],
            });
        } else {
            ctx.report_progress(0.5, "Scattering biome forest (WASM)");
            let (bmin, bmax) = if let Some(hf) = terrain {
                let pad = 2.0f32;
                (
                    [hf.origin[0] + pad, hf.origin[2] + pad],
                    [
                        hf.origin[0] + hf.world_size_xz[0] - pad,
                        hf.origin[2] + hf.world_size_xz[1] - pad,
                    ],
                )
            } else {
                ([-25.0, -25.0], [25.0, 25.0])
            };

            let mut scatter_rng = ctx.seed.derive_str("forest_scatter").into_rng();
            let points = poisson_disk_2d(
                bmin,
                bmax,
                min_spacing,
                scatter_count,
                &mut scatter_rng,
                |p| {
                    // Reject any point inside a building/road exclusion polygon.
                    if exclusions.iter().any(|poly| point_in_polygon_2d(p, poly)) {
                        return false;
                    }
                    if let Some(hf) = terrain {
                        let h = hf.sample_height(p[0], p[1]);
                        if h < min_elev || h > max_elev {
                            return false;
                        }
                    }
                    true
                },
            );

            let mut trunk_batch = InstanceBatch {
                id: format!("{}_trunks", ctx.node_id),
                prototype: InstancePrototype::Mesh(trunk_mesh_idx),
                translations: Vec::with_capacity(points.len()),
                rotations_xyzw: Vec::with_capacity(points.len()),
                scales: Vec::with_capacity(points.len()),
                per_instance_seed: Vec::with_capacity(points.len()),
                per_instance_tint: None,
            };

            let mut all_leaves = InstanceBatch {
                id: format!("{}_canopy_leaves", ctx.node_id),
                prototype: InstancePrototype::Mesh(leaf_mesh_idx),
                translations: Vec::new(),
                rotations_xyzw: Vec::new(),
                scales: Vec::new(),
                per_instance_seed: Vec::new(),
                per_instance_tint: None,
            };

            for (i, p) in points.iter().enumerate() {
                if i % 16 == 0 && ctx.is_cancelled() {
                    return Err("Cancelled".to_string());
                }
                let t_seed = ctx.seed.derive_u64(i as u64);
                let mut r = t_seed.into_rng();
                let y = terrain.map(|hf| hf.sample_height(p[0], p[1]) - 0.12).unwrap_or(0.0);
                let yaw = r.gen_range(0.0..std::f32::consts::TAU);
                let sc = r.gen_range(0.75..1.30);
                let q = Quat::from_rotation_y(yaw);

                trunk_batch.push_transform(
                    Transform {
                        translation: [p[0], y, p[1]],
                        rotation_xyzw: q.to_array(),
                        scale: [sc, sc, sc],
                    },
                    t_seed.as_u32(),
                );

                // Transform prototype leaf clusters into world space for this tree instance.
                for li in 0..tree.leaf_instances.len() {
                    let local_t = glam::Vec3::from_array(tree.leaf_instances.translations[li]) * sc;
                    let world_t = glam::Vec3::new(p[0], y, p[1]) + q * local_t;
                    let local_q = Quat::from_array(tree.leaf_instances.rotations_xyzw[li]);
                    let local_s = tree.leaf_instances.scales[li];
                    all_leaves.push_transform(
                        Transform {
                            translation: world_t.to_array(),
                            rotation_xyzw: (q * local_q).to_array(),
                            scale: [local_s[0] * sc, local_s[1] * sc, local_s[2] * sc],
                        },
                        tree.leaf_instances.per_instance_seed[li] ^ t_seed.as_u32(),
                    );
                }
            }

            let trunk_batch_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(trunk_batch);
            let leaf_batch_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(all_leaves);

            scene.add_node(SceneNode {
                id: format!("{}_forest_trunks", ctx.node_id),
                parent: Some(root_idx),
                name: format!("ForestTrunks_{species_str}"),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(trunk_batch_idx),
                tags: BTreeMap::from([("role".to_string(), "forest_trunks".to_string())]),
                sockets: vec![],
            });
            scene.add_node(SceneNode {
                id: format!("{}_forest_canopy", ctx.node_id),
                parent: Some(root_idx),
                name: format!("ForestCanopy_{species_str}"),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(leaf_batch_idx),
                tags: BTreeMap::from([("role".to_string(), "forest_leaves".to_string())]),
                sockets: vec![],
            });
        }

        scene.finalize();
        ctx.report_progress(1.0, "Vegetation complete");

        let mut outputs = BTreeMap::new();
        outputs.insert("scene".to_string(), vec![WirePortData::SceneIr(scene)]);
        Ok(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_stdlib::SeedStream;

    #[test]
    fn generates_forest_respecting_exclusion_polygon() {
        let generator = PlantGenerator;
        let exclusion = vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "exclusion_mask".to_string(),
            vec![WirePortData::Polygon2D(da_ir::Polygon2DData::from(exclusion.clone()))],
        );
        let params = BTreeMap::from([
            ("species".to_string(), ParamValue::String("pine".to_string())),
            ("scatter_count".to_string(), ParamValue::Int(20)),
            ("min_spacing".to_string(), ParamValue::Float(5.0)),
        ]);
        let ctx = PluginContext {
            node_id: "forest".to_string(),
            seed: SeedStream::from_u64(42),
            lod: 0,
        };
        let out = generator.generate(&inputs, &params, &ctx).unwrap();
        let Some(WirePortData::SceneIr(scene)) = out.get("scene").and_then(|v| v.first()) else {
            panic!("Missing SceneIr output");
        };
        scene.validate().unwrap();
        assert!(!scene.skeletons.is_empty());
        assert_eq!(scene.instance_batches.len(), 2);
        for t in &scene.instance_batches[0].translations {
            assert!(
                !point_in_polygon_2d([t[0], t[2]], &exclusion),
                "Tree spawned inside exclusion polygon at {t:?}"
            );
        }
    }
}
