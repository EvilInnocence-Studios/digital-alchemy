//! 2D XZ-plane polygon utilities and quad-preserving vertical lofting for architectural
//! footprints, setbacks, corner chamfers, concave cap triangulation, and urban plazas.
//!
//! Convention (Canonical RH, `+Y` Up):
//! A polygon `[(x0, z0), (x1, z1), ...]` is **CCW when viewed from `+Y`** iff
//! `signed_area_xz(poly) > 0.0`, where `signed_area_xz = 0.5 * sum(z_i * x_{i+1} - z_{i+1} * x_i)`.
//! Example: `[(0,0), (0,1), (1,1), (1,0)]` has `signed_area_xz == +1.0` and outward edge normal `(-dz, +dx)`.

use glam::Vec3;
use da_ir::{MeshData, UvSet};

/// Oriented 2D reference frame derived from a lot polygon's primary street edge.
#[derive(Debug, Clone, Copy)]
pub struct OrientedFrame2D {
    pub origin: [f32; 2],
    /// Unit vector along the primary street frontage edge.
    pub axis_u: [f32; 2],
    /// Unit vector pointing inward from the street edge (`axis_u` rotated +90 deg CCW viewed from +Y).
    pub axis_v: [f32; 2],
    pub min_u: f32,
    pub max_u: f32,
    pub min_v: f32,
    pub max_v: f32,
}

impl OrientedFrame2D {
    pub fn width_u(&self) -> f32 {
        (self.max_u - self.min_u).max(0.0)
    }

    pub fn depth_v(&self) -> f32 {
        (self.max_v - self.min_v).max(0.0)
    }

    pub fn center_local(&self) -> [f32; 2] {
        [0.5 * (self.min_u + self.max_u), 0.5 * (self.min_v + self.max_v)]
    }

    pub fn to_world(&self, u: f32, v: f32) -> [f32; 2] {
        [
            self.origin[0] + self.axis_u[0] * u + self.axis_v[0] * v,
            self.origin[1] + self.axis_u[1] * u + self.axis_v[1] * v,
        ]
    }

    pub fn to_local(&self, p: [f32; 2]) -> [f32; 2] {
        let dx = p[0] - self.origin[0];
        let dz = p[1] - self.origin[1];
        [
            dx * self.axis_u[0] + dz * self.axis_u[1],
            dx * self.axis_v[0] + dz * self.axis_v[1],
        ]
    }
}

/// Signed area in XZ plane: positive iff vertices are CCW when viewed from `+Y`.
pub fn signed_area_xz(poly: &[[f32; 2]]) -> f32 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += a[1] * b[0] - b[1] * a[0];
    }
    0.5 * sum
}

/// Returns a cleaned copy of `poly` guaranteed to be CCW when viewed from `+Y`,
/// removing consecutive near-duplicate vertices.
pub fn ensure_ccw_xz(poly: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut cleaned: Vec<[f32; 2]> = Vec::with_capacity(poly.len());
    for &p in poly {
        if let Some(&last) = cleaned.last() {
            let dx = p[0] - last[0];
            let dz = p[1] - last[1];
            if dx * dx + dz * dz < 1e-8 {
                continue;
            }
        }
        cleaned.push(p);
    }
    if cleaned.len() >= 2 {
        let first = cleaned[0];
        let last = *cleaned.last().unwrap();
        let dx = first[0] - last[0];
        let dz = first[1] - last[1];
        if dx * dx + dz * dz < 1e-8 {
            cleaned.pop();
        }
    }
    if signed_area_xz(&cleaned) < 0.0 {
        cleaned.reverse();
    }
    cleaned
}

