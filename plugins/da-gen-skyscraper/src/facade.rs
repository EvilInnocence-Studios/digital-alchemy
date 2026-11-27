//! Instanced modular facade detailing (curtain-wall mullions, Art Deco pilasters,
//! diagrid struts, brutalist sun-shade frames) and ground-floor street lobby canopy.

use da_ir::{InstanceBatch, InstancePrototype, MeshData, Transform};
use da_stdlib::{SeedStream, box_mesh, merge_meshes};
use glam::{Quat, Vec3};

use crate::massing::{MaterialSlots, TowerTier};

pub struct FacadeOutput {
    pub bay_prototype: MeshData,
    pub bay_instances: InstanceBatch,
    pub entrance_mesh: MeshData,
    pub entrance_center_xz: [f32; 2],
    pub entrance_outward_xz: [f32; 2],
}

/// Generates modular facade detail `InstanceBatch` along every tier's perimeter plus
/// a double-height street entrance canopy on the podium's primary frontage edge.
#[allow(clippy::too_many_arguments)]
pub fn build_facade_and_entrance(
    node_id: &str,
    tiers: &[TowerTier],
    facade_style: &str,
    bay_width: f32,
    floor_height: f32,
    mats: MaterialSlots,
    proto_mesh_idx: u32,
    lod: u8,
    seed: SeedStream,
) -> FacadeOutput {
    let bay_proto = build_facade_prototype(node_id, facade_style, bay_width, floor_height, mats);

    let mut batch = InstanceBatch {
        id: format!("{node_id}_facade_bays"),
        prototype: InstancePrototype::Mesh(proto_mesh_idx),
        translations: Vec::new(),
        rotations_xyzw: Vec::new(),
        scales: Vec::new(),
        per_instance_seed: Vec::new(),
        per_instance_tint: None,
    };

    // LOD 2 (skyline proxy) omits per-bay mullions for ultra-light city blocks.
    if lod < 2 {
        let stride_x = if lod == 0 { bay_width } else { bay_width * 2.0 };
        let floor_step = if lod == 0 { 1usize } else { 2usize };
        let mut inst_counter = 0u64;

        for tier in tiers {
            if tier.is_mechanical || tier.bottom_poly.len() != tier.top_poly.len() {
                continue;
            }
            let n = tier.bottom_poly.len();
            let tier_h = (tier.y_top - tier.y_bottom).max(1.0);
            let floors = tier.floors.max(1);

            for f in (0..floors).step_by(floor_step) {
                // Skip ground floor of podium where lobby colonnade/canopy sits.
                if tier.is_podium && f == 0 {
                    continue;
                }
                let t0 = f as f32 / floors as f32;
                let t1 = ((f + floor_step).min(floors)) as f32 / floors as f32;
                let t_mid = 0.5 * (t0 + t1);
                let y_mid = tier.y_bottom + t_mid * tier_h;
                let actual_h = ((t1 - t0) * tier_h).max(1.0);
                let scale_y = actual_h / floor_height;

                for i in 0..n {
                    let j = (i + 1) % n;
                    let p0 = lerp_2d(tier.bottom_poly[i], tier.top_poly[i], t_mid);
                    let p1 = lerp_2d(tier.bottom_poly[j], tier.top_poly[j], t_mid);
                    let dx = p1[0] - p0[0];
                    let dz = p1[1] - p0[1];
                    let seg_len = (dx * dx + dz * dz).sqrt();
                    if seg_len < stride_x * 0.6 {
                        continue;
                    }

                    // Outward normal for CCW XZ edge (dx, dz) is (-dz, +dx).
                    let out_x = -dz / seg_len;
                    let out_z = dx / seg_len;
                    // Align local +Z with outward normal => yaw = atan2(out_x, out_z).
                    let yaw = out_x.atan2(out_z);
                    let q = Quat::from_rotation_y(yaw);

                    let bay_count = (seg_len / stride_x).floor().max(1.0) as usize;
                    let actual_bay_w = seg_len / bay_count as f32;
                    let scale_x = actual_bay_w / bay_width;

                    for b in 0..bay_count {
                        let frac = (b as f32 + 0.5) / bay_count as f32;
                        let px = p0[0] + dx * frac + out_x * 0.05;
                        let pz = p0[1] + dz * frac + out_z * 0.05;
                        batch.push_transform(
                            Transform {
                                translation: [px, y_mid, pz],
                                rotation_xyzw: q.to_array(),
                                scale: [scale_x, scale_y, 1.0],
                            },
                            seed.derive_u64(inst_counter).as_u32(),
                        );
                        inst_counter += 1;
                    }
                }
            }
        }
    }

    // Build grand double-height lobby entrance canopy on the base tier's longest edge.
    let (entrance_mesh, entrance_center_xz, entrance_outward_xz) =
        build_street_entrance(node_id, tiers.first(), mats);

    FacadeOutput {
        bay_prototype: bay_proto,
        bay_instances: batch,
        entrance_mesh,
        entrance_center_xz,
        entrance_outward_xz,
    }
}

