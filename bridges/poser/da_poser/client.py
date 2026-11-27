"""Dual-transport DA client for Poser (Local HTTP da-daemon + optional in-process FFI).

Uses only Python 3 standard library (`urllib.request`, `json`, `time`) so it runs
inside Poser 12/13+ without third-party pip dependencies.
"""

from __future__ import annotations

import json
import os
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Optional


def default_discovery_path() -> Path:
    home = os.environ.get("USERPROFILE") or os.environ.get("HOME") or str(Path.home())
    return Path(home) / ".da" / "daemon.json"


class DaemonClient:
    """Authenticated localhost HTTP client for `da-daemon`."""

    def __init__(
        self,
        host: str,
        port: int,
        token: str,
        timeout: float = 30.0,
    ):
        self.base_url = f"http://{host}:{port}"
        self.token = token
        self.timeout = timeout

    @classmethod
    def from_discovery_file(cls, path: Optional[Path] = None) -> "DaemonClient":
        p = path or default_discovery_path()
        data = json.loads(Path(p).read_text(encoding="utf-8"))
        return cls(host=data["host"], port=int(data["port"]), token=data["token"])

    def _request(self, method: str, path: str, body: Optional[dict[str, Any]] = None) -> Any:
        url = f"{self.base_url}{path}"
        data = json.dumps(body).encode("utf-8") if body is not None else None
        req = urllib.request.Request(url, data=data, method=method)
        req.add_header("Authorization", f"Bearer {self.token}")
        if data is not None:
            req.add_header("Content-Type", "application/json")
        with urllib.request.urlopen(req, timeout=self.timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def health(self) -> dict[str, Any]:
        return self._request("GET", "/v1/health")

    def list_plugins(self) -> dict[str, Any]:
        return self._request("GET", "/v1/plugins")

    def validate_graph(self, graph: dict[str, Any]) -> list[dict[str, Any]]:
        resp = self._request("POST", "/v1/graphs/validate", graph)
        return resp.get("diagnostics", [])

    def run_job(
        self,
        graph: dict[str, Any],
        export_format: str = "obj",
        host_inputs: Optional[dict[str, Any]] = None,
        lod: int = 0,
        poll_interval: float = 0.05,
        max_wait_secs: float = 120.0,
    ) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "graph": graph,
            "lod": lod,
            "export_format": export_format,
        }
        if host_inputs:
            payload["host_inputs"] = host_inputs

        submitted = self._request("POST", "/v1/jobs", payload)
        job_id = submitted["job_id"]
        deadline = time.monotonic() + max_wait_secs
        while time.monotonic() < deadline:
            rec = self._request("GET", f"/v1/jobs/{job_id}")
            if rec["status"] in ("completed", "failed", "cancelled"):
                return rec
            time.sleep(poll_interval)
        raise TimeoutError(f"Timed out waiting for da-daemon job {job_id}")

    def shutdown(self) -> dict[str, Any]:
        return self._request("POST", "/v1/shutdown")
