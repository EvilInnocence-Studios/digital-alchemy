"""Extracts Blender scene selections and marked Assets into canonical DA host inputs."""

from __future__ import annotations

from typing import Any

import bpy
from mathutils import Vector

from .basis import from_blender_pos


def extract_selected_curves() -> dict[str, Any]:
    """Converts selected Blender Curve objects into canonical `CurveSetData`."""
    curves = []
    for obj in bpy.context.selected_objects:
        if obj.type != "CURVE":
            continue
        mw = obj.matrix_world
        for spline in obj.data.splines:
            pts = []
            if spline.type == "BEZIER":
                for bp in spline.bezier_points:
                    wp = mw @ bp.co
                    pts.append(list(from_blender_pos((wp.x, wp.y, wp.z))))
            else:
                for p in spline.points:
                    wp = mw @ Vector((p.co.x, p.co.y, p.co.z))
                    pts.append(list(from_blender_pos((wp.x, wp.y, wp.z))))
            if pts:
                curves.append({"closed": bool(spline.use_cyclic_u), "points": pts, "radii": []})
    return {"id": "blender_selection_curves", "curves": curves}


def extract_asset_catalog() -> dict[str, Any]:
    """Scans marked Blender object assets in the current file into canonical `AssetCatalog`."""
    entries = []
    for obj in bpy.data.objects:
        if obj.asset_data is None:
            continue
        bb_pts = [from_blender_pos(c) for c in obj.bound_box]
        bmin = [min(p[i] for p in bb_pts) for i in range(3)]
        bmax = [max(p[i] for p in bb_pts) for i in range(3)]
        tags = [t.name for t in obj.asset_data.tags]
        entries.append(
            {
                "uri": f"blender://objects/{obj.name}",
                "name": obj.name,
                "tags": tags,
                "bounds_min": bmin,
                "bounds_max": bmax,
                "pivot": [0.0, 0.0, 0.0],
            }
        )
    return {"schema_version": "1.0.0", "host": "blender", "assets": entries}
