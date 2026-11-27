use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{InstancePrototype, IrError, MeshData, NodePayload, SceneIr, triangulate_mesh};

const GLB_MAGIC: u32 = 0x46546C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E4942; // "BIN\0"

const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;
const COMPONENT_UNSIGNED_INT: u32 = 5125;
const COMPONENT_FLOAT: u32 = 5126;

/// Exports a `SceneIr` into a self-contained glTF 2.0 binary (`.glb`) byte buffer.
///
/// Canonical IR coordinates (RH, Y-Up, meters, CCW) match glTF 2.0 natively with
/// zero basis conversion required.
pub fn export_glb(scene: &SceneIr) -> Result<Vec<u8>, IrError> {
    scene.validate()?;

    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::<Value>::new();
    let mut accessors = Vec::<Value>::new();
    let mut gltf_meshes = Vec::<Value>::new();

    // 1. Export Materials.
    let mut gltf_materials: Vec<Value> = scene
        .materials
        .iter()
        .map(|m| {
            json!({
                "name": m.slot_name,
                "doubleSided": m.double_sided,
                "emissiveFactor": m.emissive,
                "pbrMetallicRoughness": {
                    "baseColorFactor": m.base_color,
                    "metallicFactor": m.metallic,
                    "roughnessFactor": m.roughness
                }
            })
        })
        .collect();
    if gltf_materials.is_empty() {
        gltf_materials.push(json!({
            "name": "default_material",
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.8, 0.8, 0.8, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.7
            }
        }));
    }

    // 2. Export Meshes (splitting triangles by material slot into glTF primitives).
    let mut mesh_index_map: Vec<Option<usize>> = Vec::with_capacity(scene.meshes.len());
    for mesh in &scene.meshes {
        if mesh.positions.is_empty() || mesh.face_vertex_counts.is_empty() {
            mesh_index_map.push(None);
            continue;
        }
        let gltf_mesh_idx = append_gltf_mesh(
            mesh,
            gltf_materials.len(),
            &mut bin,
            &mut buffer_views,
            &mut accessors,
            &mut gltf_meshes,
        );
        mesh_index_map.push(Some(gltf_mesh_idx));
    }

    // 3. Export Nodes + InstanceBatches.
    let mut gltf_nodes = Vec::<Value>::new();
    let mut children_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut root_nodes = Vec::<usize>::new();

    // First create one glTF node per SceneNode (indices 0..scene.nodes.len()).
    for (idx, node) in scene.nodes.iter().enumerate() {
        if let Some(p) = node.parent {
            children_map.entry(p as usize).or_default().push(idx);
        } else {
            root_nodes.push(idx);
        }

        let mut obj = serde_json::Map::new();
        obj.insert("name".to_string(), json!(node.name));
        obj.insert("translation".to_string(), json!(node.transform.translation));
        obj.insert("rotation".to_string(), json!(node.transform.rotation_xyzw));
        obj.insert("scale".to_string(), json!(node.transform.scale));

        match node.payload {
            NodePayload::Mesh(mi) => {
                if let Some(Some(gmi)) = mesh_index_map.get(mi as usize) {
                    obj.insert("mesh".to_string(), json!(*gmi));
                }
            }
            NodePayload::AssetRef(ai) => {
                if let Some(mi) = scene.asset_refs.get(ai as usize).and_then(|a| a.fallback_mesh)
                    && let Some(Some(gmi)) = mesh_index_map.get(mi as usize)
                {
                    obj.insert("mesh".to_string(), json!(*gmi));
                }
            }
            _ => {}
        }

        gltf_nodes.push(Value::Object(obj));
    }

    // Emit child nodes for InstanceBatches referencing shared glTF meshes.
    for (node_idx, node) in scene.nodes.iter().enumerate() {
        if let NodePayload::InstanceBatch(bi) = node.payload
            && let Some(batch) = scene.instance_batches.get(bi as usize)
        {
            let target_mesh = match batch.prototype {
                InstancePrototype::Mesh(mi) => mesh_index_map.get(mi as usize).copied().flatten(),
                InstancePrototype::AssetRef(ai) => scene
                    .asset_refs
                    .get(ai as usize)
                    .and_then(|a| a.fallback_mesh)
                    .and_then(|mi| mesh_index_map.get(mi as usize).copied().flatten()),
            };
            if let Some(gmi) = target_mesh {
                for i in 0..batch.len() {
                    let child_idx = gltf_nodes.len();
                    gltf_nodes.push(json!({
                        "name": format!("{}_inst_{i}", batch.id),
                        "mesh": gmi,
                        "translation": batch.translations[i],
                        "rotation": batch.rotations_xyzw[i],
                        "scale": batch.scales[i],
                    }));
                    children_map.entry(node_idx).or_default().push(child_idx);
                }
            }
        }
    }

    // Attach children arrays.
    for (parent_idx, kids) in children_map {
        if let Some(Value::Object(map)) = gltf_nodes.get_mut(parent_idx)
            && !kids.is_empty()
        {
            map.insert("children".to_string(), json!(kids));
        }
    }

    // Pad binary buffer to 4-byte boundary.
    pad_to_4(&mut bin, 0x00);

    let mut root = json!({
        "asset": {
            "version": "2.0",
            "generator": "Digital Alchemy (da-ir)"
        },
        "scene": 0,
        "scenes": [{
            "name": "DAScene",
            "nodes": root_nodes
        }],
        "nodes": gltf_nodes,
        "meshes": gltf_meshes,
        "materials": gltf_materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
    });

    if !bin.is_empty() {
        root["buffers"] = json!([{
            "byteLength": bin.len()
        }]);
    }

    let mut json_bytes =
        serde_json::to_vec(&root).map_err(|e| IrError::Export(format!("JSON encode failed: {e}")))?;
    pad_to_4(&mut json_bytes, 0x20);

    let has_bin = !bin.is_empty();
    let total_len = 12 + 8 + json_bytes.len() + if has_bin { 8 + bin.len() } else { 0 };

    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    // JSON chunk.
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    glb.extend_from_slice(&json_bytes);

    // BIN chunk.
    if has_bin {
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        glb.extend_from_slice(&bin);
    }

    Ok(glb)
}