/// Computes the 2D polygon centroid (area-weighted, with vertex-average fallback).
pub fn polygon_centroid_2d(poly: &[[f32; 2]]) -> [f32; 2] {
    let n = poly.len();
    if n == 0 {
        return [0.0, 0.0];
    }
    let mut area2 = 0.0f32;
    let mut cx = 0.0f32;
    let mut cz = 0.0f32;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let cross = a[1] * b[0] - b[1] * a[0];
        area2 += cross;
        cx += (a[0] + b[0]) * cross;
        cz += (a[1] + b[1]) * cross;
    }
    if area2.abs() > 1e-5 {
        [cx / (3.0 * area2), cz / (3.0 * area2)]
    } else {
        let inv = 1.0 / n as f32;
        let sx: f32 = poly.iter().map(|p| p[0]).sum();
        let sz: f32 = poly.iter().map(|p| p[1]).sum();
        [sx * inv, sz * inv]
    }
}

/// Computes axis-aligned 2D bounds `(min_xz, max_xz)`.
pub fn polygon_bounds_2d(poly: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    let mut min_p = [f32::INFINITY; 2];
    let mut max_p = [f32::NEG_INFINITY; 2];
    for &p in poly {
        min_p[0] = min_p[0].min(p[0]);
        min_p[1] = min_p[1].min(p[1]);
        max_p[0] = max_p[0].max(p[0]);
        max_p[1] = max_p[1].max(p[1]);
    }
    (min_p, max_p)
}

/// Computes an oriented 2D frame aligned to the longest edge (primary street frontage)
/// of a CCW XZ polygon.
pub fn oriented_frame_2d(poly: &[[f32; 2]]) -> OrientedFrame2D {
    let ccw = ensure_ccw_xz(poly);
    let n = ccw.len();
    let origin = polygon_centroid_2d(&ccw);
    if n < 2 {
        return OrientedFrame2D {
            origin,
            axis_u: [1.0, 0.0],
            axis_v: [0.0, -1.0],
            min_u: -1.0,
            max_u: 1.0,
            min_v: -1.0,
            max_v: 1.0,
        };
    }

    // Find longest edge for primary street orientation.
    let mut best_len_sq = -1.0f32;
    let mut best_dir = [1.0f32, 0.0];
    for i in 0..n {
        let a = ccw[i];
        let b = ccw[(i + 1) % n];
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let lsq = dx * dx + dz * dz;
        if lsq > best_len_sq {
            best_len_sq = lsq;
            let len = lsq.sqrt().max(1e-6);
            best_dir = [dx / len, dz / len];
        }
    }

    // Inward perpendicular to CCW edge (dx, dz) viewed from +Y is (+dz, -dx).
    let axis_u = best_dir;
    let axis_v = [axis_u[1], -axis_u[0]];

    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &p in &ccw {
        let dx = p[0] - origin[0];
        let dz = p[1] - origin[1];
        let u = dx * axis_u[0] + dz * axis_u[1];
        let v = dx * axis_v[0] + dz * axis_v[1];
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }

    OrientedFrame2D {
        origin,
        axis_u,
        axis_v,
        min_u,
        max_u,
        min_v,
        max_v,
    }
}

/// Generates a CCW rectangle polygon centered at `center` with extents `(width_x, depth_z)`.
pub fn rect_polygon_2d(center: [f32; 2], width_x: f32, depth_z: f32) -> Vec<[f32; 2]> {
    let hw = width_x * 0.5;
    let hd = depth_z * 0.5;
    // CCW viewed from +Y: bottom-left -> top-left -> top-right -> bottom-right in (x, z)
    vec![
        [center[0] - hw, center[1] - hd],
        [center[0] - hw, center[1] + hd],
        [center[0] + hw, center[1] + hd],
        [center[0] + hw, center[1] - hd],
    ]
}

