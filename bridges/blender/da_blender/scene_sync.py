"""Non-destructive Scene IR -> Blender scene synchronization.

- Preserves quad/ngon topology and SubD/edge-crease hints.
- Reuses existing Blender materials matching `slot_name` so artist lookdev edits survive re-runs.
- Uses linked Mesh data-blocks for `InstanceBatch` instancing.
- Tags managed objects with `da_node_id` & `da_content_hash` inside a dedicated Collection.
"""

from __future__ import annotations

from typing import Any

import bpy

from .basis import to_blender_pos, to_blender_quat_wxyz, to_blender_scale
from .ffi import DaExecResult


def _get_or_create_collection(name: str, parent: bpy.types.Collection) -> bpy.types.Collection:
    col = bpy.data.collections.get(name)
    if col is None:
        col = bpy.data.collections.new(name)
        parent.children.link(col)
    elif col.name not in parent.children:
        parent.children.link(col)
    return col


def _get_or_create_material(mat_def: dict[str, Any]) -> bpy.types.Material:
    slot_name = mat_def["slot_name"]
    existing = bpy.data.materials.get(slot_name)
    if existing is not None:
        # Preserve artist-edited native Blender material!
        return existing

    mat = bpy.data.materials.new(name=slot_name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        base = mat_def.get("base_color", [0.8, 0.8, 0.8, 1.0])
        bsdf.inputs["Base Color"].default_value = (base[0], base[1], base[2], base[3])
        bsdf.inputs["Metallic"].default_value = float(mat_def.get("metallic", 0.0))
        bsdf.inputs["Roughness"].default_value = float(mat_def.get("roughness", 0.7))
        if base[3] < 0.99 and "Alpha" in bsdf.inputs:
            bsdf.inputs["Alpha"].default_value = float(base[3])
    mat.use_backface_culling = not bool(mat_def.get("double_sided", False))
    return mat


def _build_blender_mesh(
    result: DaExecResult,
    mesh_idx: int,
    mesh_summary: dict[str, Any],
    materials: list[bpy.types.Material],
) -> bpy.types.Mesh:
    mesh_name = f"DA_{mesh_summary['id']}"
    me = bpy.data.meshes.get(mesh_name)
    if me is None:
        me = bpy.data.meshes.new(mesh_name)
    else:
        me.clear_geometry()
        me.materials.clear()

    raw_positions = result.mesh_positions(mesh_idx)
    verts = [to_blender_pos(p) for p in raw_positions]
    face_counts = result.mesh_face_counts(mesh_idx)
    face_indices = result.mesh_face_indices(mesh_idx)
    face_mats = result.mesh_face_materials(mesh_idx)

    faces = []
    cursor = 0
    for c in face_counts:
        faces.append(tuple(face_indices[cursor : cursor + c]))
        cursor += c

    me.from_pydata(verts, [], faces)

    for mat in materials:
        me.materials.append(mat)
    if face_mats and len(face_mats) == len(me.polygons):
        me.polygons.foreach_set("material_index", face_mats)

    # UV sets.
    for uv_idx, uv_name in enumerate(mesh_summary.get("uv_set_names", [])):
        uvs = result.mesh_uvs(mesh_idx, uv_idx)
        if len(uvs) == len(verts):
            uv_layer = me.uv_layers.new(name=uv_name)
            loop_uvs = [coord for loop in me.loops for coord in uvs[loop.vertex_index]]
            uv_layer.data.foreach_set("uv", loop_uvs)

    # Vertex color attributes.
    for ch_idx, ch_name in enumerate(mesh_summary.get("vertex_color_names", [])):
        colors = result.mesh_vertex_colors(mesh_idx, ch_idx)
        if len(colors) == len(verts):
            attr = me.color_attributes.new(name=ch_name, type="FLOAT_COLOR", domain="POINT")
            flat = [c for rgba in colors for c in rgba]
            attr.data.foreach_set("color", flat)

    # Edge creases for SubD meshes (compatible with Blender 3.x and 4.x).
    creases = mesh_summary.get("edge_creases", [])
    if creases:
        crease_map = {
            (min(c["v0"], c["v1"]), max(c["v0"], c["v1"])): float(c["weight"]) for c in creases
        }
        edge_weights = [
            crease_map.get(
                (min(e.vertices[0], e.vertices[1]), max(e.vertices[0], e.vertices[1])), 0.0
            )
            for e in me.edges
        ]
        if len(me.edges) > 0 and hasattr(me.edges[0], "crease"):
            me.edges.foreach_set("crease", edge_weights)
        else:
            attr = me.attributes.get("crease_edge") or me.attributes.new(
                name="crease_edge", type="FLOAT", domain="EDGE"
            )
            attr.data.foreach_set("value", edge_weights)

    me.update(calc_edges=True)
    return me


def _apply_transform(obj: bpy.types.Object, transform: dict[str, Any]) -> None:
    obj.location = to_blender_pos(transform["translation"])
    obj.rotation_mode = "QUATERNION"
    obj.rotation_quaternion = to_blender_quat_wxyz(transform["rotation_xyzw"])
    obj.scale = to_blender_scale(transform["scale"])


def sync_scene(graph_id: str, result: DaExecResult) -> bpy.types.Collection:
    """Synchronizes a `DaExecResult` into a managed Blender Collection."""
    manifest = result.manifest
    col = _get_or_create_collection(f"DA_{graph_id}", bpy.context.scene.collection)

    # Index existing managed objects for non-destructive replacement.
    existing_objs: dict[str, bpy.types.Object] = {
        obj.get("da_node_id"): obj for obj in col.objects if obj.get("da_node_id")
    }
    touched_ids: set[str] = set()

    # 1. Materials.
    materials = [_get_or_create_material(m) for m in manifest.get("materials", [])]

    # 2. Meshes.
    blender_meshes: list[bpy.types.Mesh] = [
        _build_blender_mesh(result, idx, summary, materials)
        for idx, summary in enumerate(manifest.get("meshes", []))
    ]

    # 3. Nodes.
    nodes = manifest.get("nodes", [])
    node_objects: list[bpy.types.Object] = []
    content_hash = manifest.get("content_hash", "")

    for node in nodes:
        node_id = node["id"]
        payload = node.get("payload", "none")
        data_block = None
        subd_hint = None
        resolved_asset_uri = None

        if isinstance(payload, dict) and "mesh" in payload:
            mesh_idx = int(payload["mesh"])
            data_block = blender_meshes[mesh_idx]
            subd_hint = manifest["meshes"][mesh_idx].get("subd_hint")
        elif isinstance(payload, dict) and "asset_ref" in payload:
            asset_ref = manifest["asset_refs"][int(payload["asset_ref"])]
            uri = asset_ref.get("uri", "")
            resolved_asset_uri = uri
            if uri.startswith("blender://objects/"):
                native_name = uri[len("blender://objects/") :]
                native_obj = bpy.data.objects.get(native_name)
                if native_obj is not None and native_obj.data is not None:
                    data_block = native_obj.data
            if data_block is None and asset_ref.get("fallback_mesh") is not None:
                data_block = blender_meshes[int(asset_ref["fallback_mesh"])]

        obj = existing_objs.get(node_id)
        if obj is not None and obj.type == ("MESH" if data_block else "EMPTY"):
            obj.name = node["name"]
            if data_block is not None:
                obj.data = data_block
        else:
            if obj is not None:
                bpy.data.objects.remove(obj, do_unlink=True)
            obj = bpy.data.objects.new(node["name"], data_block)
            col.objects.link(obj)

        obj["da_graph_id"] = graph_id
        obj["da_node_id"] = node_id
        obj["da_content_hash"] = content_hash
        if resolved_asset_uri:
            obj["da_asset_uri"] = resolved_asset_uri
        _apply_transform(obj, node["transform"])

        # Apply SubD modifier if requested by Scene IR.
        if isinstance(subd_hint, dict) and "catmull_clark" in subd_hint:
            level = int(subd_hint["catmull_clark"].get("level", 1))
            mod = obj.modifiers.get("DA_Subsurf") or obj.modifiers.new("DA_Subsurf", "SUBSURF")
            mod.levels = level
            mod.render_levels = level

        touched_ids.add(node_id)
        node_objects.append(obj)

    # Wire parent-child relationships.
    for idx, node in enumerate(nodes):
        parent_idx = node.get("parent")
        if parent_idx is not None and 0 <= parent_idx < len(node_objects):
            node_objects[idx].parent = node_objects[parent_idx]
        else:
            node_objects[idx].parent = None

    # 4. Expand InstanceBatches as memory-efficient linked Mesh objects.
    for idx, node in enumerate(nodes):
        payload = node.get("payload", "none")
        if not (isinstance(payload, dict) and "instance_batch" in payload):
            continue
        batch_idx = int(payload["instance_batch"])
        batch_summary = manifest["instance_batches"][batch_idx]
        proto = batch_summary["prototype"]
        if not (isinstance(proto, dict) and "mesh" in proto):
            continue
        proto_mesh = blender_meshes[int(proto["mesh"])]

        translations = result.instance_translations(batch_idx)
        rotations = result.instance_rotations(batch_idx)
        scales = result.instance_scales(batch_idx)
        parent_obj = node_objects[idx]

        for inst_i in range(len(translations)):
            inst_id = f"{node['id']}__inst_{inst_i}"
            inst_obj = existing_objs.get(inst_id)
            if inst_obj is not None and inst_obj.type == "MESH":
                inst_obj.data = proto_mesh
            else:
                if inst_obj is not None:
                    bpy.data.objects.remove(inst_obj, do_unlink=True)
                inst_obj = bpy.data.objects.new(f"{batch_summary['id']}_{inst_i}", proto_mesh)
                col.objects.link(inst_obj)

            inst_obj.parent = parent_obj
            inst_obj["da_graph_id"] = graph_id
            inst_obj["da_node_id"] = inst_id
            inst_obj["da_content_hash"] = content_hash
            inst_obj.location = to_blender_pos(translations[inst_i])
            inst_obj.rotation_mode = "QUATERNION"
            inst_obj.rotation_quaternion = to_blender_quat_wxyz(rotations[inst_i])
            inst_obj.scale = to_blender_scale(scales[inst_i])
            touched_ids.add(inst_id)

    # 5. Clean up removed generated objects only.
    for old_id, old_obj in existing_objs.items():
        if old_id not in touched_ids:
            bpy.data.objects.remove(old_obj, do_unlink=True)

    return col
