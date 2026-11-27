//! Native Daz Studio User File (`.duf` / DSON v0.6.0.0) exporter.
//!
//! Translates Canonical Scene IR (RH, Y-Up, meters) into Daz Studio native space:
//! - Right-Handed, Y-Up, **Centimeters (`x100.0`)**
//! - Preserves quad & ngon `polylist` topology and Catmull-Clark SubD hints
//! - Emits `uv_set_library` and Iray PBR-ready `material_library` with semantic slot names
//! - Emits native Daz `instance` nodes for `InstanceBatch` payloads
//! - Preserves symbolic `daz://` `AssetRefData` URIs (or falls back to procedural proxy meshes)

use glam::{EulerRot, Quat};
use serde_json::{Value, json};

use crate::{
    InstancePrototype, IrError, MeshData, NodePayload, SceneIr, SubdHint, Transform,
};

const METERS_TO_CM: f32 = 100.0;

/// Exports a `SceneIr` to a DSON-compliant Daz Studio `.duf` UTF-8 JSON document.
pub fn export_duf(scene: &SceneIr, scene_title: &str) -> Result<String, IrError> {
    scene.validate()?;

    let mut geometry_library = Vec::<Value>::new();
    let mut uv_set_library = Vec::<Value>::new();
    let mut material_library = Vec::<Value>::new();
    let mut node_library = Vec::<Value>::new();
    let mut scene_nodes = Vec::<Value>::new();
    let mut scene_materials = Vec::<Value>::new();

    // 1. Export Geometry & UV libraries (scaled to centimeters, preserving quads/ngons + SubD).
    let mut geom_ids: Vec<String> = Vec::with_capacity(scene.meshes.len());
    let mut uv_ids: Vec<Option<String>> = Vec::with_capacity(scene.meshes.len());

    for (mesh_idx, mesh) in scene.meshes.iter().enumerate() {
        let geom_id = sanitize_id(&format!("geom_{}_{}", mesh_idx, mesh.id));
        let uv_id = mesh
            .uv_sets
            .first()
            .filter(|u| !u.coords.is_empty())
            .map(|_| format!("{geom_id}_uv0"));

        if let Some(uid) = &uv_id {
            let uv0 = &mesh.uv_sets[0];
            let values: Vec<[f32; 2]> = uv0.coords.clone();
            uv_set_library.push(json!({
                "id": uid,
                "name": uv0.name,
                "label": uv0.name,
                "vertex_count": mesh.positions.len(),
                "uvs": {
                    "count": values.len(),
                    "values": values
                }
            }));
        }

        geometry_library.push(build_duf_geometry(mesh, &geom_id, uv_id.as_deref(), scene));
        geom_ids.push(geom_id);
        uv_ids.push(uv_id);
    }

    // 2. Export Material library (Iray Uber PBR compatible base channels).
    let mut mat_ids: Vec<String> = Vec::with_capacity(scene.materials.len());
    for (mat_idx, mat) in scene.materials.iter().enumerate() {
        let mid = sanitize_id(&format!("mat_{}_{}", mat_idx, mat.slot_name));
        material_library.push(json!({
            "id": mid,
            "name": mat.slot_name,
            "type": "iray_uber",
            "diffuse": {
                "channel": {
                    "id": "diffuse",
                    "type": "color",
                    "value": [mat.base_color[0], mat.base_color[1], mat.base_color[2]],
                    "current_value": [mat.base_color[0], mat.base_color[1], mat.base_color[2]]
                }
            },
            "diffuse_strength": {
                "channel": { "id": "diffuse_strength", "type": "float", "value": 1.0 }
            },
            "extra": [{
                "type": "studio_material_channels",
                "channels": [
                    { "channel": { "id": "Metallic Weight", "type": "float", "value": mat.metallic } },
                    { "channel": { "id": "Glossy Roughness", "type": "float", "value": mat.roughness } },
                    { "channel": { "id": "Cutout Opacity", "type": "float", "value": mat.base_color[3] } }
                ]
            }]
        }));
        mat_ids.push(mid);
    }

    // 3. Create prototype nodes for any mesh referenced by an InstanceBatch (so Daz `instance`
    //    nodes can target a real prototype node in the scene).
    let mut batch_proto_node_ids: Vec<Option<String>> = vec![None; scene.instance_batches.len()];
    let mut proto_root_created = false;
    let proto_root_id = "da_instance_prototypes".to_string();

    for (batch_idx, batch) in scene.instance_batches.iter().enumerate() {
        let proto_mesh_idx = match batch.prototype {
            InstancePrototype::Mesh(mi) => Some(mi as usize),
            InstancePrototype::AssetRef(ai) => scene
                .asset_refs
                .get(ai as usize)
                .and_then(|a| a.fallback_mesh)
                .map(|mi| mi as usize),
        };
        let Some(mi) = proto_mesh_idx else {
            continue;
        };
        if !proto_root_created {
            proto_root_created = true;
            node_library.push(build_duf_node_def(&proto_root_id, "DA_Prototypes", "node"));
            scene_nodes.push(build_duf_scene_node(
                &proto_root_id,
                &proto_root_id,
                "DA_Prototypes",
                None,
                None,
                Transform::IDENTITY,
                false, // Hidden prototype container
                json!({ "da_role": "prototype_container" }),
            ));
        }

        let pnode_id = sanitize_id(&format!("proto_batch_{}_{}", batch_idx, batch.id));
        node_library.push(build_duf_node_def(&pnode_id, &pnode_id, "node"));
        scene_nodes.push(build_duf_scene_node(
            &pnode_id,
            &pnode_id,
            &format!("Proto_{}", batch.id),
            Some(&proto_root_id),
            Some(&geom_ids[mi]),
            Transform::IDENTITY,
            false,
            json!({ "da_role": "instance_prototype", "batch_id": batch.id }),
        ));
        append_scene_materials_for_mesh(
            &pnode_id,
            &geom_ids[mi],
            &scene.meshes[mi],
            scene,
            &mat_ids,
            &mut scene_materials,
        );
        batch_proto_node_ids[batch_idx] = Some(pnode_id);
    }

    // 4. Emit SceneNode hierarchy + native Daz `instance` nodes for InstanceBatches.
    let node_duf_ids: Vec<String> = scene
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| sanitize_id(&format!("node_{}_{}", i, n.id)))
        .collect();

    for (idx, node) in scene.nodes.iter().enumerate() {
        let duf_id = &node_duf_ids[idx];
        let parent_url = node.parent.map(|p| format!("#{}", node_duf_ids[p as usize]));

        let mut geom_ref: Option<&str> = None;
        let mut extra_meta = json!({
            "da_node_id": node.id,
            "da_tags": node.tags,
        });

        match node.payload {
            NodePayload::Mesh(mi) => {
                let m_i = mi as usize;
                geom_ref = Some(&geom_ids[m_i]);
                append_scene_materials_for_mesh(
                    duf_id,
                    &geom_ids[m_i],
                    &scene.meshes[m_i],
                    scene,
                    &mat_ids,
                    &mut scene_materials,
                );
            }
            NodePayload::AssetRef(ai) => {
                if let Some(aref) = scene.asset_refs.get(ai as usize) {
                    extra_meta["da_asset_uri"] = json!(aref.uri);
                    extra_meta["da_asset_tags"] = json!(aref.query_tags);
                    if let Some(fb) = aref.fallback_mesh {
                        let m_i = fb as usize;
                        geom_ref = Some(&geom_ids[m_i]);
                        append_scene_materials_for_mesh(
                            duf_id,
                            &geom_ids[m_i],
                            &scene.meshes[m_i],
                            scene,
                            &mat_ids,
                            &mut scene_materials,
                        );
                    }
                }
            }
            _ => {}
        }

        node_library.push(build_duf_node_def(duf_id, &node.name, "node"));
        scene_nodes.push(build_duf_scene_node(
            duf_id,
            duf_id,
            &node.name,
            parent_url.as_deref(),
            geom_ref,
            node.transform,
            true,
            extra_meta,
        ));

        // Emit native Daz `instance` nodes parented to this batch node!
        if let NodePayload::InstanceBatch(bi) = node.payload
            && let Some(batch) = scene.instance_batches.get(bi as usize)
            && let Some(proto_id) = &batch_proto_node_ids[bi as usize]
        {
            for k in 0..batch.len() {
                let inst_id = sanitize_id(&format!("{}_inst_{}", duf_id, k));
                let inst_t = Transform {
                    translation: batch.translations[k],
                    rotation_xyzw: batch.rotations_xyzw[k],
                    scale: batch.scales[k],
                };
                scene_nodes.push(build_duf_instance_node(
                    &inst_id,
                    &format!("{}_{}", batch.id, k),
                    &format!("#{duf_id}"),
                    &format!("#{proto_id}"),
                    inst_t,
                ));
            }
        }
    }

    let duf_doc = json!({
        "file_version": "0.6.0.0",
        "asset_info": {
            "id": format!("/DA/{}.duf", sanitize_id(scene_title)),
            "type": "scene_subset",
            "contributor": {
                "author": "Digital Alchemy",
                "email": "",
                "website": ""
            },
            "revision": "1.0",
            "modified": "2026-01-01T00:00:00Z"
        },
        "geometry_library": geometry_library,
        "uv_set_library": uv_set_library,
        "material_library": material_library,
        "node_library": node_library,
        "scene": {
            "nodes": scene_nodes,
            "materials": scene_materials,
            "extra": [{
                "type": "da_framework_metadata",
                "scene_ir_version": scene.version,
                "content_hash": scene.content_hash_hex(),
                "unit_scale_cm": METERS_TO_CM,
                "bounds_cm": {
                    "min": [
                        scene.bounds.min[0] * METERS_TO_CM,
                        scene.bounds.min[1] * METERS_TO_CM,
                        scene.bounds.min[2] * METERS_TO_CM
                    ],
                    "max": [
                        scene.bounds.max[0] * METERS_TO_CM,
                        scene.bounds.max[1] * METERS_TO_CM,
                        scene.bounds.max[2] * METERS_TO_CM
                    ]
                }
            }]
        }
    });

    serde_json::to_string_pretty(&duf_doc)
        .map_err(|e| IrError::Export(format!("Failed to serialize DUF JSON: {e}")))
}

