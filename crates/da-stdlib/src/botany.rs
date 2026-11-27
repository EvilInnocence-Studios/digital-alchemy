//! Parametric botanical tree/shrub branching & skeletal rig builder.

use glam::{Quat, Vec3};
use da_ir::{
    InstanceBatch, InstancePrototype, JointDef, MeshData, SkeletonData, Transform, UvSet,
};
use rand::Rng;

use crate::geometry::{box_mesh, compute_vertex_normals};
use crate::rng::SeedStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeSpecies {
    Oak,
    Pine,
    Shrub,
}

impl TreeSpecies {
    pub fn parse(s: &str) -> Self {
        match s {
            "pine" => Self::Pine,
            "shrub" => Self::Shrub,
            _ => Self::Oak,
        }
    }
}

pub struct TreeBuildOutput {
    pub trunk_mesh: MeshData,
    pub skeleton: SkeletonData,
    pub leaf_prototype_mesh: MeshData,
    pub leaf_instances: InstanceBatch,
}

/// Generates a tapered multi-level quad-tube tree mesh, hierarchical wind skeleton,
/// leaf cluster prototype mesh, and leaf `InstanceBatch`.
#[allow(clippy::too_many_arguments)]
pub fn build_tree_prototype(
    id: &str,
    species: TreeSpecies,
    age: f32,
    branch_levels: u32,
    leaf_density: f32,
    bark_mat: u32,
    leaf_mat: u32,
    leaf_proto_mesh_idx: u32,
    seed: SeedStream,
) -> TreeBuildOutput {
    let mut rng = seed.derive_str("tree").into_rng();
    let age_scale = age.clamp(0.3, 2.5);
    let levels = branch_levels.clamp(1, 4);

    let (base_height, base_radius, spread_angle) = match species {
        TreeSpecies::Oak => (4.2 * age_scale, 0.28 * age_scale, 0.65f32),
        TreeSpecies::Pine => (6.0 * age_scale, 0.22 * age_scale, 0.45f32),
        TreeSpecies::Shrub => (1.2 * age_scale, 0.08 * age_scale, 0.95f32),
    };

    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut face_vertex_counts = Vec::new();
    let mut face_vertex_indices = Vec::new();
    let mut face_material_indices = Vec::new();
    let mut joints = Vec::new();

    let mut leaf_batch = InstanceBatch {
        id: format!("{id}_leaves"),
        prototype: InstancePrototype::Mesh(leaf_proto_mesh_idx),
        translations: Vec::new(),
        rotations_xyzw: Vec::new(),
        scales: Vec::new(),
        per_instance_seed: Vec::new(),
        per_instance_tint: None,
    };

    #[derive(Clone)]
    struct BranchTask {
        start: Vec3,
        dir: Vec3,
        length: f32,
        radius_start: f32,
        radius_end: f32,
        level: u32,
        parent_joint: Option<u32>,
    }

    let mut queue = vec![BranchTask {
        start: Vec3::ZERO,
        dir: Vec3::Y,
        length: base_height,
        radius_start: base_radius,
        radius_end: base_radius * 0.55,
        level: 0,
        parent_joint: None,
    }];

    let sides = 6usize;
    let mut leaf_counter = 0u64;

    while let Some(b) = queue.pop() {
        let end = b.start + b.dir * b.length;
        let joint_idx = joints.len() as u32;
        joints.push(JointDef {
            name: format!("branch_l{}_{}", b.level, joint_idx),
            parent: b.parent_joint,
            bind_transform: Transform::from_translation(b.start.to_array()),
        });

        // Build tapered quad cylinder segment.
        let up = b.dir.normalize_or_zero();
        let ref_v = if up.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let tangent = up.cross(ref_v).normalize_or_zero();
        let bitangent = up.cross(tangent).normalize_or_zero();

        let base_v = positions.len() as u32;
        for ring in 0..2 {
            let center = if ring == 0 { b.start } else { end };
            let r = if ring == 0 { b.radius_start } else { b.radius_end };
            let v_coord = ring as f32;
            for s in 0..sides {
                let theta = (s as f32 / sides as f32) * std::f32::consts::TAU;
                let offset = (tangent * theta.cos() + bitangent * theta.sin()) * r;
                positions.push((center + offset).to_array());
                uvs.push([s as f32 / sides as f32, v_coord]);
            }
        }
        for s in 0..sides {
            let s_next = (s + 1) % sides;
            let a = base_v + s as u32;
            let b_i = base_v + s_next as u32;
            let c = base_v + sides as u32 + s_next as u32;
            let d = base_v + sides as u32 + s as u32;
            face_vertex_counts.push(4);
            face_vertex_indices.extend_from_slice(&[a, b_i, c, d]);
            face_material_indices.push(bark_mat);
        }

        // Spawn child branches or leaf clusters.
        if b.level + 1 < levels {
            let child_count = match species {
                TreeSpecies::Pine if b.level == 0 => 5,
                TreeSpecies::Shrub => 4,
                _ => 3,
            };
            for c in 0..child_count {
                let frac = if species == TreeSpecies::Pine && b.level == 0 {
                    0.35 + 0.60 * (c as f32 / child_count as f32)
                } else {
                    rng.gen_range(0.55..0.98)
                };
                let origin = b.start.lerp(end, frac);
                let azim = (c as f32 / child_count as f32) * std::f32::consts::TAU
                    + rng.gen_range(-0.35..0.35);
                let pitch = spread_angle * rng.gen_range(0.7..1.25);
                let radial = tangent * azim.cos() + bitangent * azim.sin();
                let child_dir = (up * pitch.cos() + radial * pitch.sin()).normalize_or_zero();
                queue.push(BranchTask {
                    start: origin,
                    dir: child_dir,
                    length: b.length * rng.gen_range(0.55..0.74),
                    radius_start: b.radius_end * 0.85,
                    radius_end: (b.radius_end * 0.45).max(0.015),
                    level: b.level + 1,
                    parent_joint: Some(joint_idx),
                });
            }
        }

        // Attach leaf clusters near outer branches (and top of pines).
        if b.level + 1 >= levels || (species == TreeSpecies::Pine && b.level == 0) {
            let cluster_count = ((4.0 * leaf_density.clamp(0.25, 3.0)).round() as usize).max(1);
            for _ in 0..cluster_count {
                let jitter = Vec3::new(
                    rng.gen_range(-0.45..0.45),
                    rng.gen_range(-0.25..0.45),
                    rng.gen_range(-0.45..0.45),
                ) * age_scale;
                let pos = end + jitter;
                let rot = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    rng.gen_range(0.0..std::f32::consts::TAU),
                    rng.gen_range(-0.5..0.5),
                    rng.gen_range(-0.5..0.5),
                );
                let sc = rng.gen_range(0.65..1.35) * age_scale.sqrt();
                leaf_batch.push_transform(
                    Transform {
                        translation: pos.to_array(),
                        rotation_xyzw: rot.to_array(),
                        scale: [sc, sc * 0.8, sc],
                    },
                    seed.derive_u64(leaf_counter).as_u32(),
                );
                leaf_counter += 1;
            }
        }
    }

    let mut trunk_mesh = MeshData {
        id: format!("{id}_trunk"),
        positions,
        uv_sets: vec![UvSet {
            name: "UVMap".to_string(),
            coords: uvs,
        }],
        face_vertex_counts,
        face_vertex_indices,
        face_material_indices,
        ..Default::default()
    };
    compute_vertex_normals(&mut trunk_mesh);

    let leaf_r = match species {
        TreeSpecies::Pine => 0.42,
        TreeSpecies::Shrub => 0.28,
        TreeSpecies::Oak => 0.55,
    };
    let leaf_prototype_mesh = box_mesh(
        format!("{id}_leaf_cluster"),
        [-leaf_r, -leaf_r * 0.6, -leaf_r],
        [leaf_r, leaf_r * 0.6, leaf_r],
        leaf_mat,
    );

    TreeBuildOutput {
        trunk_mesh,
        skeleton: SkeletonData {
            id: format!("{id}_skeleton"),
            joints,
        },
        leaf_prototype_mesh,
        leaf_instances: leaf_batch,
    }
}
