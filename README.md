# Digital Alchemy — Procedural 3D Content Generation Framework

Create procedural **landscapes, buildings, skyscrapers, furnished rooms, and forests** once, preview them live in 3D, and bring them straight into **Blender, Daz Studio, Poser, Unity**, or any **glTF / OpenUSD** app.

---

## Getting Started (2 Steps)

### Step 1: One-Time Setup
> **Prerequisite:** If you don't already have Rust installed, download and run the installer from [rustup.rs](https://rustup.rs) first (just press Enter for defaults).

- **Windows:** Double-click **`setup.bat`** in this folder.
- **macOS / Linux:** Run `./scripts/setup.sh` in Terminal.

That builds everything automatically and prepares ready-to-install files in `dist/`.

### Step 2: Launch Digital Alchemy
- **Windows:** Double-click **`Launch-Digital-Alchemy.bat`**.
- **macOS / Linux:** Run `./scripts/launch.sh`.

Your web browser will open automatically to **Digital Alchemy** (`http://127.0.0.1:8765/`):
1. Pick an example scene from the top dropdown (try **`hillside-cottage.dagraph.json`**).
2. Click any node on the canvas to tweak sliders (mountain height, floors, roof style, tree species, etc.).
3. Click **Generate Preview** to inspect the 3D scene right in the viewport.
4. Click **`.glb`**, **`.duf (Daz)`**, **`.usda (USD)`**, or **`.obj (Poser)`** to export!

---

## Using Inside Your 3D App

### Blender (3.6+ and 4.x)
1. Open Blender → **Edit → Preferences → Add-ons → Install...**
2. Select **`dist/digital_alchemy_blender_addon.zip`** and enable **Digital Alchemy**.
3. Open the 3D Viewport sidebar (`N` key) → click the **Digital Alchemy** tab.
4. Choose a graph file (e.g., `examples/hillside-cottage.dagraph.json`), click **Load Graph Parameters**, and click **Generate Scene**.
   - *Tip:* Mark any furniture object as a Blender Asset with tags like `furniture`, `sofa`, or `living`, and rooms will place your own assets automatically!

### Daz Studio (4.10+)
1. Double-click **`Launch-Digital-Alchemy.bat`** (leave the window open for fast caching).
2. In Daz Studio, open **`bridges/daz/DA_Studio.dsa`** (or drag it onto the Daz viewport).
3. Choose a graph file, pick your seed, and click **Generate & Merge**.
   - Generates native `.duf` geometry in centimeters with SubD support, Iray PBR base channels, and native Daz instances—safely grouped under `DA_<graph>` without touching your figures or lights.

### Poser (12 / 13+)
1. Double-click **`Launch-Digital-Alchemy.bat`** (leave the window open).
2. Copy the **`bridges/poser/`** folder into your Poser runtime at `Runtime/Python/poserScripts/ScriptsMenu/DA/`.
3. In Poser, run **Scripts → DA → DA_Generator**.

### Unity Editor (2022.3+ / Unity 6)
1. In Unity, open **Window → Package Manager → `+` → Add package from disk...**
2. Select **`bridges/unity/package.json`** (`setup.bat` already copied the native plugin DLL into place).
3. In the Project window, right-click → **Create → Digital Alchemy → Graph Asset**, point it at any file in `examples/`, and click **Generate Scene**.

---

## Included Content Generators

| Generator | What It Creates |
| :--- | :--- |
| **Eroded Landscape** | Mountainous terrain with hydraulic & thermal erosion, biome masks (grass/rock/snow/sand), and optional water plane. |
| **Modular Building** | Multi-story structures seated onto terrain slopes with gable, hip, or flat roofs, doors, instanced windows, and interior floorplans. |
| **Room & Interior** | Floorboards, baseboards, ceiling light sockets, and constraint-placed furniture (using your own host asset libraries or proxy meshes). |
| **Botanical Plant & Forest** | Portable `.wasm` plugin generating branching oak/pine/shrub trees with wind skeletons and forest scattering that avoids buildings and water. |
| **Skyscraper & Urban Plaza** | Portable `.wasm` plugin turning any 2D lot footprint into a multi-tier high-rise with setback/tapered/cantilevered/bundled/twisted profile transitions, modular instanced facades, crowns, and optional landscaped plazas & sky terraces. |

---

## Documentation

### For Artists & End Users
- **[End-User & Artist Guide](docs/user-guide.md)** — Installing, using Digital Alchemy's Visual Node Editor & 3D Preview, generator parameter reference, caching, and FAQ.
- **[Host Application Guides](docs/host-guides.md)** — Step-by-step setup & workflows for **Blender**, **Daz Studio**, **Poser**, **Unity Editor**, and choosing export formats (`.glb`, `.duf`, `.usda`, `.obj`).

### For Plugin & Bridge Developers
- **[Plugin Developer Guide](docs/plugin-developer-guide.md)** — Authoring, testing, and distributing write-once WebAssembly (`.wasm`) content generators with `da-plugin-sdk`, `da-stdlib`, and the raw WASM ABI.
- **[Host Bridge Developer Guide](docs/host-bridge-developer-guide.md)** — Integrating new third-party 3D applications via the C ABI (`da_core.h`) or local HTTP daemon (`da-daemon`), coordinate/winding conversion matrix, and non-destructive sync checklist.

---

<details>
<summary><strong>Quick Developer Reference (CLI, Architecture & Tests)</strong></summary>

### Architecture & Design Docs
- [design/architecture.md](design/architecture.md) — System architecture & design principles
- [design/implementation-plan.md](design/implementation-plan.md) — Phased implementation plan & ABI/wire contracts

### Command-Line Usage
`dist/da` auto-discovers `dist/plugins` automatically:
```powershell
# Export any graph directly from the terminal
.\dist\da.exe run examples\hillside-cottage.dagraph.json --out scene.glb
.\dist\da.exe run examples\hillside-cottage.dagraph.json --out scene.duf
.\dist\da.exe run examples\hillside-cottage.dagraph.json --out scene.usda

# Scaffold a new write-once WASM generator plugin
.\dist\da.exe init-plugin my-prop-gen
```

### Running the Full Test & Lint Suite
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

</details>
