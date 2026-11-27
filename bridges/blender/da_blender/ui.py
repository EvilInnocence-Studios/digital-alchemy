"""Dynamic Blender N-Panel UI driven by *.dagraph.json and generator manifests."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any, Optional

import bpy

from .ffi import DaEngineClient, DaFfiError
from .inputs import extract_asset_catalog
from .scene_sync import sync_scene

_ENGINE: Optional[DaEngineClient] = None


def _get_engine() -> DaEngineClient:
    global _ENGINE
    if _ENGINE is None:
        _ENGINE = DaEngineClient()
    return _ENGINE


class DA_ParamOverrideItem(bpy.types.PropertyGroup):
    node_id: bpy.props.StringProperty(name="Node ID")
    param_id: bpy.props.StringProperty(name="Param ID")
    label: bpy.props.StringProperty(name="Label")
    param_type: bpy.props.StringProperty(name="Type")
    group: bpy.props.StringProperty(name="Group")
    bool_val: bpy.props.BoolProperty(name="Bool")
    int_val: bpy.props.IntProperty(name="Int")
    float_val: bpy.props.FloatProperty(name="Float")
    str_val: bpy.props.StringProperty(name="String")


class DA_SceneSettings(bpy.types.PropertyGroup):
    graph_path: bpy.props.StringProperty(
        name="Graph File",
        description="Path to a *.dagraph.json document",
        subtype="FILE_PATH",
    )
    seed_override: bpy.props.IntProperty(name="Seed", default=42, min=0)
    use_seed_override: bpy.props.BoolProperty(name="Override Seed", default=False)
    lod: bpy.props.IntProperty(name="LOD", default=0, min=0, max=3)
    status_text: bpy.props.StringProperty(name="Status", default="Ready")
    overrides: bpy.props.CollectionProperty(type=DA_ParamOverrideItem)


def _load_graph_with_overrides(settings: DA_SceneSettings) -> dict[str, Any]:
    path = Path(bpy.path.abspath(settings.graph_path))
    graph = json.loads(path.read_text(encoding="utf-8"))
    if settings.use_seed_override:
        graph["seed"] = int(settings.seed_override)

    by_node = {n["id"]: n for n in graph.get("nodes", [])}
    for item in settings.overrides:
        node = by_node.get(item.node_id)
        if node is None:
            continue
        params = node.setdefault("params", {})
        if item.param_type == "bool":
            params[item.param_id] = bool(item.bool_val)
        elif item.param_type in ("int", "seed"):
            params[item.param_id] = int(item.int_val)
        elif item.param_type == "float":
            params[item.param_id] = float(item.float_val)
        elif item.param_type in ("string", "enum", "material_ref"):
            params[item.param_id] = str(item.str_val)
    return graph


class DA_OT_LoadGraph(bpy.types.Operator):
    bl_idname = "da.load_graph"
    bl_label = "Load Graph Parameters"

    def execute(self, context):
        settings = context.scene.da_settings
        try:
            engine = _get_engine()
            plugins = engine.list_plugins()
            path = Path(bpy.path.abspath(settings.graph_path))
            graph = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:
            self.report({"ERROR"}, str(exc))
            return {"CANCELLED"}

        settings.overrides.clear()
        settings.seed_override = int(graph.get("seed", 0))
        by_node = {n["id"]: n for n in graph.get("nodes", [])}

        # Populate exposed parameters first, or all node parameters if none exposed.
        exposed = graph.get("exposed_parameters", [])
        targets = (
            [(e["target_node"], e["target_param"], e.get("label"), e.get("group")) for e in exposed]
            if exposed
            else [
                (n["id"], p["id"], p["label"], p.get("group"))
                for n in graph.get("nodes", [])
                for p in plugins.get(n["generator"], {}).get("parameters", [])
            ]
        )

        for node_id, param_id, label, group in targets:
            node = by_node.get(node_id)
            if not node:
                continue
            manifest = plugins.get(node["generator"], {})
            spec = next((p for p in manifest.get("parameters", []) if p["id"] == param_id), None)
            if not spec:
                continue
            val = node.get("params", {}).get(param_id, spec["default"])
            item = settings.overrides.add()
            item.node_id = node_id
            item.param_id = param_id
            item.label = label or spec["label"]
            item.param_type = spec["type"]
            item.group = group or spec.get("group") or "Parameters"
            if spec["type"] == "bool":
                item.bool_val = bool(val)
            elif spec["type"] in ("int", "seed"):
                item.int_val = int(val)
            elif spec["type"] == "float":
                item.float_val = float(val)
            else:
                item.str_val = str(val)

        settings.status_text = f"Loaded {len(settings.overrides)} parameters"
        return {"FINISHED"}


class DA_OT_Generate(bpy.types.Operator):
    bl_idname = "da.generate"
    bl_label = "Generate Scene"

    def execute(self, context):
        settings = context.scene.da_settings
        try:
            engine = _get_engine()
            graph = _load_graph_with_overrides(settings)
            host_inputs = {"asset_catalogs": {"default_catalog": extract_asset_catalog()}}
            with engine.execute_graph(graph, host_inputs=host_inputs, lod=settings.lod) as result:
                col = sync_scene(graph["graph_id"], result)
                stats = result.manifest["stats"]
                settings.status_text = (
                    f"OK ({col.name}): {stats['nodes_executed']} nodes "
                    f"({stats['cache_hits']} cached)"
                )
        except (DaFfiError, Exception) as exc:
            settings.status_text = f"Error: {exc}"
            self.report({"ERROR"}, str(exc))
            return {"CANCELLED"}
        return {"FINISHED"}


class DA_PT_MainPanel(bpy.types.Panel):
    bl_label = "Digital Alchemy"
    bl_idname = "DA_PT_main_panel"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Digital Alchemy"

    def draw(self, context):
        layout = self.layout
        settings = context.scene.da_settings

        layout.prop(settings, "graph_path")
        row = layout.row(align=True)
        row.operator("da.load_graph", icon="FILE_REFRESH")
        row.operator("da.generate", icon="PLAY")

        box = layout.box()
        box.prop(settings, "use_seed_override")
        if settings.use_seed_override:
            box.prop(settings, "seed_override")
        box.prop(settings, "lod")

        if settings.overrides:
            pbox = layout.box()
            pbox.label(text="Graph Parameters", icon="PREFERENCES")
            for item in settings.overrides:
                if item.param_type == "bool":
                    pbox.prop(item, "bool_val", text=item.label)
                elif item.param_type in ("int", "seed"):
                    pbox.prop(item, "int_val", text=item.label)
                elif item.param_type == "float":
                    pbox.prop(item, "float_val", text=item.label)
                else:
                    pbox.prop(item, "str_val", text=item.label)

        layout.label(text=settings.status_text, icon="INFO")


_CLASSES = (
    DA_ParamOverrideItem,
    DA_SceneSettings,
    DA_OT_LoadGraph,
    DA_OT_Generate,
    DA_PT_MainPanel,
)


def register():
    for cls in _CLASSES:
        bpy.utils.register_class(cls)
    bpy.types.Scene.da_settings = bpy.props.PointerProperty(type=DA_SceneSettings)


def unregister():
    global _ENGINE
    if _ENGINE is not None:
        _ENGINE.close()
        _ENGINE = None
    del bpy.types.Scene.da_settings
    for cls in reversed(_CLASSES):
        bpy.utils.unregister_class(cls)