fn build_duf_geometry(
    mesh: &MeshData,
    geom_id: &str,
    uv_id: Option<&str>,
    scene: &SceneIr,
) -> Value {
    let verts_cm: Vec<[f32; 3]> = mesh
        .positions
        .iter()
        .map(|p| [p[0] * METERS_TO_CM, p[1] * METERS_TO_CM, p[2] * METERS_TO_CM])
        .collect();

    // Collect distinct material slot names used by this mesh.
    let mut used_mats: Vec<u32> = Vec::new();
    let mut local_mat_lookup = std::collections::BTreeMap::<u32, usize>::new();
    for face_idx in 0..mesh.face_vertex_counts.len() {
        let gm = mesh.face_material_indices.get(face_idx).copied().unwrap_or(0);
        if let std::collections::btree_map::Entry::Vacant(e) = local_mat_lookup.entry(gm) {
            e.insert(used_mats.len());
            used_mats.push(gm);
        }
    }
    if used_mats.is_empty() {
        used_mats.push(0);
        local_mat_lookup.insert(0, 0);
    }

    let mat_group_names: Vec<String> = used_mats
        .iter()
        .map(|&gm| {
            scene
                .materials
                .get(gm as usize)
                .map(|m| m.slot_name.clone())
                .unwrap_or_else(|| "default_material".to_string())
        })
        .collect();

    // Build DSON polylist: each entry is [polygon_group_idx, material_group_idx, v0, v1, ...].
    let mut polylist: Vec<Vec<u32>> = Vec::with_capacity(mesh.face_vertex_counts.len());
    let mut cursor = 0usize;
    for (face_idx, &count) in mesh.face_vertex_counts.iter().enumerate() {
        let c = count as usize;
        let gm = mesh.face_material_indices.get(face_idx).copied().unwrap_or(0);
        let local_m = *local_mat_lookup.get(&gm).unwrap_or(&0) as u32;
        let mut poly = Vec::with_capacity(c + 2);
        poly.push(0); // polygon group 0 ("default")
        poly.push(local_m);
        for k in 0..c {
            poly.push(mesh.face_vertex_indices[cursor + k]);
        }
        polylist.push(poly);
        cursor += c;
    }

    let (geom_type, subd_level) = match mesh.subd_hint {
        SubdHint::None => ("polygon_mesh", 0u8),
        SubdHint::CatmullClark { level } => ("subdivision_surface", level.max(1)),
    };

    let mut geom = json!({
        "id": geom_id,
        "name": mesh.id,
        "type": geom_type,
        "vertices": {
            "count": verts_cm.len(),
            "values": verts_cm
        },
        "polygon_groups": {
            "count": 1,
            "values": ["default"]
        },
        "polygon_material_groups": {
            "count": mat_group_names.len(),
            "values": mat_group_names
        },
        "polylist": {
            "count": polylist.len(),
            "values": polylist
        }
    });

    if let Some(uid) = uv_id {
        geom["default_uv_set"] = json!(format!("#{uid}"));
    }
    if subd_level > 0 {
        geom["edge_interpolation_mode"] = json!("edges_and_corners");
        geom["extra"] = json!([{
            "type": "studio_geometry_channels",
            "channels": [{
                "channel": {
                    "id": "SubDIALevel",
                    "type": "int",
                    "value": subd_level
                }
            }]
        }]);
    }
    geom
}

