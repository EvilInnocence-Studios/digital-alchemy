use std::fmt::Write as _;

use glam::{Mat4, Vec3};

use crate::{InstancePrototype, IrError, MeshData, NodePayload, SceneIr, Transform};

/// Exports a `SceneIr` to Wavefront `.obj` text, preserving quad & ngon topology,
/// normals, UVs, object groups, and expanding `InstanceBatch` transforms.
pub fn export_obj(scene: &SceneIr) -> Result<String, IrError> {
    scene.validate()?;
    let world_mats = scene.world_matrices();
    let mut out = String::new();
    let _ = writeln!(out, "# Exported by da-ir v{}", scene.version);
    let _ = writeln!(out, "# Canonical RH Y-Up Meters");

    let mut v_offset: u32 = 1;
    let mut vt_offset: u32 = 1;
    let mut vn_offset: u32 = 1;

    for (node_idx, node) in scene.nodes.iter().enumerate() {
        let world = world_mats[node_idx];
        match node.payload {
            NodePayload::Mesh(mi) => {
                let mesh = &scene.meshes[mi as usize];
                write_mesh_obj(
                    &mut out,
                    &node.name,
                    mesh,
                    scene,
                    world,
                    &mut v_offset,
                    &mut vt_offset,
                    &mut vn_offset,
                );
            }
            NodePayload::InstanceBatch(bi) => {
                let batch = &scene.instance_batches[bi as usize];
                let proto_mesh = match batch.prototype {
                    InstancePrototype::Mesh(mi) => scene.meshes.get(mi as usize),
                    InstancePrototype::AssetRef(ai) => scene
                        .asset_refs
                        .get(ai as usize)
                        .and_then(|a| a.fallback_mesh)
                        .and_then(|mi| scene.meshes.get(mi as usize)),
                };
                if let Some(mesh) = proto_mesh {
                    for i in 0..batch.len() {
                        let inst_t = Transform {
                            translation: batch.translations[i],
                            rotation_xyzw: batch.rotations_xyzw[i],
                            scale: batch.scales[i],
                        };
                        let name = format!("{}_inst_{i}", node.name);
                        write_mesh_obj(
                            &mut out,
                            &name,
                            mesh,
                            scene,
                            world * inst_t.to_mat4(),
                            &mut v_offset,
                            &mut vt_offset,
                            &mut vn_offset,
                        );
                    }
                }
            }
            NodePayload::AssetRef(ai) => {
                if let Some(mi) = scene.asset_refs.get(ai as usize).and_then(|a| a.fallback_mesh) {
                    let mesh = &scene.meshes[mi as usize];
                    write_mesh_obj(
                        &mut out,
                        &node.name,
                        mesh,
                        scene,
                        world,
                        &mut v_offset,
                        &mut vt_offset,
                        &mut vn_offset,
                    );
                }
            }
            _ => {}
        }
    }

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn write_mesh_obj(
    out: &mut String,
    obj_name: &str,
    mesh: &MeshData,
    scene: &SceneIr,
    world: Mat4,
    v_offset: &mut u32,
    vt_offset: &mut u32,
    vn_offset: &mut u32,
) {
    let _ = writeln!(out, "o {obj_name}");
    for &p in &mesh.positions {
        let wp = world.transform_point3(Vec3::from_array(p));
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", wp.x, wp.y, wp.z);
    }

    let has_uv = mesh.uv_sets.first().is_some_and(|u| u.coords.len() == mesh.positions.len());
    if has_uv {
        for &uv in &mesh.uv_sets[0].coords {
            let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
        }
    }

    let has_n = mesh.normals.len() == mesh.positions.len();
    if has_n {
        let normal_mat = world.inverse().transpose();
        for &n in &mesh.normals {
            let wn = normal_mat.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
            let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", wn.x, wn.y, wn.z);
        }
    }

    let mut current_mat: Option<u32> = None;
    let mut corner = 0usize;
    for (face_idx, &count) in mesh.face_vertex_counts.iter().enumerate() {
        let mat_idx = mesh.face_material_indices.get(face_idx).copied().unwrap_or(0);
        if current_mat != Some(mat_idx) {
            let slot = scene
                .materials
                .get(mat_idx as usize)
                .map(|m| m.slot_name.as_str())
                .unwrap_or("default");
            let _ = writeln!(out, "usemtl {slot}");
            current_mat = Some(mat_idx);
        }

        out.push('f');
        for k in 0..(count as usize) {
            let idx = mesh.face_vertex_indices[corner + k];
            let vi = *v_offset + idx;
            match (has_uv, has_n) {
                (true, true) => {
                    let _ = write!(out, " {vi}/{}/{}", *vt_offset + idx, *vn_offset + idx);
                }
                (true, false) => {
                    let _ = write!(out, " {vi}/{}", *vt_offset + idx);
                }
                (false, true) => {
                    let _ = write!(out, " {vi}//{}", *vn_offset + idx);
                }
                (false, false) => {
                    let _ = write!(out, " {vi}");
                }
            }
        }
        out.push('\n');
        corner += count as usize;
    }

    *v_offset += mesh.positions.len() as u32;
    if has_uv {
        *vt_offset += mesh.positions.len() as u32;
    }
    if has_n {
        *vn_offset += mesh.positions.len() as u32;
    }
}