/// Builds a single modular facade bay prototype centered at origin (local +Z faces outward).
fn build_facade_prototype(
    node_id: &str,
    facade_style: &str,
    bay_w: f32,
    bay_h: f32,
    mats: MaterialSlots,
) -> MeshData {
    let hw = bay_w * 0.5;
    let hh = bay_h * 0.5;

    match facade_style {
        "art_deco_stone" => {
            // Deep projecting stone piers on left/right + recessed spandrel transom.
            let pier_l = box_mesh("pier_l", [-hw, -hh, -0.05], [-hw + 0.36, hh, 0.34], mats.structure);
            let pier_r = box_mesh("pier_r", [hw - 0.36, -hh, -0.05], [hw, hh, 0.34], mats.structure);
            let spandrel = box_mesh("spandrel", [-hw + 0.36, -hh, -0.02], [hw - 0.36, -hh + 0.65, 0.22], mats.structure);
            let mullion = box_mesh("mullion", [-0.04, -hh + 0.65, 0.0], [0.04, hh, 0.14], mats.metal);
            merge_meshes(
                format!("{node_id}_bay_art_deco"),
                &[&pier_l, &pier_r, &spandrel, &mullion],
            )
        }
        "diagrid_modern" => {
            // Diagonal steel exoskeleton V-braces across the bay + floor node collar.
            let post_l = box_mesh("node_l", [-hw, -hh, -0.02], [-hw + 0.14, hh, 0.24], mats.metal);
            let rail_b = box_mesh("rail_b", [-hw, -hh, 0.0], [hw, -hh + 0.18, 0.22], mats.metal);
            let diag_a = build_angled_strut(
                "diag_a",
                Vec3::new(-hw, -hh, 0.14),
                Vec3::new(0.0, hh, 0.14),
                0.14,
                mats.metal,
            );
            let diag_b = build_angled_strut(
                "diag_b",
                Vec3::new(hw, -hh, 0.14),
                Vec3::new(0.0, hh, 0.14),
                0.14,
                mats.metal,
            );
            merge_meshes(
                format!("{node_id}_bay_diagrid"),
                &[&post_l, &rail_b, &diag_a, &diag_b],
            )
        }
        "brutalist_grid" => {
            // Deep concrete sun-shading shadow-box frame.
            let left = box_mesh("b_l", [-hw, -hh, -0.05], [-hw + 0.28, hh, 0.55], mats.structure);
            let right = box_mesh("b_r", [hw - 0.28, -hh, -0.05], [hw, hh, 0.55], mats.structure);
            let top = box_mesh("b_t", [-hw, hh - 0.26, -0.05], [hw, hh, 0.55], mats.structure);
            let bot = box_mesh("b_b", [-hw, -hh, -0.05], [hw, -hh + 0.34, 0.55], mats.structure);
            merge_meshes(
                format!("{node_id}_bay_brutalist"),
                &[&left, &right, &top, &bot],
            )
        }
        _ => {
            // Glass Curtain Wall: sleek vertical aluminum fin + horizontal transom.
            let fin_l = box_mesh("fin_l", [-hw, -hh, -0.02], [-hw + 0.09, hh, 0.22], mats.metal);
            let fin_mid = box_mesh("fin_mid", [-0.035, -hh, -0.02], [0.035, hh, 0.14], mats.metal);
            let transom = box_mesh("transom", [-hw, -hh, -0.02], [hw, -hh + 0.16, 0.18], mats.metal);
            merge_meshes(
                format!("{node_id}_bay_curtain"),
                &[&fin_l, &fin_mid, &transom],
            )
        }
    }
}