fn build_duf_node_def(id: &str, label: &str, node_type: &str) -> Value {
    json!({
        "id": id,
        "name": id,
        "type": node_type,
        "label": label,
        "rotation_order": "XYZ",
        "inherits_scale": true,
        "center_point": [
            { "id": "x", "type": "float", "value": 0.0 },
            { "id": "y", "type": "float", "value": 0.0 },
            { "id": "z", "type": "float", "value": 0.0 }
        ],
        "end_point": [
            { "id": "x", "type": "float", "value": 0.0 },
            { "id": "y", "type": "float", "value": 100.0 },
            { "id": "z", "type": "float", "value": 0.0 }
        ]
    })
}

fn transform_to_duf_channels(t: Transform) -> (Value, Value, Value) {
    let q = Quat::from_array(t.rotation_xyzw).normalize();
    let (rx, ry, rz) = q.to_euler(EulerRot::XYZ);
    let translation = json!([
        { "id": "x", "type": "float", "value": t.translation[0] * METERS_TO_CM, "current_value": t.translation[0] * METERS_TO_CM },
        { "id": "y", "type": "float", "value": t.translation[1] * METERS_TO_CM, "current_value": t.translation[1] * METERS_TO_CM },
        { "id": "z", "type": "float", "value": t.translation[2] * METERS_TO_CM, "current_value": t.translation[2] * METERS_TO_CM }
    ]);
    let rotation = json!([
        { "id": "x", "type": "float", "value": rx.to_degrees(), "current_value": rx.to_degrees() },
        { "id": "y", "type": "float", "value": ry.to_degrees(), "current_value": ry.to_degrees() },
        { "id": "z", "type": "float", "value": rz.to_degrees(), "current_value": rz.to_degrees() }
    ]);
    let scale = json!([
        { "id": "x", "type": "float", "value": t.scale[0], "current_value": t.scale[0] },
        { "id": "y", "type": "float", "value": t.scale[1], "current_value": t.scale[1] },
        { "id": "z", "type": "float", "value": t.scale[2], "current_value": t.scale[2] }
    ]);
    (translation, rotation, scale)
}

