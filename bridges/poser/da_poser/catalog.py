"""Scans a Poser Runtime Props folder into canonical AssetCatalog JSON."""

from __future__ import annotations

from pathlib import Path
from typing import Any


def scan_poser_props(props_dir: str) -> dict[str, Any]:
    entries = []
    root = Path(props_dir)
    if root.exists():
        for ext in ("*.pp2", "*.ppz", "*.obj"):
            for p in root.rglob(ext):
                stem = p.stem
                tokens = [t.lower() for t in stem.replace("-", "_").split("_") if len(t) >= 3]
                tags = ["furniture", *dict.fromkeys(tokens)]
                entries.append(
                    {
                        "uri": f"poser://{p.as_posix()}",
                        "name": stem,
                        "tags": tags,
                        "bounds_min": [-0.5, 0.0, -0.5],
                        "bounds_max": [0.5, 1.0, 0.5],
                        "pivot": [0.0, 0.0, 0.0],
                    }
                )
    return {"schema_version": "1.0.0", "host": "poser", "assets": entries}