/// Insets a CCW XZ polygon inward by `distance` meters using miter-clamped edge offsets.
/// Falls back to centroid scaling if the inset would collapse or invert the polygon.
pub fn inset_polygon_2d(poly: &[[f32; 2]], distance: f32) -> Vec<[f32; 2]> {
    let ccw = ensure_ccw_xz(poly);
    let n = ccw.len();
    if n < 3 || distance.abs() < 1e-5 {
        return ccw;
    }

    let mut result = Vec::with_capacity(n);
    for i in 0..n {
        let prev = ccw[(i + n - 1) % n];
        let curr = ccw[i];
        let next = ccw[(i + 1) % n];

        let e0 = normalize_2d([curr[0] - prev[0], curr[1] - prev[1]]);
        let e1 = normalize_2d([next[0] - curr[0], next[1] - curr[1]]);
        // Inward normals for CCW XZ edges: (+dz, -dx)
        let n0 = [e0[1], -e0[0]];
        let n1 = [e1[1], -e1[0]];

        let bx = n0[0] + n1[0];
        let bz = n0[1] + n1[1];
        let blen = (bx * bx + bz * bz).sqrt();
        if blen < 1e-5 {
            result.push([curr[0] + n0[0] * distance, curr[1] + n0[1] * distance]);
        } else {
            let bis = [bx / blen, bz / blen];
            let cos_half = (bis[0] * n0[0] + bis[1] * n0[1]).clamp(0.35, 1.0);
            let miter = (distance / cos_half).clamp(-distance.abs() * 2.5, distance.abs() * 2.5);
            result.push([curr[0] + bis[0] * miter, curr[1] + bis[1] * miter]);
        }
    }

    // Guard against inversion or collapse on very narrow parcels.
    let orig_area = signed_area_xz(&ccw);
    let new_area = signed_area_xz(&result);
    if new_area <= orig_area * 0.04 || new_area <= 1.0 {
        let center = polygon_centroid_2d(&ccw);
        return scale_rotate_polygon_2d(&ccw, center, 0.72, 0.72, 0.0, [0.0, 0.0]);
    }
    result
}

/// Bevels every corner of a CCW polygon by `chamfer_ratio` (`0.0..0.42` of adjacent edge lengths).
pub fn chamfer_polygon_2d(poly: &[[f32; 2]], chamfer_ratio: f32) -> Vec<[f32; 2]> {
    let ccw = ensure_ccw_xz(poly);
    let n = ccw.len();
    let ratio = chamfer_ratio.clamp(0.02, 0.42);
    if n < 3 {
        return ccw;
    }

    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let prev = ccw[(i + n - 1) % n];
        let curr = ccw[i];
        let next = ccw[(i + 1) % n];

        let d_prev = [prev[0] - curr[0], prev[1] - curr[1]];
        let d_next = [next[0] - curr[0], next[1] - curr[1]];
        let l_prev = (d_prev[0] * d_prev[0] + d_prev[1] * d_prev[1]).sqrt().max(1e-4);
        let l_next = (d_next[0] * d_next[0] + d_next[1] * d_next[1]).sqrt().max(1e-4);
        let cut = (l_prev.min(l_next) * ratio).min(l_prev * 0.45).min(l_next * 0.45);

        out.push([
            curr[0] + (d_prev[0] / l_prev) * cut,
            curr[1] + (d_prev[1] / l_prev) * cut,
        ]);
        out.push([
            curr[0] + (d_next[0] / l_next) * cut,
            curr[1] + (d_next[1] / l_next) * cut,
        ]);
    }
    ensure_ccw_xz(&out)
}

/// Scales, rotates (around `+Y` in radians), and translates a polygon around `center`.
pub fn scale_rotate_polygon_2d(
    poly: &[[f32; 2]],
    center: [f32; 2],
    scale_x: f32,
    scale_z: f32,
    yaw_rad: f32,
    offset_xz: [f32; 2],
) -> Vec<[f32; 2]> {
    let (s, c) = yaw_rad.sin_cos();
    poly.iter()
        .map(|&p| {
            let lx = (p[0] - center[0]) * scale_x;
            let lz = (p[1] - center[1]) * scale_z;
            // RH +Y rotation: x' = x*cos + z*sin, z' = -x*sin + z*cos
            let rx = lx * c + lz * s;
            let rz = -lx * s + lz * c;
            [center[0] + rx + offset_xz[0], center[1] + rz + offset_xz[1]]
        })
        .collect()
}

