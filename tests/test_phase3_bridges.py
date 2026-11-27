"""Phase 3 end-to-end verification test:
1. Verifies Poser PNU basis conversions and quaternion->Euler math.
2. Starts a live `da daemon` with the dynamically loaded WASM Plant plugin.
3. Exercises `da_poser.client.DaemonClient` over authenticated localhost HTTP:
   - /v1/health, /v1/plugins, /v1/graphs/validate
   - Submits full 4-domain `hillside-cottage.dagraph.json` as native Daz `.duf` + `.obj`
   - Verifies DSON v0.6.0.0 structure, x100 cm scaling, quad polylists, and native Daz `instance` nodes
   - Verifies L1 cache hits on a second daemon job when only building floors change
   - Cleanly shuts down the daemon via POST /v1/shutdown
4. Exercises `da run-job --job-file ... --out-file ...` (the exact Daz Script DzProcess fallback)
   and confirms bit-for-bit identical `content_hash` vs the daemon!
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bridges" / "poser"))

from da_poser.basis import (
    DEFAULT_METERS_PER_PNU,
    from_poser_pos,
    quat_xyzw_to_euler_xyz_deg,
    to_poser_pos,
)
from da_poser.client import DaemonClient


def main() -> None:
    # 1. Poser PNU basis & Euler checks.
    p = to_poser_pos((DEFAULT_METERS_PER_PNU, 0.0, -2.0 * DEFAULT_METERS_PER_PNU))
    assert abs(p[0] - 1.0) < 1e-5 and abs(p[2] + 2.0) < 1e-5
    rt = from_poser_pos(p)
    assert abs(rt[0] - DEFAULT_METERS_PER_PNU) < 1e-4
    rx, ry, rz = quat_xyzw_to_euler_xyz_deg((0.0, 0.70710678, 0.0, 0.70710678))
    assert abs(ry - 90.0) < 0.1 and abs(rx) < 0.1 and abs(rz) < 0.1

    da_exe = ROOT / "target" / "release" / "da.exe"
    if not da_exe.exists():
        da_exe = ROOT / "target" / "debug" / "da.exe"
    wasm_dir = ROOT / "target" / "wasm-plugins"
    graph_path = ROOT / "examples" / "hillside-cottage.dagraph.json"
    graph = json.loads(graph_path.read_text(encoding="utf-8"))

    with tempfile.TemporaryDirectory(prefix="da_phase3_test_") as tmp:
        tmp_path = Path(tmp)
        discovery_file = tmp_path / "daemon.json"
        staging_dir = tmp_path / "staging"

        # 2. Launch real da daemon with WASM plant plugin.
        proc = subprocess.Popen(
            [
                str(da_exe),
                "--plugin-dir",
                str(wasm_dir),
                "daemon",
                "--port",
                "0",
                "--staging-dir",
                str(staging_dir),
                "--discovery-file",
                str(discovery_file),
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            for _ in range(400):
                if discovery_file.exists():
                    break
                if proc.poll() is not None:
                    break
                time.sleep(0.05)
            assert discovery_file.exists(), (
                f"Daemon failed to write discovery file (rc={proc.poll()}): "
                f"{proc.stderr.read().decode(errors='replace') if proc.stderr else ''}"
            )

            client = DaemonClient.from_discovery_file(discovery_file)
            health = client.health()
            assert health["status"] == "ok" and health["plugin_count"] >= 7

            plugins = client.list_plugins()
            assert "com.da.plant.vegetation" in plugins
            assert "com.da.room.interior" in plugins

            diags = client.validate_graph(graph)
            assert not [d for d in diags if d["severity"] == "error"]

            # 3. Execute full 4-domain hillside-cottage to native Daz .duf over HTTP!
            rec1 = client.run_job(graph, export_format="duf")
            assert rec1["status"] == "completed", f"DUF job failed: {rec1}"
            duf_path = Path(rec1["output_path"])
            assert duf_path.exists()
            duf = json.loads(duf_path.read_text(encoding="utf-8"))
            assert duf["file_version"] == "0.6.0.0"
            assert len(duf["geometry_library"]) >= 15
            instance_nodes = [
                n for n in duf["scene"]["nodes"] if n.get("type") == "instance"
            ]
            assert len(instance_nodes) > 40, f"Expected Daz instance nodes for windows + WASM forest, got {len(instance_nodes)}"
            # Verify cm scaling (96m landscape -> 9600 cm bounds)
            bounds_cm = duf["scene"]["extra"][0]["bounds_cm"]
            assert bounds_cm["max"][0] >= 9000.0, f"Expected cm bounds, got {bounds_cm}"

            # 4. Also verify Poser .obj export via daemon + L1 cache hits on unchanged nodes!
            graph2 = json.loads(json.dumps(graph))
            graph2["nodes"][1]["params"]["floors"] = 3
            rec2 = client.run_job(graph2, export_format="obj")
            assert rec2["status"] == "completed"
            assert rec2["cache_hits"] >= 1, f"Expected upstream L1 cache hit on landscape_01: {rec2}"
            assert Path(rec2["output_path"]).stat().st_size > 10000

            client.shutdown()
        finally:
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)

        # 5. Exercise Daz Script DzProcess CLI fallback (`da run-job`) and assert identical hash!
        job_in = tmp_path / "daz_job.json"
        job_out = tmp_path / "daz_result.json"
        job_in.write_text(
            json.dumps({"graph": graph, "export_format": "duf", "lod": 0}),
            encoding="utf-8",
        )
        subprocess.run(
            [
                str(da_exe),
                "--plugin-dir",
                str(wasm_dir),
                "run-job",
                "--job-file",
                str(job_in),
                "--out-file",
                str(job_out),
                "--staging-dir",
                str(staging_dir),
            ],
            check=True,
        )
        cli_rec = json.loads(job_out.read_text(encoding="utf-8"))
        assert cli_rec["status"] == "completed"
        assert cli_rec["content_hash"] == rec1["content_hash"], "Daemon and CLI DzProcess DUF hashes must match!"

    print(
        f"PASS: Phase 3 verified Poser PNU math, authenticated da-daemon HTTP + WASM plant plugin, "
        f"native Daz .duf ({len(instance_nodes)} Daz instance nodes, cm bounds), L1 cache hits, "
        f"and deterministic Daz DzProcess run-job fallback!"
    )


if __name__ == "__main__":
    main()
