"""End-to-end smoke test verifying the real compiled da_ffi shared library
via the Blender bridge's pure-Python ctypes wrapper (`ffi.py`) and `basis.py`.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bridges" / "blender"))

from da_blender.basis import from_blender_pos, to_blender_pos, to_blender_quat_wxyz
from da_blender.ffi import DaEngineClient


def main() -> None:
    # 1. Verify basis round-trip math.
    p = (1.5, 2.25, -3.75)
    bp = to_blender_pos(p)
    assert bp == (1.5, 3.75, 2.25), f"Unexpected Blender pos: {bp}"
    assert from_blender_pos(bp) == p, "Round-trip failed"
    assert to_blender_quat_wxyz((0.1, 0.2, 0.3, 0.9)) == (0.9, 0.1, -0.3, 0.2)

    # 2. Load compiled Rust da_ffi library via ctypes and list plugins.
    with DaEngineClient() as engine:
        plugins = engine.list_plugins()
        assert "com.da.landscape.erosion" in plugins
        assert "com.da.building.modular" in plugins
        assert "com.da.test.canonical_fixture" in plugins

        # 3. Validate & execute the composed Landscape -> Building graph.
        graph_path = ROOT / "examples" / "landscape-building.dagraph.json"
        graph = json.loads(graph_path.read_text(encoding="utf-8"))
        diags = engine.validate_graph(graph)
        errors = [d for d in diags if d["severity"] == "error"]
        assert not errors, f"Unexpected validation errors: {errors}"

        progress_events: list[tuple[float, str]] = []
        with engine.execute_graph(
            graph, progress_cb=lambda f, s: progress_events.append((f, s))
        ) as res1:
            manifest = res1.manifest
            assert len(manifest["meshes"]) >= 4, "Expected terrain, water, shell, roof, window meshes"
            assert len(manifest["instance_batches"]) >= 1, "Expected instanced windows"
            assert len(manifest["heightfields"]) == 1

            pos0 = res1.mesh_positions(0)
            assert len(pos0) == manifest["meshes"][0]["vertex_count"]
            counts0 = res1.mesh_face_counts(0)
            assert len(counts0) == manifest["meshes"][0]["face_count"]
            assert all(c == 4 for c in counts0), "Landscape terrain must preserve quad topology"

            win_t = res1.instance_translations(0)
            assert len(win_t) == manifest["instance_batches"][0]["count"]
            assert len(win_t) > 0

            glb = res1.export_glb()
            assert glb[:4] == b"glTF" and len(glb) > 1024

            hash1 = manifest["content_hash"]

        # 4. Modify only building floors -> landscape_01 MUST hit L1 cache!
        graph["nodes"][1]["params"]["floors"] = 3
        with engine.execute_graph(graph) as res2:
            stats2 = res2.manifest["stats"]
            assert stats2["cache_hits"] == 1, f"Expected 1 cache hit, got {stats2}"
            assert "landscape_01" in stats2["cached_nodes"]
            assert res2.manifest["content_hash"] != hash1

    print(
        f"PASS: Python ctypes FFI test verified {len(plugins)} plugins, "
        f"{len(progress_events)} progress callbacks, quad mesh zero-copy views, "
        f"GLB export, and L1 upstream cache hit."
    )


if __name__ == "__main__":
    main()
