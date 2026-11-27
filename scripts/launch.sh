#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ ! -x "$ROOT/dist/da" ]; then
  "$ROOT/scripts/setup.sh"
fi

exec "$ROOT/dist/da" \
  --plugin-dir "$ROOT/dist/plugins" \
  --cache-dir "$ROOT/dist/cache" \
  daemon --port 8765 --staging-dir "$ROOT/dist/staging" --open
