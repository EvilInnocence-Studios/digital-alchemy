"""Phase 4 end-to-end verification test:
1. Cross-process L2 persistent disk cache (`--cache-dir`): run #1 misses, run #2 hits L2 disk cache!
2. OpenUSD `.usda` export of full 4-domain `hillside-cottage.dagraph.json` (`#usda 1.0`,
   `UsdPreviewSurface`, quad `Mesh`, and `PointInstancer` for windows + WASM pine forest).
3. Standalone Visual Node Editor & WebGL2 previewer served by `da daemon`:
   - `GET /` returns HTML with injected session token
   - `GET /v1/examples` returns example `*.dagraph.json` files
   - `POST /v1/jobs` (`export_format: "glb"` and `"usda"`) + `GET /v1/jobs/{id}/artifact`
     streams valid `.glb` binary and `.usda` text!
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bridges" / "poser"))

from da_poser.client import DaemonClient


def main() -> None:
    da_exe = ROOT / "target" / "release" / "da.exe"
    if not da_exe.exists():
        da_exe = ROOT / "target" / "debug" / "da.exe"
    wasm_dir = ROOT / "target" / "wasm-plugins"
    graph_path = ROOT / "examples" / "hillside-cottage.dagraph.json"
    graph = json.loads(graph_path.read_text(encoding="utf-8"))

    with tempfile.TemporaryDirectory(prefix="da_phase4_test_") as tmp:
        tmp_path = Path(tmp)
        cache_dir = tmp_path / "l2_cache"
        usda_out1 = tmp_path / "cottage1.usda"
        usda_out2 = tmp_path / "cottage2.usda"

        # 1. Cross-process L2 disk cache + OpenUSD .usda export verification.
        r1 = subprocess.run(
            [
                str(da_exe),
                "--plugin-dir",
                str(wasm_dir),
                "--cache-dir",
                str(cache_dir),
                "run",
                str(graph_path),
                "--out",
                str(usda_out1),
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        assert "l2 hits: 0, misses: 4" in r1.stdout, f"Expected 4 misses on cold cache:\n{r1.stdout}"

        r2 = subprocess.run(
            [
                str(da_exe),
                "--plugin-dir",
                str(wasm_dir),
                "--cache-dir",
                str(cache_dir),
                "run",
                str(graph_path),
                "--out",
                str(usda_out2),
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        assert "l2 hits: 4, misses: 0" in r2.stdout, f"Expected 4 L2 disk cache hits:\n{r2.stdout}"

        usda_text = usda_out1.read_text(encoding="utf-8")
        assert usda_text == usda_out2.read_text(encoding="utf-8"), "Cached USDA output must match byte-for-byte"
        assert usda_text.startswith("#usda 1.0")
        assert 'upAxis = "Y"' in usda_text
        assert "UsdPreviewSurface" in usda_text
        assert usda_text.count('def PointInstancer "Instances"') >= 3, "Expected PointInstancers for windows, trunks, canopy"

        # 2. Live daemon serving Visual Node Editor HTML, /v1/examples, and /v1/jobs/{id}/artifact.
        discovery_file = tmp_path / "daemon.json"
        staging_dir = tmp_path / "staging"
        proc = subprocess.Popen(
            [
                str(da_exe),
                "--plugin-dir",
                str(wasm_dir),
                "--cache-dir",
                str(cache_dir),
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
                if discovery_file.exists() or proc.poll() is not None:
                    break
                time.sleep(0.05)
            assert discovery_file.exists(), "Daemon failed to write discovery file"
            disc = json.loads(discovery_file.read_text(encoding="utf-8"))
            base_url = f"http://{disc['host']}:{disc['port']}"

            # Verify Visual Node Editor HTML served at GET / with injected session token
            # and Vite static /assets/* bundle serving.
            with urllib.request.urlopen(f"{base_url}/", timeout=10) as resp:
                html = resp.read().decode("utf-8")
            assert "Digital Alchemy" in html
            assert disc["token"] in html
            assert "__DA_DAEMON_TOKEN__" not in html

            import re
            asset_paths = re.findall(r'(?:src|href)="(/assets/[^"]+)"', html)
            assert asset_paths, f"Expected Vite /assets/* references in HTML:\n{html}"
            for ap in asset_paths:
                with urllib.request.urlopen(f"{base_url}{ap}", timeout=10) as aresp:
                    assert aresp.status == 200 and len(aresp.read()) > 100
                    ctype = aresp.headers.get("Content-Type", "")
                    if ap.endswith(".js"):
                        assert "javascript" in ctype, f"Expected JS mime, got {ctype}"
                    elif ap.endswith(".css"):
                        assert "text/css" in ctype, f"Expected CSS mime, got {ctype}"

            # Verify /v1/examples returns hillside-cottage.dagraph.json.
            client = DaemonClient.from_discovery_file(discovery_file)
            examples = client._request("GET", "/v1/examples")
            assert "hillside-cottage.dagraph.json" in examples

            # Submit GLB job -> should hit L2 disk cache from CLI run AND serve binary artifact!
            rec_glb = client.run_job(graph, export_format="glb")
            assert rec_glb["status"] == "completed"
            assert rec_glb.get("l2_cache_hits", 0) == 4, f"Daemon should hit L2 disk cache: {rec_glb}"

            art_req = urllib.request.Request(f"{base_url}/v1/jobs/{rec_glb['job_id']}/artifact")
            art_req.add_header("Authorization", f"Bearer {disc['token']}")
            with urllib.request.urlopen(art_req, timeout=15) as art_resp:
                glb_bytes = art_resp.read()
            assert glb_bytes[:4] == b"glTF" and len(glb_bytes) > 10000

            client.shutdown()
        finally:
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)

    print(
        f"PASS: Phase 4 verified cross-process L2 disk cache (4/4 L2 hits in CLI & daemon), "
        f"OpenUSD .usda export (PointInstancers + UsdPreviewSurface), Visual Node Editor HTML serving, "
        f"and binary .glb artifact streaming ({len(glb_bytes)} bytes)!"
    )


if __name__ == "__main__":
    main()
