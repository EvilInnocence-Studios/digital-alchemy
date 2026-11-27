# Digital Alchemy — Daz Studio Bridge (Daz Script + Local IPC Daemon / CLI)

This bridge integrates **Digital Alchemy** into **Daz Studio 4.10+** with zero C++ SDK / MSVC ABI friction by combining lightweight Daz Script with native DSON `.duf` emission from the Rust core.

## Features
- **Dual Transport:** Automatically connects to a running `da daemon` over localhost HTTP (for instant L1 cache hits) and falls back cleanly to `da run-job` via `DzProcess` if no daemon is running.
- **Native `.duf` Fidelity:** Preserves quad/ngon topology, Catmull-Clark SubD hints, UV maps, centimeter (`×100`) scaling, Iray Uber PBR base channels, and native Daz `instance` nodes for foliage/windows.
- **Non-Destructive Scene Sync:** Wraps generated items inside a managed `DA_<graph_id>` root node and preserves all user Genesis figures, lights, cameras, and unrelated props on re-generation.
- **Daz Asset Library Scanner:** Indexes local `.duf` prop folders into canonical `AssetCatalog` JSON for `Room` and `Plant` generators.

## Quick Start
1. Build the CLI & WASM plant plugin:
   ```powershell
   cargo build -p da-cli
   cargo build -p da-gen-plant --target wasm32-unknown-unknown --release
   ```
2. *(Optional for fast caching)* Start the local daemon:
   ```powershell
   cargo run -p da-cli -- --plugin-dir target/wasm-plugins daemon
   ```
3. In Daz Studio, run `File > Merge...` or open `bridges/daz/DA_Studio.dsa` in the Script IDE and click **Execute**.