/// Builds a quad-box structural strut oriented between `a` and `b`.
fn build_angled_strut(id: &str, a: Vec3, b: Vec3, thickness: f32, mat: u32) -> MeshData {
    let dir = b - a;
    let len = dir.length().max(1e-3);
    let mid = (a + b) * 0.5;
    let axis = dir / len;
    let right = axis.cross(Vec3::Z).normalize_or_zero();
    let ht = thickness * 0.5;

    let mut mesh = box_mesh(id, [-ht, -len * 0.5, -ht], [ht, len * 0.5, ht], mat);
    let basis_x = right;
    let basis_y = axis;
    let basis_z = Vec3::Z;
    for p in &mut mesh.positions {
        let v = basis_x * p[0] + basis_y * p[1] + basis_z * p[2] + mid;
        *p = v.to_array();
    }
    for n in &mut mesh.normals {
        let vn = (basis_x * n[0] + basis_y * n[1] + basis_z * n[2]).normalize_or_zero();
        *n = vn.to_array();
    }
    mesh
}

fn build_street_entrance(
    node_id: &str,
    base_tier: Option<&TowerTier>,
    mats: MaterialSlots,
) -> (MeshData, [f32; 2], [f32; 2]) {
    let Some(tier) = base_tier else {
        return (
            MeshData {
                id: format!("{node_id}_entrance"),
                ..Default::default()
            },
            [0.0, 0.0],
            [0.0, 1.0],
        );
    };

    // Pick longest edge on the base polygon as the street entrance frontage.
    let poly = &tier.bottom_poly;
    let n = poly.len();
    let mut best_i = 0usize;
    let mut best_len_sq = -1.0f32;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let lsq = dx * dx + dz * dz;
        if lsq > best_len_sq {
            best_len_sq = lsq;
            best_i = i;
        }
    }

    let p0 = poly[best_i];
    let p1 = poly[(best_i + 1) % n];
    let dx = p1[0] - p0[0];
    let dz = p1[1] - p0[1];
    let seg_len = (dx * dx + dz * dz).sqrt().max(1.0);
    let dir_u = [dx / seg_len, dz / seg_len];
    let out_n = [-dz / seg_len, dx / seg_len];
    let mid = [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])];

    let canopy_w = (seg_len * 0.42).clamp(4.5, 11.0);
    let canopy_h = (tier.y_top - tier.y_bottom).clamp(3.4, 4.8);
    let canopy_d = 3.2f32;

    // Build entrance canopy + twin piers + glass vestibule in local space, then transform to edge.
    let roof = box_mesh(
        "canopy_roof",
        [-canopy_w * 0.5, canopy_h, -0.1],
        [canopy_w * 0.5, canopy_h + 0.35, canopy_d],
        mats.metal,
    );
    let col_l = box_mesh(
        "canopy_col_l",
        [-canopy_w * 0.46, 0.0, canopy_d - 0.5],
        [-canopy_w * 0.46 + 0.35, canopy_h, canopy_d - 0.15],
        mats.structure,
    );
    let col_r = box_mesh(
        "canopy_col_r",
        [canopy_w * 0.46 - 0.35, 0.0, canopy_d - 0.5],
        [canopy_w * 0.46, canopy_h, canopy_d - 0.15],
        mats.structure,
    );
    let portal = box_mesh(
        "lobby_portal",
        [-canopy_w * 0.36, 0.0, -0.05],
        [canopy_w * 0.36, canopy_h - 0.1, 0.35],
        mats.glass,
    );
    let mut mesh = merge_meshes(
        format!("{node_id}_entrance"),
        &[&roof, &col_l, &col_r, &portal],
    );

    // Transform local X -> dir_u, local Y -> +Y, local Z -> out_n.
    let bx = Vec3::new(dir_u[0], 0.0, dir_u[1]);
    let by = Vec3::Y;
    let bz = Vec3::new(out_n[0], 0.0, out_n[1]);
    let origin = Vec3::new(mid[0], tier.y_bottom, mid[1]);
    for p in &mut mesh.positions {
        let wp = bx * p[0] + by * p[1] + bz * p[2] + origin;
        *p = wp.to_array();
    }
    for norm in &mut mesh.normals {
        let wn = (bx * norm[0] + by * norm[1] + bz * norm[2]).normalize_or_zero();
        *norm = wn.to_array();
    }

    (mesh, mid, out_n)
}

fn lerp_2d(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
