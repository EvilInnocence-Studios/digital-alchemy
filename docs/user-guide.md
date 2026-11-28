# Digital Alchemy — End-User & Artist Guide

Welcome to **Digital Alchemy**! This guide walks you through installing Digital Alchemy, designing procedural 3D scenes visually without writing code, and exporting or syncing them into **Blender, Daz Studio, Poser, Unity**, or any **glTF / OpenUSD** tool.

---

## 1. Installation & First Launch

### Windows
1. **Install Rust (one time only):** If you don't have Rust installed yet, download and run the installer from [https://rustup.rs](https://rustup.rs) (just press Enter to accept the defaults).
2. **Run one-time setup:** Double-click **`setup.bat`** in the project folder.
   - This compiles the engine and plugins, creates the ready-to-use `dist/` folder, and packages the Blender add-on (`dist/digital_alchemy_blender_addon.zip`).
   - The first build takes about 1–3 minutes. You will see **"All set!"** when finished.
3. **Launch Digital Alchemy:** Double-click **`Launch-Digital-Alchemy.bat`**.
   - A small terminal window opens (keep it open while working) and your web browser automatically opens **`http://127.0.0.1:8765/`**.

### macOS & Linux
1. Install Rust from [https://rustup.rs](https://rustup.rs) if needed.
2. Open Terminal in the project folder and run:
   ```bash
   ./scripts/setup.sh
   ./scripts/launch.sh
   ```

---

## 2. Using Digital Alchemy (Visual Node Editor & 3D Preview)

Digital Alchemy gives you a three-panel visual workspace right in your browser—100% offline, with no cloud account or internet connection required after setup.

```text
┌─────────────────────────────────────────────────────────────────────────┐
│ Top Bar: [Example Picker] [Seed] [LOD] [Generate Preview] [Export ...]  │
├──────────────────┬─────────────────────────────┬────────────────────────┤
│ Left Sidebar     │ Center Canvas               │ Right Panel            │
│ • Plugin Palette │ • Draggable Node Cards      │ • Interactive 3D View  │
│ • Diagnostics    │ • Color-Coded Port Wires    │   (Orbit & Zoom)       │
│                  │ • Group Frames              │ • Parameter Inspector  │
└──────────────────┴─────────────────────────────┴────────────────────────┘
```

### Loading & Exploring an Example Scene
1. Pick **`hillside-cottage.dagraph.json`** (or **`downtown-skyscraper.dagraph.json`**) from the scene dropdown in the top bar.
2. Click **Generate** (blue button).
3. In the top-right **3D Viewport**:
   - **Left-click + drag** to orbit around the scene.
   - **Scroll wheel** to zoom in and out.
   - Click **Full Screen** in the top-right corner of the 3D viewport to expand the preview across the full window (click **Split View** or press `Esc` to return to the node editor). You can keep clicking **Generate** or changing seeds directly from the top bar while in full-screen preview.

### Tweaking Parameters & Seeds
- **Click any node** on the canvas (for example, `cottage_01` or `forest_01`) to show its controls in the **Inspector** on the bottom-right.
- Change **Seed** in the top bar to generate a completely new variation of the entire scene—entering the same Seed later always reproduces the exact same scene. Use the 3-way **Seed Mode** toggle right next to the seed input to choose what happens each time you click **Generate Preview**:
  - **Fixed (Lock):** Keeps the current seed unchanged while you fine-tune parameters.
  - **Increment (`+1`):** Advances the seed by `+1` on every Generate click to step sequentially through variations.
  - **Randomize (Die):** Picks a fresh random seed on every Generate click. *(Export buttons always keep your currently previewed seed.)*
- Change **LOD** (`0 = Hero`, `1 = Mid`, `2 = Low`) to preview faster while dialing in large landscapes, then switch back to `0 (Hero)` for your final export.
- **Fast Caching:** Notice the cache counter at the bottom of the 3D viewport! If you change the cottage's roof style or floor count, the eroded landscape is **reused instantly from cache** without recalculating erosion.

### Wiring & Navigating the Node Canvas
- **Pan the Canvas:** Left-click and drag anywhere on the empty canvas background.
- **Zoom the Canvas:** Scroll the mouse wheel (zooms toward your cursor; click **Reset View** in the bottom-left to recenter at 100%).
- **Add a Node:** Browse or search the collapsible folder hierarchy (`Architecture/Buildings`, `Architecture/Interiors`, `Environment/Landscape`, `Environment/Vegetation`, `Subgraphs`, `Testing/Fixtures`) in the **Nodes** sidebar on the left, then drag any card onto the canvas.
- **Select / Multi-Select Nodes:** Click a node to select it, **`Ctrl+click`** (`Cmd+click` on macOS) to toggle additional nodes, **`Shift+drag`** to box-select, or click empty canvas space (without dragging) to deselect all nodes.
- **Create & Edit Subgraphs (ComfyUI-Style):** Select one or more nodes and press **`Ctrl+G`** (or click **Convert to Subgraph** in the Inspector) to collapse them into a reusable Subgraph node with automatic boundary input/output ports. Double-click any Subgraph node (or click **↳ Edit**) to step inside using the top breadcrumb bar, drag wires to **`+ Expose Input`** / **`+ Expose Output`** to promote new ports, drag additional copies from the **`Subgraphs`** folder in the sidebar, or click **Unpack Subgraph** to expand it back into the parent graph.
- **Undo / Redo:** Press **`Ctrl+Z`** / **`Ctrl+Y`** (or use the toolbar buttons) to step cleanly through edits.
- **Move Nodes:** Drag a node's title bar anywhere on the canvas (when multiple nodes are selected, dragging any of them moves the entire group together).
- **Delete Selected Nodes:** Press the **`Delete`** key to remove all selected nodes and their connected wires.
- **Connect a Wire:** Drag directly from any port dot (either output → input or input → output) and drop onto a matching highlighted port (compatible ports glow and magnetically snap as you approach; click-then-click wiring is also supported):
  - **Green (`Heightfield`):** Terrain elevation & biome data (Landscape → Building or Plant).
  - **Orange (`Polygon2D`):** 2D footprints & exclusion zones (Building → Plant so trees never grow through walls).
  - **Teal (`Graph`):** Spatial vertex-and-edge graphs (subdivision edge networks, street topologies, adjacency).
  - **Purple (`FloorplanGraph`):** Interior rooms & doors (Building → Room).
  - **Cyan (`AssetCatalog`):** Your own native 3D prop library (Host App → Room).
  - **Blue (`SceneIR`):** Final 3D geometry & instances.
- **Remove a Wire:** Hover over any connecting wire (it highlights red) and click it.
- **Check Diagnostics:** If two ports are incompatible or a required input is missing, the **Diagnostics** box in the lower-left explains the issue in plain English.

### Exporting Your Scene or Saving a Preset
Open the **Export ▾** menu in the top-right corner of the toolbar:
- **glTF Binary (`.glb`)** — Best for quick previews, web viewers, Godot, and general PBR interchange.
- **Daz Studio (`.duf`)** — Native Daz Studio scene subset with centimeter scale, quad/SubD meshes, Iray PBR base channels, and native Daz instances.
- **OpenUSD (`.usda`)** — OpenUSD ASCII for Blender USD, Houdini, Unreal, and Maya (includes native `PointInstancer` and `UsdPreviewSurface`).
- **Wavefront OBJ (`.obj`)** — Universal Wavefront OBJ preserving quad/ngon topology and material groups.
- **Save Graph (`.dagraph.json`)** — Downloads your edited node graph so you can load it directly in Blender, Daz Studio, Poser, or Unity later!

---

## 3. Included Content Generators Reference

### Eroded Landscape (`com.da.landscape.erosion`)
Creates natural hills, ridges, valleys, and water planes.
- **Dimensions:** `Width (X)`, `Depth (Z)` (in meters), and `Grid Resolution` (e.g. `65` for fast iteration, `129`–`257` for fine detail).
- **Terrain Shape:** `Elevation Scale` sets peak height; `Mountain Ridge Blend` blends rolling hills (`0.0`) with sharp alpine ridges (`1.0`).
- **Erosion:** `Hydraulic Droplets` carves river valleys and gullies; `Thermal Slippage Passes` softens overly steep slopes.
- **Water & Biomes:** Toggle `Generate Water Plane` and adjust `Water Level`, `Snowline Elevation`, and `Cliff Slope Threshold`.

### Modular Building (`com.da.building.modular`)
Builds multi-story structures that automatically adapt to uneven hillsides.
- **Terrain Seating:** When connected to a Landscape's `heightfield` output, the building automatically builds a stone foundation skirt extending down into the slope so it never floats.
- **Structure:** `Width`, `Depth`, `Floor Count`, and `Floor Height` (in meters).
- **Roof:** Choose `gable`, `hip`, or `flat` (`Roof Pitch` automatically hides when `flat` is selected!).
- **Facade & Materials:** Adjust `Window Spacing` and customize material slot names (`Wall Material Slot`, `Roof Material Slot`).
- **Outputs:** Feeds `floorplan` into the Room generator and `exclusion_mask` into the Plant generator.

### Room & Interior (`com.da.room.interior`)
Furnishes rooms automatically—either standalone or wired to a Building's `floorplan`.
- **Layout:** Leave `Room Type Override` on `auto` to furnish living rooms, kitchens, bedrooms, and offices according to the building's floorplan, or override to a single room type.
- **Furniture & Clutter:** Adjust `Furniture Density` and `Tabletop Clutter`. Furniture automatically respects walls, avoids overlapping, and leaves doorway clearance open!
- **Using Your Own 3D Furniture:** When run inside Blender, Unity, Daz Studio, or Poser with an Asset Catalog configured, Room automatically places **your real assets** matching tags like `sofa`, `bed`, `table`, `chair`, or `desk`, and falls back to clean proxy shapes for anything missing.

### Botanical Plant & Forest (`com.da.plant.vegetation`)
A portable WebAssembly (`.wasm`) generator creating branching trees, shrubs, and entire forests.
- **Botany:** Choose `species` (`oak`, `pine`, `shrub`), `Maturity / Scale`, `Branching Depth` (`1–4`), and `Canopy Density`.
- **Scattering:** Set `Forest Instance Count`, `Minimum Spacing` (Poisson-disk blue noise prevents clumping), `Minimum Elevation` (keep trees out of lakes), and `Maximum Elevation` (treeline).
- **Exclusion Zones:** Connect one or more Building or Skyscraper `exclusion_mask` outputs so trees automatically clear around every lot!

### Skyscraper & Urban Plaza (`com.da.building.skyscraper`)
A portable WebAssembly (`.wasm`) generator that turns a city lot into a high-rise tower with multiple vertical profile changes and optional surrounding landscaping.
- **Lot & Building Footprint:** Accepts an optional upstream `lot_footprint` (`Polygon2D`) or creates a parametric lot (`Lot Width`, `Lot Depth`). Control how much of the lot the tower occupies with `Lot Coverage` (`0.35–0.95`), `Podium Floors` (`0–8`), `Lobby Floor Height`, and `Footprint Style` (`auto`, `lot_inset`, `rectangle`, `chamfered`, `l_shape`, `cruciform`).
- **Vertical Profile & Tier Transitions:** Set `Total Floors` (`8–120`), `Typical Floor Height`, `Profile Changes (Tiers)` (`2–6`), and `Setback / Morph Strength`. Leave `Profile Style` on `auto` to let the seed pick from all 6 distinct silhouette algorithms (or lock any style—each seed still varies tier heights, setbacks, shifts, footprints, and crowns):
  - `setback_art_deco` — Classic stepped wedding-cake setbacks with stone parapets.
  - `tapered_modern` — Smoothly tapering chamfered glass tiers.
  - `cantilever_shift` — Dramatic stacked horizontal block shifts & overhangs.
  - `bundled_tubes` — Clustered Willis-Tower-style tubes terminating at staggered heights.
  - `twisted_sculptural` — Progressively rotated slabs along the vertical axis (`Total Twist Angle`).
  - `mixed` — Deterministic combination of podium, setback, shift, and taper.
  - Set `Mechanical Band Interval` (`0` to disable) to insert recessed mechanical louver bands automatically between tiers.
- **Facade & Crown:** Pick `Facade System` (`auto`, `glass_curtain`, `art_deco_stone`, `diagrid_modern`, `brutalist_grid`) and `Crown Style` (`auto`, `flat_parapet`, `stepped_deco`, `sloped_glass`, `spire`, `helipad`) with modular instanced facade bays and street-level lobby canopy.
- **Optional Plaza & Terrace Landscaping:** Toggle `Enable Lot Landscaping` to add granite-curbed plaza paving, entry walkway clearance, an optional reflecting pool (`Include Reflecting Pool`), Poisson-scattered street trees (`Plaza Tree Density`), benches, pedestrian lamps, and `Setback Sky-Terrace Greenery` on exposed setback ledges.
- **Outputs:** Emits `scene`, `building_footprint` (`Polygon2D`), `exclusion_mask` (`Polygon2D`, covering the entire lot for downstream forests), and `floorplan` (`FloorplanGraph`, feeding lobby/ground-floor interiors into `com.da.room.interior`).

---

## 4. Non-Destructive Workflows & Custom Materials

Digital Alchemy is designed for real iterative art workflows:
- **Keep Your Custom Materials:** Every generated surface has a semantic material slot name (like `building_plaster_wall`, `building_roof_tile`, `terrain_grass`, `plant_pine_bark`). In Blender and Unity, if your scene already has a material with that exact name, Digital Alchemy **reuses your material** instead of overwriting it.
- **Keep Your Lights, Cameras & Figures:** All host bridges place generated objects inside a dedicated managed group/collection (`DA_<graph_id>`). Clicking **Generate** again only updates the generated content—your characters, cameras, lights, and hand-placed props stay untouched.

---

## 5. Frequently Asked Questions & Troubleshooting

| Question / Issue | Solution |
| :--- | :--- |
| **`setup.bat` says Rust was not found.** | Install Rust from [https://rustup.rs](https://rustup.rs), close any open terminals, and double-click `setup.bat` again. |
| **My browser didn't open automatically.** | While `Launch-Digital-Alchemy.bat` is running, open any browser and go to `http://127.0.0.1:8765/`. |
| **The Plant / Forest generator is missing.** | Re-run `setup.bat` (or `./scripts/setup.sh`) so `dist/plugins/plant.dapkg/plugin.wasm` is built and placed in `dist/plugins/`. |
| **Exported scenes look huge or tiny in another app.** | Each bridge converts units automatically (Blender/Unity = meters, Daz = centimeters, Poser = PNU). If importing a raw `.obj` manually, remember raw `.obj` is in **meters** (Y-Up). |
| **How do I get a different layout without changing my settings?** | Change the **Seed** number (e.g., from `1337` to `1338`) and click **Generate** again. |

---

Next: See the **[Host Application Guides](./host-guides.md)** for step-by-step instructions inside Blender, Daz Studio, Poser, and Unity.