/// Deterministic ear-clipping triangulation of any simple (convex OR concave) CCW XZ polygon.
/// Returns triangle index triples referencing `poly`.
pub fn triangulate_polygon_2d(poly: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }

    let mut remaining: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;

    while remaining.len() > 3 && guard < n * n {
        guard += 1;
        let m = remaining.len();
        let mut clipped = false;

        for i in 0..m {
            let i_prev = remaining[(i + m - 1) % m];
            let i_curr = remaining[i];
            let i_next = remaining[(i + 1) % m];

            let a = poly[i_prev];
            let b = poly[i_curr];
            let c = poly[i_next];

            // Must be strictly convex corner in CCW XZ space.
            if cross_xz(a, b, c) <= 1e-6 {
                continue;
            }

            // Ensure no other polygon vertex lies inside triangle (a, b, c).
            let mut has_inside = false;
            for &other_idx in &remaining {
                if other_idx == i_prev || other_idx == i_curr || other_idx == i_next {
                    continue;
                }
                if point_in_tri_xz(poly[other_idx], a, b, c) {
                    has_inside = true;
                    break;
                }
            }
            if !has_inside {
                tris.push([i_prev, i_curr, i_next]);
                remaining.remove(i);
                clipped = true;
                break;
            }
        }

        if !clipped {
            // Degenerate fallback: clip convex-most remaining vertex.
            tris.push([remaining[0], remaining[1], remaining[2]]);
            remaining.remove(1);
        }
    }

    if remaining.len() == 3 {
        tris.push([remaining[0], remaining[1], remaining[2]]);
    }
    tris
}

/// Builds a watertight lofted mesh between two equal-length CCW XZ profile polygons
/// `bottom_poly` (at `y0`) and `top_poly` (at `y1`).
///
/// Side walls are clean outward-facing CCW quads with world-meter UVs; top and bottom caps
/// use ear-clipping triangulation so concave L-shaped and cruciform floors render cleanly
/// in every host app.
#[allow(clippy::too_many_arguments)]
pub fn loft_polygon_ring(
    id: impl Into<String>,
    bottom_poly: &[[f32; 2]],
    top_poly: &[[f32; 2]],
    y0: f32,
    y1: f32,
    wall_mat: u32,
    cap_top_mat: Option<u32>,
    cap_bot_mat: Option<u32>,
) -> MeshData {
    let n = bottom_poly.len();
    if n < 3 || top_poly.len() != n {
        return MeshData {
            id: id.into(),
            ..Default::default()
        };
    }

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut face_vertex_counts = Vec::new();
    let mut face_vertex_indices = Vec::new();
    let mut face_material_indices = Vec::new();

    // 1. Quad side walls (CCW outward when viewed from outside).
    for i in 0..n {
        let j = (i + 1) % n;
        let b0 = Vec3::new(bottom_poly[i][0], y0, bottom_poly[i][1]);
        let b1 = Vec3::new(bottom_poly[j][0], y0, bottom_poly[j][1]);
        let t1 = Vec3::new(top_poly[j][0], y1, top_poly[j][1]);
        let t0 = Vec3::new(top_poly[i][0], y1, top_poly[i][1]);

        let e_horiz = b1 - b0;
        let e_vert = t0 - b0;
        // For CCW XZ polygon, (b1 - b0) x (t0 - b0) points OUTWARD!
        let n_out = e_horiz.cross(e_vert).normalize_or_zero().to_array();
        let seg_len = e_horiz.length().max(1e-4);
        let h_len = e_vert.length().max(1e-4);

        let base = positions.len() as u32;
        positions.extend_from_slice(&[b0.to_array(), b1.to_array(), t1.to_array(), t0.to_array()]);
        normals.extend_from_slice(&[n_out; 4]);
        uvs.extend_from_slice(&[
            [0.0, 0.0],
            [seg_len, 0.0],
            [seg_len, h_len],
            [0.0, h_len],
        ]);
        face_vertex_counts.push(4);
        face_vertex_indices.extend_from_slice(&[base, base + 1, base + 2, base + 3]);
        face_material_indices.push(wall_mat);
    }

    // 2. Optional top cap (+Y, supports concave polygons cleanly via ear-clipping).
    if let Some(mat_top) = cap_top_mat {
        let tris = triangulate_polygon_2d(top_poly);
        let base = positions.len() as u32;
        for &p in top_poly {
            positions.push([p[0], y1, p[1]]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([p[0] * 0.25, p[1] * 0.25]);
        }
        for [a, b, c] in tris {
            face_vertex_counts.push(3);
            face_vertex_indices.extend_from_slice(&[
                base + a as u32,
                base + b as u32,
                base + c as u32,
            ]);
            face_material_indices.push(mat_top);
        }
    }

    // 3. Optional bottom cap (-Y, reversed winding).
    if let Some(mat_bot) = cap_bot_mat {
        let tris = triangulate_polygon_2d(bottom_poly);
        let base = positions.len() as u32;
        for &p in bottom_poly {
            positions.push([p[0], y0, p[1]]);
            normals.push([0.0, -1.0, 0.0]);
            uvs.push([p[0] * 0.25, p[1] * 0.25]);
        }
        for [a, b, c] in tris {
            face_vertex_counts.push(3);
            face_vertex_indices.extend_from_slice(&[
                base + a as u32,
                base + c as u32,
                base + b as u32,
            ]);
            face_material_indices.push(mat_bot);
        }
    }

    MeshData {
        id: id.into(),
        positions,
        normals,
        uv_sets: vec![UvSet {
            name: "UVMap".to_string(),
            coords: uvs,
        }],
        face_vertex_counts,
        face_vertex_indices,
        face_material_indices,
        ..Default::default()
    }
}

fn normalize_2d(v: [f32; 2]) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len]
    } else {
        [1.0, 0.0]
    }
}