#[allow(clippy::too_many_arguments)]
fn build_duf_scene_node(
    id: &str,
    url_id: &str,
    label: &str,
    parent_url: Option<&str>,
    geom_id: Option<&str>,
    transform: Transform,
    visible: bool,
    extra_meta: Value,
) -> Value {
    let (translation, rotation, scale) = transform_to_duf_channels(transform);
    let mut node = json!({
        "id": id,
        "url": format!("#{url_id}"),
        "name": id,
        "label": label,
        "translation": translation,
        "rotation": rotation,
        "scale": scale,
        "extra": [{
            "type": "studio_node_channels",
            "channels": [{
                "channel": { "id": "Visible", "type": "bool", "value": visible, "current_value": visible }
            }]
        }, {
            "type": "da_node_metadata",
            "data": extra_meta
        }]
    });
    if let Some(p) = parent_url {
        node["parent"] = json!(p);
    }
    if let Some(gid) = geom_id {
        node["geometries"] = json!([{
            "id": format!("{id}_geom"),
            "url": format!("#{gid}")
        }]);
    }
    node
}

fn build_duf_instance_node(
    id: &str,
    label: &str,
    parent_url: &str,
    target_node_url: &str,
    transform: Transform,
) -> Value {
    let (translation, rotation, scale) = transform_to_duf_channels(transform);
    json!({
        "id": id,
        "url": target_node_url,
        "name": id,
        "label": label,
        "type": "instance",
        "parent": parent_url,
        "translation": translation,
        "rotation": rotation,
        "scale": scale
    })
}

