//! Lot-to-footprint derivation, multi-profile vertical tier massing, setback parapets,
//! mechanical bands, and rooftop crown/spire geometry.

use da_ir::MeshData;
use da_stdlib::{
    OrientedFrame2D, SeedStream, box_mesh, chamfer_polygon_2d, ensure_ccw_xz, inset_polygon_2d,
    loft_polygon_ring, merge_meshes, polygon_centroid_2d, rect_polygon_2d,
    scale_rotate_polygon_2d, signed_area_xz,
};
use rand::Rng;

#[derive(Debug, Clone)]
pub struct TowerTier {
    pub name: String,
    pub bottom_poly: Vec<[f32; 2]>,
    pub top_poly: Vec<[f32; 2]>,
    pub y_bottom: f32,
    pub y_top: f32,
    pub floors: usize,
    pub is_mechanical: bool,
    pub is_podium: bool,
}

#[derive(Debug, Clone)]
pub struct SkyscraperConfig {
    pub footprint_style: String,
    pub lot_coverage: f32,
    pub podium_floors: usize,
    pub lobby_height: f32,
    pub total_floors: usize,
    pub floor_height: f32,
    pub profile_style: String,
    pub tier_count: usize,
    pub setback_strength: f32,
    pub twist_total_deg: f32,
    pub mechanical_interval: usize,
    pub crown_style: String,
    pub spire_height: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct MaterialSlots {
    pub glass: u32,
    pub structure: u32,
    pub metal: u32,
    pub dark_louver: u32,
    pub roof: u32,
    pub crown_accent: u32,
}

/// Derives a seed-varied CCW ground-level building podium footprint inside `lot_poly`
/// according to `footprint_style` and `lot_coverage`.
pub fn generate_building_footprint(
    lot_poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    footprint_style: &str,
    lot_coverage: f32,
    seed: SeedStream,
) -> Vec<[f32; 2]> {
    let mut rng = seed.derive_str("footprint").into_rng();
    let style = if footprint_style == "auto" {
        let choices = ["rectangle", "chamfered", "l_shape", "cruciform", "lot_inset"];
        choices[rng.gen_range(0..choices.len())]
    } else {
        footprint_style
    };

    // Seed-driven aspect ratio and position variation strictly clamped inside the lot.
    let base_scale = (lot_coverage * rng.gen_range(0.90..1.10)).clamp(0.35, 0.94).sqrt();
    let aspect_bias = rng.gen_range(0.84..1.18);
    let u_span = (frame.width_u() * base_scale * aspect_bias)
        .clamp(10.0, frame.width_u() * 0.93);
    let v_span = (frame.depth_v() * base_scale / aspect_bias)
        .clamp(10.0, frame.depth_v() * 0.93);
    let [cu, cv] = frame.center_local();

    let u_slack = (frame.width_u() - u_span).max(0.0);
    let v_slack = (frame.depth_v() - v_span).max(0.0);
    let cu_shifted = cu + u_slack * rng.gen_range(-0.28..0.28);
    // Gentle rear bias so the street frontage (-v side) enjoys a deeper entrance plaza,
    // while still varying organically by seed.
    let cv_shifted = cv + v_slack * rng.gen_range(-0.10..0.28);

    match style {
        "lot_inset" => {
            let min_dim = frame.width_u().min(frame.depth_v());
            let inset_factor = rng.gen_range(0.82..1.20);
            let inset_dist = ((1.0 - base_scale) * min_dim * 0.5 * inset_factor)
                .clamp(1.5, min_dim * 0.34);
            let inset = inset_polygon_2d(lot_poly, inset_dist);
            if rng.gen_bool(0.45) {
                chamfer_polygon_2d(&inset, rng.gen_range(0.10..0.24))
            } else {
                inset
            }
        }
        "chamfered" => {
            let rect = local_rect_world(frame, cu_shifted, cv_shifted, u_span, v_span);
            let chamfer_ratio = rng.gen_range(0.10..0.32);
            chamfer_polygon_2d(&rect, chamfer_ratio)
        }
        "l_shape" => {
            let hu = u_span * 0.5;
            let hv = v_span * 0.5;
            let wing_u = u_span * rng.gen_range(0.36..0.58);
            let wing_v = v_span * rng.gen_range(0.36..0.58);
            let sign_u = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
            let sign_v = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
            let raw_local = [
                [-hu, -hv],
                [-hu, hv],
                [hu, hv],
                [hu, hv - wing_v],
                [-hu + wing_u, hv - wing_v],
                [-hu + wing_u, -hv],
            ];
            let world: Vec<[f32; 2]> = raw_local
                .iter()
                .map(|&[du, dv]| frame.to_world(cu_shifted + du * sign_u, cv_shifted + dv * sign_v))
                .collect();
            ensure_ccw_xz(&world)
        }
        "cruciform" => {
            let hu = u_span * 0.5;
            let hv = v_span * 0.5;
            let arm_u = hu * rng.gen_range(0.36..0.60);
            let arm_v = hv * rng.gen_range(0.36..0.60);
            let pts_local = [
                [cu_shifted - arm_u, cv_shifted - hv],
                [cu_shifted - arm_u, cv_shifted - arm_v],
                [cu_shifted - hu, cv_shifted - arm_v],
                [cu_shifted - hu, cv_shifted + arm_v],
                [cu_shifted - arm_u, cv_shifted + arm_v],
                [cu_shifted - arm_u, cv_shifted + hv],
                [cu_shifted + arm_u, cv_shifted + hv],
                [cu_shifted + arm_u, cv_shifted + arm_v],
                [cu_shifted + hu, cv_shifted + arm_v],
                [cu_shifted + hu, cv_shifted - arm_v],
                [cu_shifted + arm_u, cv_shifted - arm_v],
                [cu_shifted + arm_u, cv_shifted - hv],
            ];
            let world: Vec<[f32; 2]> = pts_local
                .iter()
                .map(|&[u, v]| frame.to_world(u, v))
                .collect();
            ensure_ccw_xz(&world)
        }
        _ => {
            // "rectangle": vary between crisp rectangular slab and subtle T-wing / notched podium.
            if rng.gen_bool(0.42) {
                let hu = u_span * 0.5;
                let hv = v_span * 0.5;
                let stem_u = hu * rng.gen_range(0.48..0.72);
                let head_v = v_span * rng.gen_range(0.38..0.56);
                let flip_v = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
                let raw_local = [
                    [-stem_u, -hv],
                    [-stem_u, hv - head_v],
                    [-hu, hv - head_v],
                    [-hu, hv],
                    [hu, hv],
                    [hu, hv - head_v],
                    [stem_u, hv - head_v],
                    [stem_u, -hv],
                ];
                let world: Vec<[f32; 2]> = raw_local
                    .iter()
                    .map(|&[du, dv]| frame.to_world(cu_shifted + du, cv_shifted + dv * flip_v))
                    .collect();
                ensure_ccw_xz(&world)
            } else {
                local_rect_world(frame, cu_shifted, cv_shifted, u_span, v_span)
            }
        }
    }
}

fn local_rect_world(
    frame: &OrientedFrame2D,
    cu: f32,
    cv: f32,
    u_span: f32,
    v_span: f32,
) -> Vec<[f32; 2]> {
    let hu = u_span * 0.5;
    let hv = v_span * 0.5;
    let pts = [
        frame.to_world(cu - hu, cv - hv),
        frame.to_world(cu - hu, cv + hv),
        frame.to_world(cu + hu, cv + hv),
        frame.to_world(cu + hu, cv - hv),
    ];
    ensure_ccw_xz(&pts)
}

/// Builds the full vertical stack of tower tiers (podium, multiple profile-changing shaft tiers,
/// and interstitial mechanical louver bands), with strong seed-driven variation in tier heights
/// and profile transformations.
pub fn build_tower_tiers(
    podium_poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    cfg: &SkyscraperConfig,
    seed: SeedStream,
) -> Vec<TowerTier> {
    let mut rng = seed.derive_str("tiers").into_rng();
    let mut tiers = Vec::new();
    let mut cursor_y = 0.0f32;

    // 1. Podium / Lobby Zone.
    let podium_floors = cfg.podium_floors.min(cfg.total_floors.saturating_sub(4));
    if podium_floors > 0 {
        let podium_h = cfg.lobby_height + (podium_floors.saturating_sub(1) as f32) * cfg.floor_height;
        tiers.push(TowerTier {
            name: "podium".to_string(),
            bottom_poly: podium_poly.to_vec(),
            top_poly: podium_poly.to_vec(),
            y_bottom: cursor_y,
            y_top: cursor_y + podium_h,
            floors: podium_floors,
            is_mechanical: false,
            is_podium: true,
        });
        cursor_y += podium_h;
    }

    let shaft_floors = cfg.total_floors.saturating_sub(podium_floors).max(4);
    let tier_count = cfg.tier_count.clamp(2, 6);

    // Special case: bundled tubes builds clustered vertical tubes terminating at staggered heights.
    if cfg.profile_style == "bundled_tubes" {
        return build_bundled_tube_tiers(podium_poly, frame, cfg, tiers, cursor_y, shaft_floors, &mut rng);
    }

    // Seed-varied floor distribution across tiers (preserving at least 2 floors per tier).
    let raw_weights: Vec<f32> = (0..tier_count)
        .map(|t| {
            let base = (1.22 - 0.11 * t as f32).max(0.55);
            base * rng.gen_range(0.55..1.55)
        })
        .collect();
    let total_w: f32 = raw_weights.iter().sum::<f32>().max(0.001);

    let mut tier_floors = Vec::with_capacity(tier_count);
    let mut remaining = shaft_floors;
    for (t, &w) in raw_weights.iter().enumerate() {
        let left_tiers = tier_count - t;
        let share = if left_tiers == 1 {
            remaining.max(2)
        } else {
            let min_reserve = (left_tiers - 1) * 2;
            let ideal = ((shaft_floors as f32) * (w / total_w)).round() as usize;
            ideal.clamp(2, remaining.saturating_sub(min_reserve).max(2))
        };
        tier_floors.push(share);
        remaining = remaining.saturating_sub(share);
    }

    // Compute initial tower shaft polygon with seed-driven setback & subtle asymmetry from podium.
    let mut current_poly = if podium_floors > 0 {
        let c = polygon_centroid_2d(podium_poly);
        let init_shrink_u = (1.0 - cfg.setback_strength * rng.gen_range(0.35..0.85)).clamp(0.62, 0.94);
        let init_shrink_v = (1.0 - cfg.setback_strength * rng.gen_range(0.35..0.85)).clamp(0.62, 0.94);
        let shift_u = frame.width_u() * rng.gen_range(-0.07..0.07);
        let shift_v = frame.depth_v() * rng.gen_range(-0.05..0.09);
        let offset = [
            frame.axis_u[0] * shift_u + frame.axis_v[0] * shift_v,
            frame.axis_u[1] * shift_u + frame.axis_v[1] * shift_v,
        ];
        let mut shaft = scale_rotate_polygon_2d(podium_poly, c, init_shrink_u, init_shrink_v, 0.0, offset);
        // Occasionally transition from a rectangular/L podium into a chamfered tower shaft.
        if shaft.len() == 4 && rng.gen_bool(0.35) {
            shaft = chamfer_polygon_2d(&shaft, rng.gen_range(0.14..0.28));
        }
        shaft
    } else {
        podium_poly.to_vec()
    };

    let mut cumulative_floors = podium_floors;
    // Seed-modulated twist direction/curve for twisted_sculptural & mixed styles.
    let twist_sign = if cfg.twist_total_deg < 0.0 || rng.gen_bool(0.45) {
        -1.0
    } else {
        1.0
    };
    let total_twist_rad =
        (cfg.twist_total_deg.abs() * rng.gen_range(0.75..1.35)).to_radians() * twist_sign;

    for (t_idx, &fl_count) in tier_floors.iter().enumerate() {
        // Optional recessed mechanical louver band at major tier transitions.
        if t_idx > 0
            && cfg.mechanical_interval > 0
            && (cumulative_floors >= cfg.mechanical_interval || t_idx == tier_count / 2)
        {
            let mech_poly = inset_polygon_2d(&current_poly, rng.gen_range(0.28..0.52));
            let mech_h = (cfg.floor_height * rng.gen_range(0.85..1.15)).max(3.0);
            tiers.push(TowerTier {
                name: format!("mechanical_{t_idx}"),
                bottom_poly: mech_poly.clone(),
                top_poly: mech_poly,
                y_bottom: cursor_y,
                y_top: cursor_y + mech_h,
                floors: 1,
                is_mechanical: true,
                is_podium: false,
            });
            cursor_y += mech_h;
        }

        // Apply profile change for tiers >= 1.
        if t_idx > 0 {
            current_poly = morph_profile_for_tier(
                &current_poly,
                frame,
                &cfg.profile_style,
                t_idx,
                tier_count,
                cfg.setback_strength,
                &mut rng,
            );
        }

        // Twisted / tapered styles subdivide or loft smoothly so twist/taper reads cleanly!
        let mixed_twist = cfg.profile_style == "mixed"
            && cfg.twist_total_deg.abs() > 1.0
            && rng.gen_bool(0.40);
        let mixed_taper = cfg.profile_style == "mixed" && !mixed_twist && rng.gen_bool(0.35);

        if cfg.profile_style == "twisted_sculptural" || mixed_twist {
            let sub_segs = (fl_count / 3).clamp(2, 6);
            let sub_h = (fl_count as f32 * cfg.floor_height) / sub_segs as f32;
            let tier_twist_mult = rng.gen_range(0.65..1.45);
            let seg_twist = ((total_twist_rad / tier_count as f32) * tier_twist_mult) / sub_segs as f32;
            let seg_taper_u = 1.0 - (cfg.setback_strength * rng.gen_range(0.12..0.42)) / sub_segs as f32;
            let seg_taper_v = 1.0 - (cfg.setback_strength * rng.gen_range(0.12..0.42)) / sub_segs as f32;
            let center = polygon_centroid_2d(&current_poly);

            for s in 0..sub_segs {
                let next_poly = scale_rotate_polygon_2d(
                    &current_poly,
                    center,
                    seg_taper_u,
                    seg_taper_v,
                    seg_twist,
                    [0.0, 0.0],
                );
                tiers.push(TowerTier {
                    name: format!("tier_{t_idx}_seg_{s}"),
                    bottom_poly: current_poly,
                    top_poly: next_poly.clone(),
                    y_bottom: cursor_y,
                    y_top: cursor_y + sub_h,
                    floors: (fl_count / sub_segs).max(1),
                    is_mechanical: false,
                    is_podium: false,
                });
                current_poly = next_poly;
                cursor_y += sub_h;
            }
        } else if cfg.profile_style == "tapered_modern" || mixed_taper {
            let tier_h = fl_count as f32 * cfg.floor_height;
            let center = polygon_centroid_2d(&current_poly);
            let taper_u = (1.0 - cfg.setback_strength * rng.gen_range(0.22..0.62)).clamp(0.70, 0.96);
            let taper_v = (1.0 - cfg.setback_strength * rng.gen_range(0.22..0.62)).clamp(0.70, 0.96);
            // Asymmetric lean/slant (one facade nearly vertical, opposite sloping inward).
            let slant_u = frame.width_u() * cfg.setback_strength * rng.gen_range(-0.08..0.08);
            let slant_v = frame.depth_v() * cfg.setback_strength * rng.gen_range(-0.08..0.08);
            let offset = [
                frame.axis_u[0] * slant_u + frame.axis_v[0] * slant_v,
                frame.axis_u[1] * slant_u + frame.axis_v[1] * slant_v,
            ];
            let top_poly = scale_rotate_polygon_2d(&current_poly, center, taper_u, taper_v, 0.0, offset);
            tiers.push(TowerTier {
                name: format!("tier_{t_idx}"),
                bottom_poly: current_poly,
                top_poly: top_poly.clone(),
                y_bottom: cursor_y,
                y_top: cursor_y + tier_h,
                floors: fl_count,
                is_mechanical: false,
                is_podium: false,
            });
            current_poly = top_poly;
            cursor_y += tier_h;
        } else {
            let tier_h = fl_count as f32 * cfg.floor_height;
            tiers.push(TowerTier {
                name: format!("tier_{t_idx}"),
                bottom_poly: current_poly.clone(),
                top_poly: current_poly.clone(),
                y_bottom: cursor_y,
                y_top: cursor_y + tier_h,
                floors: fl_count,
                is_mechanical: false,
                is_podium: false,
            });
            cursor_y += tier_h;
        }

        cumulative_floors += fl_count;
    }

    tiers
}

fn morph_profile_for_tier(
    prev_poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    profile_style: &str,
    tier_idx: usize,
    tier_count: usize,
    strength: f32,
    rng: &mut impl Rng,
) -> Vec<[f32; 2]> {
    let center = polygon_centroid_2d(prev_poly);
    let base_shrink = (1.0 - strength).clamp(0.58, 0.92);

    match profile_style {
        "setback_art_deco" => {
            // Seed-varied Art Deco setbacks: independent U/V stepping, optional asymmetric
            // shoulder shift (30 Rock / Chrysler feel), and occasional corner chamfer morph.
            let su = (1.0 - strength * rng.gen_range(0.55..1.35)).clamp(0.56, 0.94);
            let sv = (1.0 - strength * rng.gen_range(0.55..1.35)).clamp(0.56, 0.94);
            let asym = if rng.gen_bool(0.55) {
                let mag = frame.width_u().min(frame.depth_v()) * strength * rng.gen_range(-0.18..0.18);
                if rng.gen_bool(0.5) {
                    [frame.axis_u[0] * mag, frame.axis_u[1] * mag]
                } else {
                    [frame.axis_v[0] * mag, frame.axis_v[1] * mag]
                }
            } else {
                [0.0, 0.0]
            };

            let mut next = scale_rotate_polygon_2d(prev_poly, center, su, sv, 0.0, asym);
            if prev_poly.len() <= 6 && (tier_idx == 1 || tier_idx + 1 == tier_count) && rng.gen_bool(0.55) {
                next = chamfer_polygon_2d(&next, rng.gen_range(0.12..0.28));
            }
            next
        }
        "tapered_modern" => {
            let su = (1.0 - strength * rng.gen_range(0.20..0.75)).clamp(0.72, 0.95);
            let sv = (1.0 - strength * rng.gen_range(0.20..0.75)).clamp(0.72, 0.95);
            let mut next = scale_rotate_polygon_2d(prev_poly, center, su, sv, 0.0, [0.0, 0.0]);
            if next.len() <= 5 && rng.gen_bool(0.55) {
                next = chamfer_polygon_2d(&next, rng.gen_range(0.14..0.30));
            }
            next
        }
        "cantilever_shift" => {
            // Bold randomized horizontal shifts (U, V, or diagonal) and alternating slab proportions.
            let min_dim = frame.width_u().min(frame.depth_v());
            let shift_mag = (min_dim * strength * rng.gen_range(0.16..0.40)).clamp(1.2, 6.0);
            let angle_pick = rng.gen_range(0..8);
            let (du, dv) = match angle_pick {
                0 => (1.0, 0.0),
                1 => (-1.0, 0.0),
                2 => (0.0, 1.0),
                3 => (0.0, -1.0),
                4 => (0.707, 0.707),
                5 => (-0.707, 0.707),
                6 => (0.707, -0.707),
                _ => (-0.707, -0.707),
            };
            let offset = [
                (frame.axis_u[0] * du + frame.axis_v[0] * dv) * shift_mag,
                (frame.axis_u[1] * du + frame.axis_v[1] * dv) * shift_mag,
            ];
            let su = (base_shrink * rng.gen_range(0.84..1.08)).clamp(0.58, 0.96);
            let sv = (base_shrink * rng.gen_range(0.84..1.08)).clamp(0.58, 0.96);
            scale_rotate_polygon_2d(prev_poly, center, su, sv, 0.0, offset)
        }
        "twisted_sculptural" => {
            let su = (1.0 - strength * rng.gen_range(0.20..0.65)).clamp(0.72, 0.95);
            let sv = (1.0 - strength * rng.gen_range(0.20..0.65)).clamp(0.72, 0.95);
            let step_rot = rng.gen_range(-0.18..0.18);
            let mut next = scale_rotate_polygon_2d(prev_poly, center, su, sv, step_rot, [0.0, 0.0]);
            if next.len() == 4 && tier_idx == 1 && rng.gen_bool(0.50) {
                next = chamfer_polygon_2d(&next, rng.gen_range(0.15..0.30));
            }
            next
        }
        "mixed" => {
            let pick = rng.gen_range(0..4);
            match pick {
                0 => {
                    let s = scale_rotate_polygon_2d(
                        prev_poly,
                        center,
                        (base_shrink * rng.gen_range(0.88..1.05)).clamp(0.60, 0.94),
                        (base_shrink * rng.gen_range(0.88..1.05)).clamp(0.60, 0.94),
                        0.0,
                        [0.0, 0.0],
                    );
                    if s.len() <= 6 {
                        chamfer_polygon_2d(&s, rng.gen_range(0.14..0.28))
                    } else {
                        s
                    }
                }
                1 => {
                    let shift = frame.width_u().min(frame.depth_v()) * strength * rng.gen_range(0.16..0.34);
                    let sign = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
                    let off = if rng.gen_bool(0.5) {
                        [frame.axis_u[0] * shift * sign, frame.axis_u[1] * shift * sign]
                    } else {
                        [frame.axis_v[0] * shift * sign, frame.axis_v[1] * shift * sign]
                    };
                    scale_rotate_polygon_2d(
                        prev_poly,
                        center,
                        (base_shrink * rng.gen_range(0.85..1.04)).clamp(0.60, 0.95),
                        (base_shrink * rng.gen_range(0.85..1.04)).clamp(0.60, 0.95),
                        0.0,
                        off,
                    )
                }
                2 => {
                    let rot = rng.gen_range(-0.35..0.35);
                    scale_rotate_polygon_2d(prev_poly, center, base_shrink, base_shrink, rot, [0.0, 0.0])
                }
                _ => scale_rotate_polygon_2d(
                    prev_poly,
                    center,
                    (base_shrink + rng.gen_range(-0.08..0.06)).clamp(0.58, 0.95),
                    (base_shrink + rng.gen_range(-0.08..0.06)).clamp(0.58, 0.95),
                    0.0,
                    [0.0, 0.0],
                ),
            }
        }
        _ => scale_rotate_polygon_2d(prev_poly, center, base_shrink, base_shrink, 0.0, [0.0, 0.0]),
    }
}

/// Builds a Willis/Sears-Tower style bundled-tube composition: seed-varied grid of clustered
/// vertical sub-towers rising from the podium and terminating at staggered profile heights.
#[allow(clippy::too_many_arguments)]
fn build_bundled_tube_tiers(
    podium_poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    cfg: &SkyscraperConfig,
    mut tiers: Vec<TowerTier>,
    base_y: f32,
    shaft_floors: usize,
    rng: &mut impl Rng,
) -> Vec<TowerTier> {
    let center = polygon_centroid_2d(podium_poly);
    let [cu, cv] = frame.to_local(center);
    let area = signed_area_xz(podium_poly).max(64.0);
    let span_u = (area.sqrt() * rng.gen_range(0.85..1.15))
        .clamp(12.0, frame.width_u() * 0.86);
    let span_v = (area.sqrt() * rng.gen_range(0.85..1.15))
        .clamp(12.0, frame.depth_v() * 0.86);

    // Vary cluster grid topology by seed: 2x2, 2x3, 3x2, or 3x3 bundled tubes!
    let (nx, nz): (usize, usize) = match rng.gen_range(0..4) {
        0 => (2, 2),
        1 => (2, 3),
        2 => (3, 2),
        _ => (3, 3),
    };
    let cell_u = span_u / nx as f32;
    let cell_v = span_v / nz as f32;

    // Pick a seed-driven focal peak cell (center, edge, or corner) so silhouette leans distinctly!
    let peak_x = rng.gen_range(0..nx);
    let peak_z = rng.gen_range(0..nz);
    let max_dist = ((nx as f32).hypot(nz as f32)).max(1.0);
    let max_h = shaft_floors as f32 * cfg.floor_height;

    for gx in 0..nx {
        for gz in 0..nz {
            let is_peak = gx == peak_x && gz == peak_z;
            let dist = ((gx as f32 - peak_x as f32).hypot(gz as f32 - peak_z as f32)) / max_dist;
            let frac = if is_peak {
                1.0
            } else {
                // Occasionally omit a far corner tube for dramatic L/stepped bundled silhouettes.
                if nx * nz >= 6 && dist > 0.65 && rng.gen_bool(0.28) {
                    continue;
                }
                let base = 0.92 - dist * rng.gen_range(0.42..0.78);
                (base + rng.gen_range(-0.14..0.14)).clamp(0.24, 0.94)
            };
            let tube_floors = ((shaft_floors as f32) * frac).round().max(3.0) as usize;
            let tube_h = (max_h * frac).max(cfg.floor_height * 3.0);
            let u0 = cu + (gx as f32 - (nx as f32 - 1.0) * 0.5) * cell_u;
            let v0 = cv + (gz as f32 - (nz as f32 - 1.0) * 0.5) * cell_v;
            let poly = local_rect_world(frame, u0, v0, cell_u * 0.98, cell_v * 0.98);
            tiers.push(TowerTier {
                name: format!("tube_{gx}_{gz}"),
                bottom_poly: poly.clone(),
                top_poly: poly,
                y_bottom: base_y,
                y_top: base_y + tube_h,
                floors: tube_floors,
                is_mechanical: false,
                is_podium: false,
            });
        }
    }

    tiers
}

/// Generates solid lofted structural meshes for every tier, setback parapet ledges, and crown/spire.
pub fn build_massing_and_crown_meshes(
    tiers: &[TowerTier],
    frame: &OrientedFrame2D,
    cfg: &SkyscraperConfig,
    mats: MaterialSlots,
    lod: u8,
    seed: SeedStream,
) -> (MeshData, MeshData) {
    let mut shell_parts = Vec::new();

    for tier in tiers {
        let wall_mat = if tier.is_mechanical {
            mats.dark_louver
        } else if tier.is_podium {
            mats.structure
        } else {
            mats.glass
        };

        // Main lofted tier body.
        shell_parts.push(loft_polygon_ring(
            format!("body_{}", tier.name),
            &tier.bottom_poly,
            &tier.top_poly,
            tier.y_bottom,
            tier.y_top,
            wall_mat,
            Some(mats.roof),
            Some(mats.structure),
        ));

        // Horizontal floor spandrel belt bands (skip on mechanical floors & LOD >= 2).
        if !tier.is_mechanical && lod < 2 && tier.floors >= 2 {
            let step = if lod == 0 { 1 } else { 2 };
            let dh = (tier.y_top - tier.y_bottom) / tier.floors as f32;
            let band_h = (dh * 0.16).clamp(0.35, 0.75);
            for f in (1..tier.floors).step_by(step) {
                let t = f as f32 / tier.floors as f32;
                let fy = tier.y_bottom + f as f32 * dh;
                let ring = lerp_polygon(&tier.bottom_poly, &tier.top_poly, t);
                let proud = inset_polygon_2d(&ring, -0.09);
                shell_parts.push(loft_polygon_ring(
                    format!("spandrel_{}_{f}", tier.name),
                    &proud,
                    &proud,
                    fy - band_h * 0.5,
                    fy + band_h * 0.5,
                    mats.metal,
                    Some(mats.metal),
                    Some(mats.metal),
                ));
            }
        }

        // Perimeter setback parapet lip on every tier roof.
        let parapet_h = if tier.is_podium { 1.2 } else { 0.95 };
        let outer_p = inset_polygon_2d(&tier.top_poly, -0.06);
        shell_parts.push(loft_polygon_ring(
            format!("parapet_{}", tier.name),
            &outer_p,
            &outer_p,
            tier.y_top,
            tier.y_top + parapet_h,
            mats.structure,
            Some(mats.metal),
            None,
        ));
    }

    let shell_refs: Vec<&MeshData> = shell_parts.iter().collect();
    let shaft_mesh = merge_meshes("skyscraper_massing", &shell_refs);

    // Crown & rooftop mechanical units sit on the highest tier.
    let crown_mesh = if let Some(top_tier) = tiers
        .iter()
        .max_by(|a, b| a.y_top.total_cmp(&b.y_top))
    {
        build_crown_mesh(top_tier, frame, cfg, mats, lod, seed.derive_str("crown"))
    } else {
        MeshData {
            id: "skyscraper_crown".to_string(),
            ..Default::default()
        }
    };

    (shaft_mesh, crown_mesh)
}

fn build_crown_mesh(
    top_tier: &TowerTier,
    frame: &OrientedFrame2D,
    cfg: &SkyscraperConfig,
    mats: MaterialSlots,
    lod: u8,
    seed: SeedStream,
) -> MeshData {
    let mut rng = seed.into_rng();
    let mut parts = Vec::new();
    let base_y = top_tier.y_top + 0.95;
    let center = polygon_centroid_2d(&top_tier.top_poly);

    match cfg.crown_style.as_str() {
        "stepped_deco" => {
            let step_count = rng.gen_range(2..=5);
            let shrink_step = rng.gen_range(0.64..0.78);
            let mut poly = inset_polygon_2d(&top_tier.top_poly, rng.gen_range(0.4..1.0));
            let mut y = base_y;
            for step in 0..step_count {
                let h = rng.gen_range(2.2..4.2) * (1.0 - step as f32 * 0.10).max(0.5);
                let mat = if step + 1 == step_count {
                    mats.crown_accent
                } else {
                    mats.structure
                };
                parts.push(loft_polygon_ring(
                    format!("crown_step_{step}"),
                    &poly,
                    &poly,
                    y,
                    y + h,
                    mat,
                    Some(mats.roof),
                    None,
                ));
                y += h;
                poly = scale_rotate_polygon_2d(&poly, center, shrink_step, shrink_step, 0.0, [0.0, 0.0]);
            }
        }
        "sloped_glass" => {
            // Iconic angled glass crown tapering to a crisp ridge oriented along a seed-chosen lot axis.
            let c_h = rng.gen_range(7.5..16.5);
            let (su, sv) = if rng.gen_bool(0.5) {
                (rng.gen_range(0.10..0.28), rng.gen_range(0.82..0.96))
            } else {
                (rng.gen_range(0.82..0.96), rng.gen_range(0.10..0.28))
            };
            let lean_dir = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
            let lean_mag = rng.gen_range(0.0..2.8) * lean_dir;
            let offset = if su < sv {
                [frame.axis_u[0] * lean_mag, frame.axis_u[1] * lean_mag]
            } else {
                [frame.axis_v[0] * lean_mag, frame.axis_v[1] * lean_mag]
            };
            let top_ridge = scale_rotate_polygon_2d(&top_tier.top_poly, center, su, sv, 0.0, offset);
            parts.push(loft_polygon_ring(
                "crown_sloped",
                &top_tier.top_poly,
                &top_ridge,
                base_y,
                base_y + c_h,
                mats.glass,
                Some(mats.metal),
                None,
            ));
        }
        "spire" => {
            // Seed-varied multi-step crown pedestal + tapered metallic spire (centered or asymmetric).
            let ped_steps = rng.gen_range(1..=3);
            let mut ped_poly = scale_rotate_polygon_2d(
                &top_tier.top_poly,
                center,
                rng.gen_range(0.48..0.72),
                rng.gen_range(0.48..0.72),
                0.0,
                [0.0, 0.0],
            );
            let mut y = base_y;
            for step in 0..ped_steps {
                let ped_h = rng.gen_range(2.6..4.8);
                let next_ped = scale_rotate_polygon_2d(&ped_poly, center, 0.76, 0.76, 0.0, [0.0, 0.0]);
                parts.push(loft_polygon_ring(
                    format!("crown_pedestal_{step}"),
                    &ped_poly,
                    &next_ped,
                    y,
                    y + ped_h,
                    if step == 0 { mats.structure } else { mats.crown_accent },
                    Some(mats.metal),
                    None,
                ));
                y += ped_h;
                ped_poly = next_ped;
            }

            let mast_off = if rng.gen_bool(0.35) {
                let d = rng.gen_range(-1.8..1.8);
                [center[0] + frame.axis_u[0] * d, center[1] + frame.axis_u[1] * d]
            } else {
                center
            };
            let spire_w = rng.gen_range(1.6..2.8);
            let spire_base = rect_polygon_2d(mast_off, spire_w, spire_w);
            let spire_mid = rect_polygon_2d(mast_off, spire_w * 0.32, spire_w * 0.32);
            let spire_tip = rect_polygon_2d(mast_off, 0.14, 0.14);
            let sh = (cfg.spire_height * rng.gen_range(0.78..1.28)).max(6.0);
            parts.push(loft_polygon_ring(
                "spire_lower",
                &spire_base,
                &spire_mid,
                y,
                y + sh * 0.45,
                mats.metal,
                None,
                None,
            ));
            parts.push(loft_polygon_ring(
                "spire_upper",
                &spire_mid,
                &spire_tip,
                y + sh * 0.45,
                y + sh,
                mats.crown_accent,
                Some(mats.crown_accent),
                None,
            ));

            // Optional secondary radio antenna mast for twin-spire variety!
            if rng.gen_bool(0.35) {
                let sec_off = [
                    center[0] - frame.axis_u[0] * 2.4,
                    center[1] - frame.axis_u[1] * 2.4,
                ];
                let sec_base = rect_polygon_2d(sec_off, 0.7, 0.7);
                let sec_tip = rect_polygon_2d(sec_off, 0.10, 0.10);
                parts.push(loft_polygon_ring(
                    "spire_secondary",
                    &sec_base,
                    &sec_tip,
                    y,
                    y + sh * rng.gen_range(0.55..0.82),
                    mats.metal,
                    Some(mats.crown_accent),
                    None,
                ));
            }
        }
        "helipad" => {
            let pad_size = rng.gen_range(9.5..13.5);
            let pad_poly = chamfer_polygon_2d(&rect_polygon_2d(center, pad_size, pad_size), 0.28);
            parts.push(loft_polygon_ring(
                "helipad_deck",
                &pad_poly,
                &pad_poly,
                base_y + 1.2,
                base_y + 1.75,
                mats.metal,
                Some(mats.roof),
                Some(mats.metal),
            ));
            let plinth_size = pad_size * 0.54;
            let plinth = rect_polygon_2d(center, plinth_size, plinth_size);
            parts.push(loft_polygon_ring(
                "helipad_plinth",
                &plinth,
                &plinth,
                base_y,
                base_y + 1.2,
                mats.dark_louver,
                None,
                None,
            ));
        }
        _ => {
            // Flat parapet + seed-varied recessed mechanical penthouse.
            let ph_u = rng.gen_range(0.42..0.68);
            let ph_v = rng.gen_range(0.42..0.68);
            let ph_h = rng.gen_range(3.2..6.5);
            let ph = scale_rotate_polygon_2d(&top_tier.top_poly, center, ph_u, ph_v, 0.0, [0.0, 0.0]);
            parts.push(loft_polygon_ring(
                "crown_penthouse",
                &ph,
                &ph,
                base_y,
                base_y + ph_h,
                mats.dark_louver,
                Some(mats.roof),
                None,
            ));
        }
    }

    // Rooftop HVAC cooling units on LOD 0/1 (when crown isn't covering the whole roof).
    if lod < 2 && cfg.crown_style != "sloped_glass" && cfg.crown_style != "helipad" {
        let count = rng.gen_range(1..=3);
        for i in 0..count {
            let ox = rng.gen_range(-3.2..3.2);
            let oz = rng.gen_range(-2.6..2.6);
            let w = rng.gen_range(1.2..2.2);
            let d = rng.gen_range(1.4..2.8);
            let h = rng.gen_range(1.5..2.6);
            parts.push(box_mesh(
                format!("hvac_{i}"),
                [center[0] + ox - w * 0.5, base_y, center[1] + oz - d * 0.5],
                [center[0] + ox + w * 0.5, base_y + h, center[1] + oz + d * 0.5],
                mats.dark_louver,
            ));
        }
    }

    let refs: Vec<&MeshData> = parts.iter().collect();
    merge_meshes("skyscraper_crown", &refs)
}

pub fn lerp_polygon(a: &[[f32; 2]], b: &[[f32; 2]], t: f32) -> Vec<[f32; 2]> {
    a.iter()
        .zip(b.iter())
        .map(|(&p0, &p1)| [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t])
        .collect()
}