/// Positive iff (a -> b -> c) turns CCW when viewed from `+Y`.
fn cross_xz(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let abz = b[1] - a[1];
    let acx = c[0] - a[0];
    let acz = c[1] - a[1];
    abz * acx - abx * acz
}

fn point_in_tri_xz(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let c0 = cross_xz(a, b, p);
    let c1 = cross_xz(b, c, p);
    let c2 = cross_xz(c, a, p);
    c0 >= -1e-6 && c1 >= -1e-6 && c2 >= -1e-6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ccw_inset_chamfer_and_concave_lofting() {
        let sq = rect_polygon_2d([0.0, 0.0], 20.0, 10.0);
        assert!((signed_area_xz(&sq) - 200.0).abs() < 1e-3);

        let inset = inset_polygon_2d(&sq, 2.0);
        assert!((signed_area_xz(&inset) - 96.0).abs() < 0.5);

        let cham = chamfer_polygon_2d(&sq, 0.2);
        assert_eq!(cham.len(), 8);
        assert!(signed_area_xz(&cham) > 150.0);

        // Concave L-shape ear-clipping & lofting.
        let l_shape = ensure_ccw_xz(&[
            [0.0, 0.0],
            [0.0, 10.0],
            [4.0, 10.0],
            [4.0, 4.0],
            [10.0, 4.0],
            [10.0, 0.0],
        ]);
        let tris = triangulate_polygon_2d(&l_shape);
        assert_eq!(tris.len(), 4);

        let mesh = loft_polygon_ring("l_tower", &l_shape, &l_shape, 0.0, 12.0, 0, Some(1), Some(1));
        mesh.validate().unwrap();
        // Side wall normals must point outward (first edge (0,0)->(0,10) has outward -X).
        assert!((mesh.normals[0][0] + 1.0).abs() < 1e-4);
    }
}
