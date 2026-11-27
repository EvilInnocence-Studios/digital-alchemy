#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [ -d "$HOME/.cargo/bin" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust is required for the one-time build. Install it from https://rustup.rs and re-run ./scripts/setup.sh"
  exit 1
fi

echo "[1/4] Checking WebAssembly plugin support..."
if ! rustup target list --installed | grep -q "wasm32-unknown-unknown"; then
  rustup target add wasm32-unknown-unknown
fi

echo "[2/4] Building Digital Alchemy engine & plugins..."
cargo build --release -p da-cli -p da-ffi
cargo build --release -p da-gen-plant -p da-gen-skyscraper --target wasm32-unknown-unknown

if [ -f "editor/package.json" ] && command -v npm >/dev/null 2>&1; then
  echo "[2b/4] Building React/Vite Visual Node Editor bundle..."
  (
    cd editor
    if [ ! -d "node_modules" ]; then
      npm install --no-audit --no-fund
    fi
    npm run build
  )
fi

echo "[3/4] Packaging dist/ and host bridges..."
mkdir -p dist/plugins/plant.dapkg dist/plugins/skyscraper.dapkg bridges/blender/da_blender/bin bridges/blender/da_blender/plugins/plant.dapkg bridges/blender/da_blender/plugins/skyscraper.dapkg
cp target/release/da dist/da
cp target/wasm32-unknown-unknown/release/da_gen_plant.wasm dist/plugins/plant.dapkg/plugin.wasm
cp target/wasm32-unknown-unknown/release/da_gen_plant.wasm bridges/blender/da_blender/plugins/plant.dapkg/plugin.wasm
cp target/wasm32-unknown-unknown/release/da_gen_skyscraper.wasm dist/plugins/skyscraper.dapkg/plugin.wasm
cp target/wasm32-unknown-unknown/release/da_gen_skyscraper.wasm bridges/blender/da_blender/plugins/skyscraper.dapkg/plugin.wasm

if [ "$(uname)" = "Darwin" ]; then
  LIB="libda_ffi.dylib"
  mkdir -p bridges/unity/Plugins/macOS
  cp "target/release/$LIB" "bridges/unity/Plugins/macOS/$LIB"
else
  LIB="libda_ffi.so"
  mkdir -p bridges/unity/Plugins/Linux/x86_64
  cp "target/release/$LIB" "bridges/unity/Plugins/Linux/x86_64/$LIB"
fi
cp "target/release/$LIB" "dist/$LIB"
cp "target/release/$LIB" "bridges/blender/da_blender/bin/$LIB"

echo "[4/4] Creating Blender Add-on zip (dist/digital_alchemy_blender_addon.zip)..."
(cd bridges/blender && zip -rq "$ROOT/dist/digital_alchemy_blender_addon.zip" da_blender)

echo ""
echo "Setup complete! Run ./scripts/launch.sh to open Digital Alchemy."
