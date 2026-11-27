use crate::{MeshData, Transform};

/// Default Poser Native Unit conversion: 1 PNU = 103.2 inches = 2.62128 meters.
pub const DEFAULT_METERS_PER_PNU: f32 = 2.62128;

/// Target host application coordinate & unit system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TargetHost {
    /// Canonical IR: Right-Handed, +Y Up, Meters.
    Canonical,
    /// Blender: Right-Handed, +Z Up, Meters.
    Blender,
    /// Unity: Left-Handed, +Y Up, Meters (flips polygon winding).
    Unity,
    /// Daz Studio: Right-Handed, +Y Up, Centimeters (x100).
    DazStudio,
    /// Poser: Right-Handed, +Y Up, Poser Native Units.
    Poser { meters_per_pnu: f32 },
}

/// Deterministic coordinate, scale, quaternion, and winding converter from Canonical IR to a host.
#[derive(Debug, Clone, Copy)]
pub struct BasisConverter {
    pub host: TargetHost,
}

impl BasisConverter {
    pub fn new(host: TargetHost) -> Self {
        Self { host }
    }

    pub fn flips_winding(&self) -> bool {
        matches!(self.host, TargetHost::Unity)
    }

    pub fn unit_scale(&self) -> f32 {
        match self.host {
            TargetHost::Canonical | TargetHost::Blender | TargetHost::Unity => 1.0,
            TargetHost::DazStudio => 100.0,
            TargetHost::Poser { meters_per_pnu } => 1.0 / meters_per_pnu,
        }
    }

    pub fn convert_position(&self, p: [f32; 3]) -> [f32; 3] {
        let s = self.unit_scale();
        match self.host {
            TargetHost::Canonical => p,
            TargetHost::Blender => [p[0], -p[2], p[1]],
            TargetHost::Unity => [p[0], p[1], -p[2]],
            TargetHost::DazStudio | TargetHost::Poser { .. } => [p[0] * s, p[1] * s, p[2] * s],
        }
    }

    pub fn convert_normal(&self, n: [f32; 3]) -> [f32; 3] {
        match self.host {
            TargetHost::Canonical | TargetHost::DazStudio | TargetHost::Poser { .. } => n,
            TargetHost::Blender => [n[0], -n[2], n[1]],
            TargetHost::Unity => [n[0], n[1], -n[2]],
        }
    }

    pub fn convert_rotation_xyzw(&self, q: [f32; 4]) -> [f32; 4] {
        match self.host {
            TargetHost::Canonical | TargetHost::DazStudio | TargetHost::Poser { .. } => q,
            // Conjugation by +90 deg X rotation maps (x, y, z) -> (x, -z, y) for rotation axes.
            TargetHost::Blender => [q[0], -q[2], q[1], q[3]],
            // Handedness reflection across Z negates Z axis and reverses angle sign -> (-x, -y, z, w) == (x, y, -z, -w).
            TargetHost::Unity => [-q[0], -q[1], q[2], q[3]],
        }
    }

    pub fn convert_scale(&self, sc: [f32; 3]) -> [f32; 3] {
        match self.host {
            TargetHost::Blender => [sc[0], sc[2], sc[1]],
            _ => sc,
        }
    }

    pub fn convert_transform(&self, t: Transform) -> Transform {
        Transform {
            translation: self.convert_position(t.translation),
            rotation_xyzw: self.convert_rotation_xyzw(t.rotation_xyzw),
            scale: self.convert_scale(t.scale),
        }
    }

    pub fn convert_mesh(&self, mesh: &MeshData) -> MeshData {
        let mut out = mesh.clone();
        for p in &mut out.positions {
            *p = self.convert_position(*p);
        }
        for n in &mut out.normals {
            *n = self.convert_normal(*n);
        }
        for t in &mut out.tangents {
            let v = self.convert_normal([t[0], t[1], t[2]]);
            let w = if self.flips_winding() { -t[3] } else { t[3] };
            *t = [v[0], v[1], v[2], w];
        }
        if self.flips_winding() {
            let mut offset = 0usize;
            for &count in &out.face_vertex_counts {
                let c = count as usize;
                out.face_vertex_indices[offset..offset + c].reverse();
                offset += c;
            }
        }
        out
    }
}

/// Deterministic triangulated view of a `MeshData`, preserving per-triangle material slots.
#[derive(Debug, Clone)]
pub struct TriangulatedMesh {
    pub triangle_indices: Vec<u32>,
    pub triangle_materials: Vec<u32>,
}

/// Fan-triangulates quads and convex ngons deterministically while keeping per-triangle materials.
pub fn triangulate_mesh(mesh: &MeshData) -> TriangulatedMesh {
    let mut triangle_indices = Vec::new();
    let mut triangle_materials = Vec::new();
    let mut offset = 0usize;

    for (face_idx, &count) in mesh.face_vertex_counts.iter().enumerate() {
        let c = count as usize;
        if c >= 3 && offset + c <= mesh.face_vertex_indices.len() {
            let mat = mesh.face_material_indices.get(face_idx).copied().unwrap_or(0);
            let i0 = mesh.face_vertex_indices[offset];
            for k in 1..(c - 1) {
                triangle_indices.push(i0);
                triangle_indices.push(mesh.face_vertex_indices[offset + k]);
                triangle_indices.push(mesh.face_vertex_indices[offset + k + 1]);
                triangle_materials.push(mat);
            }
        }
        offset += c;
    }

    TriangulatedMesh {
        triangle_indices,
        triangle_materials,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blender_conversion_preserves_right_handed_basis() {
        let conv = BasisConverter::new(TargetHost::Blender);
        assert!(!conv.flips_winding());
        assert_eq!(conv.convert_position([1.0, 2.0, 3.0]), [1.0, -3.0, 2.0]);
    }

    #[test]
    fn unity_conversion_flips_z_and_winding() {
        let conv = BasisConverter::new(TargetHost::Unity);
        assert!(conv.flips_winding());
        let mesh = MeshData {
            id: "tri".to_string(),
            positions: vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Default::default()
        };
        let converted = conv.convert_mesh(&mesh);
        assert_eq!(converted.positions[0], [0.0, 0.0, -1.0]);
        assert_eq!(converted.face_vertex_indices, vec![2, 1, 0]);
    }

    #[test]
    fn daz_and_poser_scale_units_correctly() {
        let daz = BasisConverter::new(TargetHost::DazStudio);
        assert_eq!(daz.convert_position([1.0, 2.0, 0.5]), [100.0, 200.0, 50.0]);

        let poser = BasisConverter::new(TargetHost::Poser {
            meters_per_pnu: DEFAULT_METERS_PER_PNU,
        });
        let p = poser.convert_position([DEFAULT_METERS_PER_PNU, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-5);
    }
}