fn append_scene_materials_for_mesh(
    node_id: &str,
    geom_id: &str,
    mesh: &MeshData,
    scene: &SceneIr,
    mat_ids: &[String],
    scene_materials: &mut Vec<Value>,
) {
    let mut seen = std::collections::BTreeSet::new();
    for face_idx in 0..mesh.face_vertex_counts.len() {
        let gm = mesh.face_material_indices.get(face_idx).copied().unwrap_or(0);
        if seen.insert(gm)
            && let (Some(mat_def), Some(mid)) =
                (scene.materials.get(gm as usize), mat_ids.get(gm as usize))
        {
            scene_materials.push(json!({
                "id": format!("{node_id}_{mid}"),
                "url": format!("#{mid}"),
                "geometry": format!("#{geom_id}"),
                "groups": [mat_def.slot_name]
            }));
        }
    }
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InstanceBatch, MaterialDef, SceneNode, UvSet};
    use std::collections::BTreeMap;

    #[test]
    fn exports_dson_duf_with_cm_scale_quads_subd_and_instances() {
        let mut scene = SceneIr::new();
        let mat = scene.add_material(MaterialDef {
            slot_name: "stone_wall".to_string(),
            base_color: [0.5, 0.5, 0.5, 1.0],
            roughness: 0.8,
            ..Default::default()
        });
        let quad = MeshData {
            id: "subd_quad".to_string(),
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 2.0, 0.0],
                [0.0, 2.0, 0.0],
            ],
            uv_sets: vec![UvSet {
                name: "UVMap".to_string(),
                coords: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            }],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            face_material_indices: vec![mat],
            subd_hint: SubdHint::CatmullClark { level: 2 },
            ..Default::default()
        };
        let mi = scene.add_mesh(quad);

        let mut batch = InstanceBatch {
            id: "pillars".to_string(),
            prototype: InstancePrototype::Mesh(mi),
            translations: vec![],
            rotations_xyzw: vec![],
            scales: vec![],
            per_instance_seed: vec![],
            per_instance_tint: None,
        };
        batch.push_transform(Transform::from_translation([2.5, 0.0, -1.0]), 1);
        batch.push_transform(Transform::from_translation([5.0, 0.0, -1.0]), 2);
        let bi = scene.instance_batches.len() as u32;
        scene.instance_batches.push(batch);

        scene.add_node(SceneNode {
            id: "hero".to_string(),
            parent: None,
            name: "HeroQuad".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::Mesh(mi),
            tags: BTreeMap::new(),
            sockets: vec![],
        });
        scene.add_node(SceneNode {
            id: "batch_node".to_string(),
            parent: None,
            name: "PillarBatch".to_string(),
            transform: Transform::IDENTITY,
            payload: NodePayload::InstanceBatch(bi),
            tags: BTreeMap::new(),
            sockets: vec![],
        });
        scene.finalize();

        let duf_str = export_duf(&scene, "unit_test").unwrap();
        let parsed: Value = serde_json::from_str(&duf_str).unwrap();

        assert_eq!(parsed["file_version"], "0.6.0.0");
        // Verify meters -> cm scaling on vertex [1.0, 2.0, 0.0] => [100.0, 200.0, 0.0].
        assert_eq!(
            parsed["geometry_library"][0]["vertices"]["values"][2],
            json!([100.0, 200.0, 0.0])
        );
        // Verify SubD hint preserved and quad polylist has 6 entries [pg, mg, v0, v1, v2, v3].
        assert_eq!(parsed["geometry_library"][0]["type"], "subdivision_surface");
        assert_eq!(
            parsed["geometry_library"][0]["polylist"]["values"][0]
                .as_array()
                .unwrap()
                .len(),
            6
        );
        // Verify 2 native Daz `instance` nodes emitted with cm translations.
        let instances: Vec<&Value> = parsed["scene"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n.get("type").and_then(Value::as_str) == Some("instance"))
            .collect();
        assert_eq!(instances.len(), 2);
        assert_eq!(instances[0]["translation"][0]["value"], json!(250.0));
    }
}
