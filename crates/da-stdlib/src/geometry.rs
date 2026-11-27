use glam::Vec3;
use da_ir::{MeshData, UvSet};

/// Builds a clean 24-vertex quad box (`min..=max` in canonical meters) with outward CCW faces,
/// hard face normals, and per-face `[0, 1]` UVs.
pub fn box_mesh(id: impl Into<String>, min: [f32; 3], max: [f32; 3], material_idx: u32) -> MeshData {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;

    // 6 faces, each 4 corners in CCW order when viewed from outside (+X, -X, +Y, -Y, +Z, -Z).
    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        // +Z (back/front in RH)
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [0.0, 0.0, 1.0],
        ),
        // -Z
        (
            [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
            [0.0, 0.0, -1.0],
        ),
        // +X
        (
            [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
            [1.0, 0.0, 0.0],
        ),
        // -X
        (
            [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            [-1.0, 0.0, 0.0],
        ),
        // +Y (top)
        (
            [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
            [0.0, 1.0, 0.0],
        ),
        // -Y (bottom)
        (
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [0.0, -1.0, 0.0],
        ),
    ];

    let face_uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut face_vertex_counts = Vec::with_capacity(6);
    let mut face_vertex_indices = Vec::with_capacity(24);
    let mut face_material_indices = Vec::with_capacity(6);

    for (corners, normal) in faces {
        let base = positions.len() as u32;
        for (k, &corner) in corners.iter().enumerate() {
            positions.push(corner);
            normals.push(normal);
            uvs.push(face_uvs[k]);
            face_vertex_indices.push(base + k as u32);
        }
        face_vertex_counts.push(4);
        face_material_indices.push(material_idx);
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

/// Builds a quad grid spanning `[0..=width]` in X and `[0..=depth]` in Z with `segs_x * segs_z` quads.
pub fn grid_mesh<F>(
    id: impl Into<String>,
    width: f32,
    depth: f32,
    segs_x: u32,
    segs_z: u32,
    height_fn: F,
    material_idx: u32,
) -> MeshData
where
    F: Fn(f32, f32) -> f32,
{
    let vx = segs_x.max(1) + 1;
    let vz = segs_z.max(1) + 1;
    let mut positions = Vec::with_capacity((vx * vz) as usize);
    let mut uvs = Vec::with_capacity((vx * vz) as usize);

    for iz in 0..vz {
        let v = iz as f32 / (vz - 1) as f32;
        let z = v * depth;
        for ix in 0..vx {
            let u = ix as f32 / (vx - 1) as f32;
            let x = u * width;
            let y = height_fn(x, z);
            positions.push([x, y, z]);
            uvs.push([u, v]);
        }
    }

    let quad_count = (segs_x.max(1) * segs_z.max(1)) as usize;
    let mut face_vertex_counts = Vec::with_capacity(quad_count);
    let mut face_vertex_indices = Vec::with_capacity(quad_count * 4);
    let mut face_material_indices = Vec::with_capacity(quad_count);

    for iz in 0..segs_z.max(1) {
        for ix in 0..segs_x.max(1) {
            let i00 = iz * vx + ix;
            let i10 = i00 + 1;
            let i01 = (iz + 1) * vx + ix;
            let i11 = i01 + 1;
            // CCW when viewed from +Y looking down toward -Y: (i00, i01, i11, i10).
            face_vertex_counts.push(4);
            face_vertex_indices.extend_from_slice(&[i00, i01, i11, i10]);
            face_material_indices.push(material_idx);
        }
    }

    let mut mesh = MeshData {
        id: id.into(),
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
    compute_vertex_normals(&mut mesh);
    mesh
}

/// Extrudes a 2D polygon in the XZ plane (`footprint_xz` in CCW order when viewed from +Y)
/// from `y_min` to `y_max`, producing quad side walls plus top/bottom ngon caps.
pub fn extrude_polygon_2d(
    id: impl Into<String>,
    footprint_xz: &[[f32; 2]],
    y_min: f32,
    y_max: f32,
    wall_mat: u32,
    cap_mat: u32,
) -> MeshData {
    let n = footprint_xz.len();
    if n < 3 {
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

    // Side quad walls.
    let height = (y_max - y_min).abs().max(1e-4);
    for i in 0..n {
        let p0 = footprint_xz[i];
        let p1 = footprint_xz[(i + 1) % n];
        let edge = Vec3::new(p1[0] - p0[0], 0.0, p1[1] - p0[1]);
        let seg_len = edge.length().max(1e-4);
        // Outward normal for CCW polygon viewed from +Y.
        let out_n = Vec3::new(edge.z, 0.0, -edge.x).normalize_or_zero().to_array();
        let base = positions.len() as u32;
        positions.push([p0[0], y_min, p0[1]]);
        positions.push([p1[0], y_min, p1[1]]);
        positions.push([p1[0], y_max, p1[1]]);
        positions.push([p0[0], y_max, p0[1]]);
        normals.extend_from_slice(&[out_n; 4]);
        uvs.extend_from_slice(&[[0.0, 0.0], [seg_len, 0.0], [seg_len, height], [0.0, height]]);
        face_vertex_counts.push(4);
        face_vertex_indices.extend_from_slice(&[base, base + 1, base + 2, base + 3]);
        face_material_indices.push(wall_mat);
    }

    // Top cap (+Y).
    let top_base = positions.len() as u32;
    for (k, &p) in footprint_xz.iter().enumerate() {
        positions.push([p[0], y_max, p[1]]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([p[0], p[1]]);
        face_vertex_indices.push(top_base + k as u32);
    }
    face_vertex_counts.push(n as u32);
    face_material_indices.push(cap_mat);

    // Bottom cap (-Y, reversed winding).
    let bot_base = positions.len() as u32;
    for (k, &p) in footprint_xz.iter().rev().enumerate() {
        positions.push([p[0], y_min, p[1]]);
        normals.push([0.0, -1.0, 0.0]);
        uvs.push([p[0], p[1]]);
        face_vertex_indices.push(bot_base + k as u32);
    }
    face_vertex_counts.push(n as u32);
    face_material_indices.push(cap_mat);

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

/// Computes area-weighted smooth vertex normals from polygon faces.
pub fn compute_vertex_normals(mesh: &mut MeshData) {
    let mut accum = vec![Vec3::ZERO; mesh.positions.len()];
    let mut corner = 0usize;
    for &count in &mesh.face_vertex_counts {
        let c = count as usize;
        if c >= 3 && corner + c <= mesh.face_vertex_indices.len() {
            let i0 = mesh.face_vertex_indices[corner] as usize;
            let p0 = Vec3::from_array(mesh.positions[i0]);
            let mut face_n = Vec3::ZERO;
            for k in 1..(c - 1) {
                let ia = mesh.face_vertex_indices[corner + k] as usize;
                let ib = mesh.face_vertex_indices[corner + k + 1] as usize;
                let pa = Vec3::from_array(mesh.positions[ia]);
                let pb = Vec3::from_array(mesh.positions[ib]);
                face_n += (pa - p0).cross(pb - p0);
            }
            for k in 0..c {
                let vi = mesh.face_vertex_indices[corner + k] as usize;
                accum[vi] += face_n;
            }
        }
        corner += c;
    }

    mesh.normals = accum
        .into_iter()
        .map(|n| {
            let len = n.length();
            if len > 1e-8 {
                (n / len).to_array()
            } else {
                [0.0, 1.0, 0.0]
            }
        })
        .collect();
}

/// Merges multiple meshes into a single `MeshData`, concatenating geometry and primary UV sets.
pub fn merge_meshes(id: impl Into<String>, meshes: &[&MeshData]) -> MeshData {
    let mut out = MeshData {
        id: id.into(),
        ..Default::default()
    };
    let mut uvs = Vec::new();
    let mut has_uvs = true;

    for m in meshes {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&m.positions);
        if m.normals.len() == m.positions.len() {
            out.normals.extend_from_slice(&m.normals);
        } else {
            out.normals.extend(std::iter::repeat_n([0.0, 1.0, 0.0], m.positions.len()));
        }
        if let Some(uv0) = m.uv_sets.first().filter(|u| u.coords.len() == m.positions.len()) {
            uvs.extend_from_slice(&uv0.coords);
        } else {
            has_uvs = false;
        }
        out.face_vertex_counts.extend_from_slice(&m.face_vertex_counts);
        out.face_vertex_indices
            .extend(m.face_vertex_indices.iter().map(|&idx| idx + base));
        if m.face_material_indices.len() == m.face_vertex_counts.len() {
            out.face_material_indices
                .extend_from_slice(&m.face_material_indices);
        } else {
            out.face_material_indices
                .extend(std::iter::repeat_n(0, m.face_vertex_counts.len()));
        }
        out.edge_creases.extend(m.edge_creases.iter().map(|ec| da_ir::EdgeCrease {
            v0: ec.v0 + base,
            v1: ec.v1 + base,
            weight: ec.weight,
        }));
    }

    if has_uvs && !uvs.is_empty() {
        out.uv_sets.push(UvSet {
            name: "UVMap".to_string(),
            coords: uvs,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_and_grid_produce_valid_quad_meshes() {
        let b = box_mesh("cube", [0.0, 0.0, 0.0], [1.0, 2.0, 3.0], 0);
        b.validate().unwrap();
        assert_eq!(b.face_vertex_counts, vec![4; 6]);
        assert_eq!(b.aabb().extents(), [1.0, 2.0, 3.0]);

        let g = grid_mesh("terrain", 10.0, 10.0, 4, 4, |_, _| 0.0, 0);
        g.validate().unwrap();
        assert_eq!(g.face_vertex_counts.len(), 16);
        // Normals should point straight up (+Y).
        for n in &g.normals {
            assert!((n[1] - 1.0).abs() < 1e-5);
        }
    }
}
