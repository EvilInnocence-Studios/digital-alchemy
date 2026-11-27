//! Optional urban plaza landscaping (granite curb, paved plaza, retaining skirt,
//! planter beds, reflecting pool, Poisson-disk urban street trees, benches, lamps)
//! and sky-terrace setback greenery.

use std::collections::BTreeMap;

use da_ir::{
    Aabb3, AssetRefData, InstanceBatch, InstancePrototype, MaterialDef, MeshData, NodePayload,
    SceneIr, SceneNode, SocketDef, Transform,
};
use da_schema::AssetCatalog;
use da_stdlib::{
    OrientedFrame2D, SeedStream, TreeSpecies, box_mesh, build_tree_prototype, inset_polygon_2d,
    loft_polygon_ring, merge_meshes, point_in_polygon_2d, poisson_disk_2d, polygon_bounds_2d,
    query_catalog,
};
use glam::{Quat, Vec3};
use rand::Rng;

use crate::massing::TowerTier;

#[allow(clippy::too_many_arguments)]
pub fn append_lot_landscaping(
    scene: &mut SceneIr,
    root_idx: u32,
    node_id: &str,
    lot_poly: &[[f32; 2]],
    building_poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    tiers: &[TowerTier],
    entrance_center_xz: [f32; 2],
    entrance_outward_xz: [f32; 2],
    skirt_depth: f32,
    include_water_feature: bool,
    tree_density: f32,
    enable_terrace_greenery: bool,
    catalog: Option<&AssetCatalog>,
    lod: u8,
    seed: SeedStream,
) {
    let mat_paving = scene.add_material(MaterialDef {
        slot_name: "plaza_paving".to_string(),
        base_color: [0.68, 0.67, 0.65, 1.0],
        roughness: 0.82,
        ..Default::default()
    });
    let mat_curb = scene.add_material(MaterialDef {
        slot_name: "plaza_granite_curb".to_string(),
        base_color: [0.46, 0.46, 0.48, 1.0],
        roughness: 0.75,
        ..Default::default()
    });
    let mat_grass = scene.add_material(MaterialDef {
        slot_name: "plaza_turf_grass".to_string(),
        base_color: [0.22, 0.46, 0.18, 1.0],
        roughness: 0.90,
        ..Default::default()
    });
    let mat_water = scene.add_material(MaterialDef {
        slot_name: "plaza_reflecting_pool".to_string(),
        base_color: [0.10, 0.36, 0.50, 0.88],
        metallic: 0.05,
        roughness: 0.06,
        double_sided: true,
        ..Default::default()
    });
    let mat_bark = scene.add_material(MaterialDef {
        slot_name: "plaza_tree_bark".to_string(),
        base_color: [0.34, 0.24, 0.16, 1.0],
        roughness: 0.88,
        ..Default::default()
    });
    let mat_foliage = scene.add_material(MaterialDef {
        slot_name: "plaza_tree_foliage".to_string(),
        base_color: [0.18, 0.44, 0.16, 1.0],
        roughness: 0.70,
        double_sided: true,
        ..Default::default()
    });
    let mat_bench_wood = scene.add_material(MaterialDef {
        slot_name: "plaza_bench_wood".to_string(),
        base_color: [0.52, 0.34, 0.18, 1.0],
        roughness: 0.62,
        ..Default::default()
    });
    let mat_lamp_metal = scene.add_material(MaterialDef {
        slot_name: "plaza_lamp_metal".to_string(),
        base_color: [0.20, 0.22, 0.26, 1.0],
        metallic: 0.8,
        roughness: 0.35,
        ..Default::default()
    });
    let mat_lamp_glow = scene.add_material(MaterialDef {
        slot_name: "plaza_lamp_emissive".to_string(),
        base_color: [0.98, 0.94, 0.82, 1.0],
        emissive: [0.9, 0.82, 0.62],
        roughness: 0.2,
        ..Default::default()
    });

    // 1. Raised Urban Plaza Slab + Retaining Foundation Skirt.
    let plaza_slab = loft_polygon_ring(
        format!("{node_id}_plaza_slab"),
        lot_poly,
        lot_poly,
        -skirt_depth,
        0.0,
        mat_curb,
        Some(mat_paving),
        Some(mat_curb),
    );
    let mut hardscape_parts = vec![plaza_slab];

    // Keep building + 2.2m perimeter buffer clear for walkways.
    let building_buffer = inset_polygon_2d(building_poly, -2.0);
    let lot_inner = inset_polygon_2d(lot_poly, 1.2);

    // Entrance walkway clearance helper (keeps a 4.5m corridor in front of lobby clear).
    let is_in_walkway = |p: [f32; 2]| -> bool {
        let dx = p[0] - entrance_center_xz[0];
        let dz = p[1] - entrance_center_xz[1];
        let along = dx * entrance_outward_xz[0] + dz * entrance_outward_xz[1];
        let perp = (-dx * entrance_outward_xz[1] + dz * entrance_outward_xz[0]).abs();
        along > -0.5 && along < 16.0 && perp < 2.8
    };

    // 2. Optional Reflecting Pool / Fountain in front-side plaza margin.
    let mut pool_center_opt: Option<[f32; 2]> = None;
    if include_water_feature && lod < 2 {
        let offset_side = [-entrance_outward_xz[1], entrance_outward_xz[0]];
        for sign in [1.0f32, -1.0f32] {
            let cand = [
                entrance_center_xz[0] + entrance_outward_xz[0] * 3.8 + offset_side[0] * 5.8 * sign,
                entrance_center_xz[1] + entrance_outward_xz[1] * 3.8 + offset_side[1] * 5.8 * sign,
            ];
            let pool_corners = [
                [cand[0] - 2.4, cand[1] - 1.5],
                [cand[0] + 2.4, cand[1] - 1.5],
                [cand[0] + 2.4, cand[1] + 1.5],
                [cand[0] - 2.4, cand[1] + 1.5],
            ];
            let fits_lot = pool_corners.iter().all(|&c| {
                point_in_polygon_2d(c, &lot_inner)
                    && !point_in_polygon_2d(c, &building_buffer)
                    && !is_in_walkway(c)
            });
            if fits_lot {
                let rim = box_mesh(
                    "pool_rim",
                    [cand[0] - 2.5, 0.0, cand[1] - 1.6],
                    [cand[0] + 2.5, 0.42, cand[1] + 1.6],
                    mat_curb,
                );
                let water = box_mesh(
                    "pool_water",
                    [cand[0] - 2.25, 0.05, cand[1] - 1.35],
                    [cand[0] + 2.25, 0.36, cand[1] + 1.35],
                    mat_water,
                );
                hardscape_parts.push(rim);
                hardscape_parts.push(water);
                pool_center_opt = Some(cand);
                break;
            }
        }
    }

    // 3. Sky-Terrace Greenery on Setback Roof Ledges (profile change ledges!).
    if enable_terrace_greenery && lod < 2 {
        for idx in 0..tiers.len().saturating_sub(1) {
            let lower = &tiers[idx];
            let upper = &tiers[idx + 1];
            if upper.is_mechanical || lower.is_mechanical {
                continue;
            }
            // Place compact raised shrub planter strips along inset vertices of lower tier roof
            // that lie safely outside the upper tier's base polygon.
            let ledge_ring = inset_polygon_2d(&lower.top_poly, 0.75);
            let y_ledge = lower.y_top;
            for (vi, &p) in ledge_ring.iter().enumerate() {
                if !point_in_polygon_2d(p, &upper.bottom_poly) {
                    let planter = box_mesh(
                        format!("terrace_planter_{idx}_{vi}"),
                        [p[0] - 0.55, y_ledge, p[1] - 0.55],
                        [p[0] + 0.55, y_ledge + 0.45, p[1] + 0.55],
                        mat_curb,
                    );
                    let shrub = box_mesh(
                        format!("terrace_shrub_{idx}_{vi}"),
                        [p[0] - 0.45, y_ledge + 0.45, p[1] - 0.45],
                        [p[0] + 0.45, y_ledge + 1.05, p[1] + 0.45],
                        mat_foliage,
                    );
                    hardscape_parts.push(planter);
                    hardscape_parts.push(shrub);
                }
            }
        }
    }

    let hs_refs: Vec<&MeshData> = hardscape_parts.iter().collect();
    let plaza_mesh_idx = scene.add_mesh(merge_meshes(format!("{node_id}_plaza"), &hs_refs));
    let plaza_node_idx = scene.add_node(SceneNode {
        id: format!("{node_id}_plaza"),
        parent: Some(root_idx),
        name: "LandscapedPlaza".to_string(),
        transform: Transform::IDENTITY,
        payload: NodePayload::Mesh(plaza_mesh_idx),
        tags: BTreeMap::from([("role".to_string(), "landscaping".to_string())]),
        sockets: vec![],
    });

    if lod >= 2 {
        return;
    }

    // 4. Scatter Urban Street Trees + Planter Boxes in `lot_inner \ building_buffer`.
    let (bmin, bmax) = polygon_bounds_2d(lot_poly);
    let mut rng = seed.derive_str("plaza_trees").into_rng();

    let is_near_pool = |p: [f32; 2]| -> bool {
        if let Some(pc) = pool_center_opt {
            (p[0] - pc[0]).abs() < 3.4 && (p[1] - pc[1]).abs() < 2.5
        } else {
            false
        }
    };

    if tree_density > 0.01 {
        let min_spacing = (7.2 / tree_density.clamp(0.25, 1.8)).clamp(4.0, 14.0);
        let max_trees = ((18.0 * tree_density).round() as usize).clamp(1, 36);
        let tree_pts = poisson_disk_2d(bmin, bmax, min_spacing, max_trees, &mut rng, |p| {
            point_in_polygon_2d(p, &lot_inner)
                && !point_in_polygon_2d(p, &building_buffer)
                && !is_in_walkway(p)
                && !is_near_pool(p)
        });

        if !tree_pts.is_empty() {
            // Reserve mesh index for leaf cluster prototype right after trunk mesh.
            let next_mesh_idx = scene.meshes.len() as u32;
            let leaf_proto_idx = next_mesh_idx + 1;
            let tree = build_tree_prototype(
                &format!("{node_id}_urban_tree"),
                TreeSpecies::Oak,
                0.78,
                3,
                1.0,
                mat_bark,
                mat_foliage,
                leaf_proto_idx,
                seed.derive_str("urban_tree_proto"),
            );
            let trunk_idx = scene.add_mesh(tree.trunk_mesh);
            let actual_leaf_idx = scene.add_mesh(tree.leaf_prototype_mesh);
            debug_assert_eq!(actual_leaf_idx, leaf_proto_idx);

            let planter_box = merge_meshes(
                format!("{node_id}_tree_planter_proto"),
                &[
                    &box_mesh("rim", [-0.95, 0.0, -0.95], [0.95, 0.42, 0.95], mat_curb),
                    &box_mesh("soil", [-0.82, 0.36, -0.82], [0.82, 0.45, 0.82], mat_grass),
                ],
            );
            let planter_idx = scene.add_mesh(planter_box);

            let mut trunk_batch = InstanceBatch {
                id: format!("{node_id}_plaza_tree_trunks"),
                prototype: InstancePrototype::Mesh(trunk_idx),
                translations: Vec::new(),
                rotations_xyzw: Vec::new(),
                scales: Vec::new(),
                per_instance_seed: Vec::new(),
                per_instance_tint: None,
            };
            let mut leaf_batch = InstanceBatch {
                id: format!("{node_id}_plaza_tree_leaves"),
                prototype: InstancePrototype::Mesh(leaf_proto_idx),
                translations: Vec::new(),
                rotations_xyzw: Vec::new(),
                scales: Vec::new(),
                per_instance_seed: Vec::new(),
                per_instance_tint: None,
            };
            let mut planter_batch = InstanceBatch {
                id: format!("{node_id}_plaza_planters"),
                prototype: InstancePrototype::Mesh(planter_idx),
                translations: Vec::new(),
                rotations_xyzw: Vec::new(),
                scales: Vec::new(),
                per_instance_seed: Vec::new(),
                per_instance_tint: None,
            };

            for (i, p) in tree_pts.iter().enumerate() {
                let s = seed.derive_str("ptree").derive_u64(i as u64);
                let mut r = s.into_rng();
                let yaw = r.gen_range(0.0..std::f32::consts::TAU);
                let sc = r.gen_range(0.82..1.15);
                let q = Quat::from_rotation_y(yaw);

                planter_batch.push_transform(Transform::from_translation([p[0], 0.0, p[1]]), s.as_u32());
                trunk_batch.push_transform(
                    Transform {
                        translation: [p[0], 0.38, p[1]],
                        rotation_xyzw: q.to_array(),
                        scale: [sc, sc, sc],
                    },
                    s.as_u32(),
                );
                for li in 0..tree.leaf_instances.len() {
                    let lt = Vec3::from_array(tree.leaf_instances.translations[li]) * sc;
                    let wt = Vec3::new(p[0], 0.38, p[1]) + q * lt;
                    let lq = Quat::from_array(tree.leaf_instances.rotations_xyzw[li]);
                    let ls = tree.leaf_instances.scales[li];
                    leaf_batch.push_transform(
                        Transform {
                            translation: wt.to_array(),
                            rotation_xyzw: (q * lq).to_array(),
                            scale: [ls[0] * sc, ls[1] * sc, ls[2] * sc],
                        },
                        tree.leaf_instances.per_instance_seed[li] ^ s.as_u32(),
                    );
                }
            }

            let pb_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(planter_batch);
            let tb_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(trunk_batch);
            let lb_idx = scene.instance_batches.len() as u32;
            scene.instance_batches.push(leaf_batch);

            scene.add_node(SceneNode {
                id: format!("{node_id}_plaza_planters"),
                parent: Some(plaza_node_idx),
                name: "PlazaPlanters".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(pb_idx),
                tags: BTreeMap::from([("role".to_string(), "planters".to_string())]),
                sockets: vec![],
            });
            scene.add_node(SceneNode {
                id: format!("{node_id}_plaza_trees"),
                parent: Some(plaza_node_idx),
                name: "PlazaTrees".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(tb_idx),
                tags: BTreeMap::from([("role".to_string(), "trees".to_string())]),
                sockets: vec![],
            });
            scene.add_node(SceneNode {
                id: format!("{node_id}_plaza_canopy"),
                parent: Some(plaza_node_idx),
                name: "PlazaTreeCanopy".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::InstanceBatch(lb_idx),
                tags: BTreeMap::from([("role".to_string(), "tree_leaves".to_string())]),
                sockets: vec![],
            });
        }
    }

    // 5. Street Furniture: Benches & Pedestrian Lamps (`AssetCatalog`-aware with proxy fallback).
    let bench_proto = merge_meshes(
        format!("{node_id}_bench_proto"),
        &[
            &box_mesh("seat", [-0.85, 0.42, -0.26], [0.85, 0.50, 0.26], mat_bench_wood),
            &box_mesh("back", [-0.85, 0.50, -0.26], [0.85, 0.88, -0.18], mat_bench_wood),
            &box_mesh("leg_l", [-0.75, 0.0, -0.24], [-0.65, 0.42, 0.24], mat_lamp_metal),
            &box_mesh("leg_r", [0.65, 0.0, -0.24], [0.75, 0.42, 0.24], mat_lamp_metal),
        ],
    );
    let bench_mesh_idx = scene.add_mesh(bench_proto);

    let lamp_proto = merge_meshes(
        format!("{node_id}_lamp_proto"),
        &[
            &box_mesh("base", [-0.14, 0.0, -0.14], [0.14, 0.25, 0.14], mat_lamp_metal),
            &box_mesh("pole", [-0.06, 0.25, -0.06], [0.06, 3.6, 0.06], mat_lamp_metal),
            &box_mesh("head", [-0.18, 3.6, -0.18], [0.18, 3.95, 0.18], mat_lamp_glow),
        ],
    );
    let lamp_mesh_idx = scene.add_mesh(lamp_proto);

    let mut lamp_batch = InstanceBatch {
        id: format!("{node_id}_street_lamps"),
        prototype: InstancePrototype::Mesh(lamp_mesh_idx),
        translations: Vec::new(),
        rotations_xyzw: Vec::new(),
        scales: Vec::new(),
        per_instance_seed: Vec::new(),
        per_instance_tint: None,
    };

    let mut lamp_sockets = Vec::new();
    let bench_yaw = frame.axis_v[0].atan2(frame.axis_v[1]);

    // Place benches & lamps symmetrically flanking the entrance walkway and lot corners.
    let perp_walk = [-entrance_outward_xz[1], entrance_outward_xz[0]];
    for (idx, &(side, dist)) in [
        (1.0f32, 3.2f32),
        (-1.0, 3.2),
        (1.0, 7.5),
        (-1.0, 7.5),
    ]
    .iter()
    .enumerate()
    {
        let lp = [
            entrance_center_xz[0] + entrance_outward_xz[0] * dist + perp_walk[0] * 3.1 * side,
            entrance_center_xz[1] + entrance_outward_xz[1] * dist + perp_walk[1] * 3.1 * side,
        ];
        if point_in_polygon_2d(lp, &lot_inner) && !point_in_polygon_2d(lp, &building_buffer) {
            lamp_batch.push_transform(
                Transform::from_translation([lp[0], 0.0, lp[1]]),
                seed.derive_u64(idx as u64).as_u32(),
            );
            lamp_sockets.push(SocketDef {
                name: format!("plaza_lamp_{idx}"),
                transform: Transform::from_translation([lp[0], 3.8, lp[1]]),
                tags: BTreeMap::from([("fixture".to_string(), "street_light".to_string())]),
            });
        }
    }

    // Place up to 4 benches along the front plaza margin (binding AssetCatalog if available).
    for (bi, &side) in [1.0f32, -1.0f32].iter().enumerate() {
        let bp = [
            entrance_center_xz[0] + entrance_outward_xz[0] * 2.2 + perp_walk[0] * 4.2 * side,
            entrance_center_xz[1] + entrance_outward_xz[1] * 2.2 + perp_walk[1] * 4.2 * side,
        ];
        if !point_in_polygon_2d(bp, &lot_inner)
            || point_in_polygon_2d(bp, &building_buffer)
            || is_near_pool(bp)
        {
            continue;
        }
        let matched = catalog.and_then(|cat| query_catalog(cat, &["bench"], None, &mut rng));
        let (uri, bounds) = if let Some(entry) = matched {
            (entry.uri.clone(), Aabb3::new(entry.bounds_min, entry.bounds_max))
        } else {
            (
                "procedural://street/bench".to_string(),
                Aabb3::new([-0.85, 0.0, -0.26], [0.85, 0.88, 0.26]),
            )
        };
        let aref_idx = scene.asset_refs.len() as u32;
        scene.asset_refs.push(AssetRefData {
            uri,
            query_tags: vec!["street".to_string(), "bench".to_string()],
            expected_bounds: bounds,
            fallback_mesh: Some(bench_mesh_idx),
        });
        scene.add_node(SceneNode {
            id: format!("{node_id}_plaza_bench_{bi}"),
            parent: Some(plaza_node_idx),
            name: format!("PlazaBench_{bi}"),
            transform: Transform {
                translation: [bp[0], 0.0, bp[1]],
                rotation_xyzw: Quat::from_rotation_y(bench_yaw).to_array(),
                scale: [1.0, 1.0, 1.0],
            },
            payload: NodePayload::AssetRef(aref_idx),
            tags: BTreeMap::from([("role".to_string(), "street_furniture".to_string())]),
            sockets: vec![],
        });
    }

    if !lamp_batch.is_empty() {
        let lb_idx = scene.instance_batches.len() as u32;
        scene.instance_batches.push(lamp_batch);
        scene.add_node(SceneNode {
            id: format!("{node_id}_street_lamps"),
            parent: Some(plaza_node_idx),
            name: "PlazaStreetLamps".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(lb_idx),
            tags: BTreeMap::from([("role".to_string(), "lighting".to_string())]),
            sockets: lamp_sockets,
        });
    }
}