fn append_gltf_mesh(
    mesh: &MeshData,
    material_count: usize,
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    gltf_meshes: &mut Vec<Value>,
) -> usize {
    // POSITION accessor (required min/max).
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for &p in &mesh.positions {
        for i in 0..3 {
            min_p[i] = min_p[i].min(p[i]);
            max_p[i] = max_p[i].max(p[i]);
        }
    }
    let pos_acc = push_vec3_accessor(
        &mesh.positions,
        Some((min_p, max_p)),
        bin,
        buffer_views,
        accessors,
    );

    let norm_acc = if mesh.normals.len() == mesh.positions.len() {
        Some(push_vec3_accessor(
            &mesh.normals,
            None,
            bin,
            buffer_views,
            accessors,
        ))
    } else {
        None
    };

    let uv_acc = mesh
        .uv_sets
        .first()
        .filter(|u| u.coords.len() == mesh.positions.len())
        .map(|u| {
            // glTF UV origin is top-left; flip V from canonical bottom-left.
            let flipped: Vec<[f32; 2]> = u.coords.iter().map(|&[s, t]| [s, 1.0 - t]).collect();
            push_vec2_accessor(&flipped, bin, buffer_views, accessors)
        });

    let color_acc = mesh
        .vertex_colors
        .first()
        .filter(|c| c.colors.len() == mesh.positions.len())
        .map(|c| push_vec4_accessor(&c.colors, bin, buffer_views, accessors));

    // Group triangles by material slot.
    let tri = triangulate_mesh(mesh);
    let mut by_mat: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (ti, &mat_idx) in tri.triangle_materials.iter().enumerate() {
        let entry = by_mat.entry(mat_idx).or_default();
        entry.push(tri.triangle_indices[ti * 3]);
        entry.push(tri.triangle_indices[ti * 3 + 1]);
        entry.push(tri.triangle_indices[ti * 3 + 2]);
    }

    let mut primitives = Vec::new();
    for (mat_idx, indices) in by_mat {
        let idx_acc = push_u32_index_accessor(&indices, bin, buffer_views, accessors);
        let mut attrs = serde_json::Map::new();
        attrs.insert("POSITION".to_string(), json!(pos_acc));
        if let Some(n) = norm_acc {
            attrs.insert("NORMAL".to_string(), json!(n));
        }
        if let Some(uv) = uv_acc {
            attrs.insert("TEXCOORD_0".to_string(), json!(uv));
        }
        if let Some(col) = color_acc {
            attrs.insert("COLOR_0".to_string(), json!(col));
        }
        let clamped_mat = (mat_idx as usize).min(material_count.saturating_sub(1));
        primitives.push(json!({
            "attributes": attrs,
            "indices": idx_acc,
            "material": clamped_mat,
            "mode": 4
        }));
    }

    let mesh_idx = gltf_meshes.len();
    gltf_meshes.push(json!({
        "name": mesh.id,
        "primitives": primitives
    }));
    mesh_idx
}

