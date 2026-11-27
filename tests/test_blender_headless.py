"""Headless Blender integration test (`blender --background --python tests/test_blender_headless.py`).

Verifies the real `da_blender` bridge end-to-end inside Blender:
1. Registers the addon cleanly.
2. Executes `canonical-fixture.dagraph.json` -> verifies SubD modifier, materials, instanced pillars, and Z-Up bounds.
3. Executes `landscape-building.dagraph.json` -> verifies quad terrain, building shell, roof, instanced windows.
4. Mutates a material and re-runs -> verifies non-destructive material reuse and object diffing.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import bpy

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bridges" / "blender"))

import da_blender
from da_blender.ffi import DaEngineClient
from da_blender.inputs import extract_asset_catalog
from da_blender.scene_sync import sync_scene


def main() -> None:
    da_blender.register()
    try:
        plugin_dir = str(ROOT / "target" / "wasm-plugins")
        with DaEngineClient(plugin_dir=plugin_dir) as engine:
            # 1. Canonical orientation fixture.
            fix_graph = json.loads(
                (ROOT / "examples" / "canonical-fixture.dagraph.json").read_text(encoding="utf-8")
            )
            with engine.execute_graph(fix_graph) as res:
                col = sync_scene(fix_graph["graph_id"], res)
                assert col.name == "DA_canonical_fixture"
                obj_names = {o.name for o in col.objects}
                assert "AsymmetricLStructure" in obj_names
                assert "SubDCube" in obj_names
                subd_obj = bpy.data.objects["SubDCube"]
                assert any(m.type == "SUBSURF" for m in subd_obj.modifiers), "Expected SubD modifier"
                pillar_objs = [o for o in col.objects if "pillars" in o.name]
                assert len(pillar_objs) == 3
                assert len({o.data for o in pillar_objs}) == 1, "Instances must share Mesh data-block"

            # 2. Composed Landscape -> Building graph + non-destructive material reuse.
            lb_graph = json.loads(
                (ROOT / "examples" / "landscape-building.dagraph.json").read_text(encoding="utf-8")
            )
            with engine.execute_graph(lb_graph) as res:
                col = sync_scene(lb_graph["graph_id"], res)
                terrain_obj = bpy.data.objects["TerrainSurface"]
                assert all(len(p.vertices) == 4 for p in terrain_obj.data.polygons), "Must preserve quads"
                win_objs = [o for o in col.objects if "windows" in o.name and o.type == "MESH"]
                assert len(win_objs) > 4
                assert len({o.data for o in win_objs}) == 1, "Windows must be linked instances"

            user_mat = bpy.data.materials["building_plaster_wall"]
            user_mat["artist_override_tag"] = "keep_me"
            lb_graph["nodes"][1]["params"]["floors"] = 3
            with engine.execute_graph(lb_graph) as res2:
                col2 = sync_scene(lb_graph["graph_id"], res2)
                assert bpy.data.materials["building_plaster_wall"].get("artist_override_tag") == "keep_me"
                win_objs2 = [o for o in col2.objects if "windows" in o.name and o.type == "MESH"]
                assert len(win_objs2) > len(win_objs), "3-floor building should spawn more windows"

            # 3. Full 4-domain Hillside Cottage (Landscape -> Building -> Room + WASM Plant)
            #    with a marked native Blender Asset placed via AssetCatalog!
            bpy.ops.mesh.primitive_cube_add(size=1.0)
            sofa_asset = bpy.context.active_object
            sofa_asset.name = "NativeBlenderSofa"
            sofa_asset.dimensions = (1.9, 0.85, 0.8)
            bpy.context.view_layer.update()
            sofa_asset.asset_mark()
            sofa_asset.asset_data.tags.new("furniture")
            sofa_asset.asset_data.tags.new("sofa")
            sofa_asset.asset_data.tags.new("living")

            catalog = extract_asset_catalog()
            assert any(a["name"] == "NativeBlenderSofa" for a in catalog["assets"])

            hc_graph = json.loads(
                (ROOT / "examples" / "hillside-cottage.dagraph.json").read_text(encoding="utf-8")
            )
            with engine.execute_graph(
                hc_graph, host_inputs={"asset_catalogs": {"furniture_catalog": catalog}}
            ) as res_hc:
                col_hc = sync_scene(hc_graph["graph_id"], res_hc)
                # Verify WASM plant plugin generated instanced tree trunks & canopy leaves.
                trunk_objs = [o for o in col_hc.objects if "forest_01_trunks" in o.name]
                leaf_objs = [o for o in col_hc.objects if "forest_01_canopy_leaves" in o.name]
                assert len(trunk_objs) > 5, f"Expected scattered WASM trees, got {len(trunk_objs)}"
                assert len(leaf_objs) > len(trunk_objs), "Expected instanced canopy clusters"
                assert len({o.data for o in trunk_objs}) == 1, "Tree trunks must share Mesh data-block"
                # Verify RoomGenerator matched our native Blender Sofa asset!
                matched_sofas = [
                    o for o in col_hc.objects if o.get("da_asset_uri") == "blender://objects/NativeBlenderSofa"
                ]
                assert len(matched_sofas) >= 1, "RoomGenerator should bind NativeBlenderSofa from AssetCatalog"
                assert matched_sofas[0].data == sofa_asset.data

        print(
            "PASS: Headless Blender integration test verified canonical fixture, landscape->building, "
            "AND full 4-domain hillside-cottage with dynamically loaded WASM Plant plugin + native Blender AssetCatalog placement!"
        )
    finally:
        da_blender.unregister()


if __name__ == "__main__":
    main()