fn push_vec3_accessor(
    data: &[[f32; 3]],
    bounds: Option<([f32; 3], [f32; 3])>,
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
) -> usize {
    pad_to_4(bin, 0);
    let offset = bin.len();
    for v in data {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let bv_idx = buffer_views.len();
    buffer_views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": TARGET_ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    let mut acc = json!({
        "bufferView": bv_idx,
        "componentType": COMPONENT_FLOAT,
        "count": data.len(),
        "type": "VEC3"
    });
    if let Some((min_v, max_v)) = bounds {
        acc["min"] = json!(min_v);
        acc["max"] = json!(max_v);
    }
    accessors.push(acc);
    acc_idx
}

fn push_vec2_accessor(
    data: &[[f32; 2]],
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
) -> usize {
    pad_to_4(bin, 0);
    let offset = bin.len();
    for v in data {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let bv_idx = buffer_views.len();
    buffer_views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": TARGET_ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": bv_idx,
        "componentType": COMPONENT_FLOAT,
        "count": data.len(),
        "type": "VEC2"
    }));
    acc_idx
}

fn push_vec4_accessor(
    data: &[[f32; 4]],
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
) -> usize {
    pad_to_4(bin, 0);
    let offset = bin.len();
    for v in data {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let bv_idx = buffer_views.len();
    buffer_views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": TARGET_ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": bv_idx,
        "componentType": COMPONENT_FLOAT,
        "count": data.len(),
        "type": "VEC4"
    }));
    acc_idx
}

fn push_u32_index_accessor(
    data: &[u32],
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
) -> usize {
    pad_to_4(bin, 0);
    let offset = bin.len();
    for &i in data {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let byte_len = bin.len() - offset;
    let bv_idx = buffer_views.len();
    buffer_views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": TARGET_ELEMENT_ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": bv_idx,
        "componentType": COMPONENT_UNSIGNED_INT,
        "count": data.len(),
        "type": "SCALAR"
    }));
    acc_idx
}

fn pad_to_4(buf: &mut Vec<u8>, pad_byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(pad_byte);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MaterialDef, SceneNode, Transform};

    #[test]
    fn exports_valid_glb_header_and_json_chunk() {
        let mut scene = SceneIr::new();
        let mat = scene.add_material(MaterialDef::default());
        let mesh_idx = scene.add_mesh(MeshData {
            id: "quad".to_string(),
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            face_material_indices: vec![mat],
            ..Default::default()
        });
        scene.add_node(SceneNode {
            id: "n0".to_string(),
            parent: None,
            name: "QuadNode".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(mesh_idx),
            tags: BTreeMap::new(),
            sockets: vec![],
        });
        scene.finalize();

        let glb = export_glb(&scene).expect("GLB export failed");
        assert!(glb.len() > 28);
        assert_eq!(&glb[0..4], b"glTF");
        let total_len = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        assert_eq!(total_len, glb.len());

        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let parsed: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        assert_eq!(parsed["asset"]["version"], "2.0");
        assert_eq!(parsed["meshes"].as_array().unwrap().len(), 1);
    }
}
