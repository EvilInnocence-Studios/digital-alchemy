# Digital Alchemy — Host Application Integration Guides

This guide provides step-by-step setup and workflow instructions for using **Digital Alchemy** inside **Blender**, **Daz Studio**, **Poser**, and **Unity Editor**.

> **Prerequisite:** Run **`setup.bat`** (Windows) or **`./scripts/setup.sh`** (macOS/Linux) once first so `dist/` and the packaged host plugins are ready.

---

## 1. Blender (3.6+ and 4.x)

The Blender bridge runs **in-process** (no server window required!), preserves **quads and Catmull-Clark SubD creases**, creates memory-efficient **linked mesh instances** for foliage and windows, and connects directly to your **Blender Asset Browser** objects.

### Installation
1. Open Blender and go to **Edit → Preferences → Add-ons**.
2. Click **Install...** (or in Blender 4.2+, click the top-right dropdown → **Install from Disk...**).
3. Select **`dist/digital_alchemy_blender_addon.zip`** and check the box to enable **Digital Alchemy**.

### Generating a Scene
1. Press **`N`** in the 3D Viewport to open the right sidebar and click the **Digital Alchemy** tab.
2. Click the folder icon next to **Graph File** and choose any graph in `examples/` (e.g., `examples/hillside-cottage.dagraph.json`).
3. Click **Load Graph Parameters** — sliders and options for that graph appear automatically.
4. Click **Generate Scene**.
   - Everything is organized neatly inside a collection named **`DA_<graph_id>`**.
   - Re-running **Generate Scene** updates meshes and instances in place without touching your cameras, lights, or other collections.

### Using Your Own Materials in Blender
1. Generate a scene once so default Principled BSDF materials (e.g., `building_plaster_wall`, `terrain_grass`) are created.
2. Edit those materials in the Shader Editor however you like (add PBR textures, bump maps, displacement).
3. Tweak parameters or change the Seed and click **Generate Scene** again — your custom materials stay assigned automatically!

### Placing Your Own Furniture via Blender Asset Browser
1. In your `.blend` file, select a furniture mesh object (e.g., a sofa or chair).
2. Right-click the object in the Outliner → **Mark as Asset**.
3. Open the Asset Browser sidebar and add tags matching the furniture type (for example: `furniture`, `sofa`, `living` — or `furniture`, `chair`, `dining`).
4. Run a graph containing a Room node (`hillside-cottage.dagraph.json`): the Room generator automatically scales/places linked instances of your real Blender Asset inside the generated rooms!

---

## 2. Daz Studio (4.10+)

The Daz Studio bridge uses lightweight **Daz Script** and generates **native `.duf` (DSON)** scene subsets in centimeters (`×100`), with quad/SubD geometry, Iray Uber PBR base channels, and native Daz **`instance`** nodes (so thousands of pine needles/leaves and windows stay light and fast in your scene).

### Setup & Workflow
1. *(Recommended for instant caching)* Double-click **`Launch-Digital-Alchemy.bat`** and leave the window open.
   - *(If you don't launch the server, the Daz script automatically runs `dist/da.exe` directly as a fallback!)*
2. In Daz Studio, open **`bridges/daz/DA_Studio.dsa`** (via **File → Merge**, **Window → Panes → Script IDE**, or by dragging the `.dsa` file into the viewport).
3. In the **Digital Alchemy — Daz Studio Bridge** dialog:
   - **Graph JSON:** Pick a graph (defaults to `examples/hillside-cottage.dagraph.json`).
   - **Seed / LOD:** Choose a seed and detail level.
   - **Daz Props Dir (optional):** Point to a folder of `.duf` furniture props in your Daz Content Library to populate rooms with real Daz prop references.
4. Click **Generate & Merge**.

### Non-Destructive Scene Updates & Iray Surfaces
- All generated content is grouped under a managed **`DA: <graph_id>`** root node.
- Re-running the script replaces only the nodes inside `DA: <graph_id>`, leaving your **Genesis figures, poses, lights, cameras, and render settings** untouched.
- Surface groups are named semantically (e.g., `building_stone_foundation`, `building_roof_tile`, `terrain_grass`), making it one click to apply any Daz Iray shader preset in the Surfaces pane.

---

## 3. Poser (12 / 13+)

The Poser bridge uses Python 3, converts canonical meters to exact **Poser Native Units (`1 PNU = 2.62128 m`)**, configures **SuperFly `PhysicalSurface`** shaders, and groups generated props cleanly for non-destructive re-generation.

### Installation
1. Copy the entire **`bridges/poser/`** folder into your Poser runtime scripts folder:
   ```text
   <Poser Runtime>/Runtime/Python/poserScripts/ScriptsMenu/DA/
   ```
2. Double-click **`Launch-Digital-Alchemy.bat`** (leave the window open so Poser can talk to the local server).
3. In Poser, open **Scripts → DA → DA_Generator**.

### Usage
- Pick your `*.dagraph.json` file, adjust the **Seed**, and optionally point **Poser Props Dir** at your `Runtime/Libraries/Props` folder.
- If your Poser preferences use a custom scale, you can adjust **Meters per PNU** right in the dialog (default `2.62128`).
- Click **OK** to import the scene under a managed `DA_<graph_id>` prop.

---

## 4. Unity Editor (2022.3+ / Unity 6)

The Unity bridge is a standard **Unity Package Manager (UPM)** package using native C# P/Invoke (no local server required!). It automatically flips Right-Handed coordinates and triangle winding to Unity's Left-Handed Y-Up system, creates multi-submesh `Mesh` assets, and reuses your project's URP/HDRP/Standard Materials.

### Installation
1. Make sure you ran **`setup.bat`** (Windows) or **`./scripts/setup.sh`** (macOS/Linux) so the native `da_ffi` binary is copied into `bridges/unity/Plugins/`.
2. In Unity, open **Window → Package Manager**.
3. Click **`+`** (top-left) → **Add package from disk...**
4. Select **`bridges/unity/package.json`**.

### Generating a Scene
1. In the Project window, right-click → **Create → Digital Alchemy → Graph Asset**.
2. Select the new asset in the Inspector:
   - Set **Graph Json Path** to your graph file (e.g., `examples/hillside-cottage.dagraph.json`).
   - Optionally add Prefab folder paths to **Asset Catalog Folders** (tag your prefabs using Unity's built-in Asset Labels like `furniture`, `sofa`, `chair`).
3. Click **Validate Graph** or **Generate Scene**.
   - Generated GameObjects appear under **`DA_<graph_id>`** with `DaProvenance` components so re-generating updates the hierarchy non-destructively.
   - If your Unity project already contains a Material asset matching a semantic slot name (e.g., `building_plaster_wall.mat`), Unity binds your existing material automatically!

---

## 5. Choosing an Export Format (Standalone Studio)

| Format | Best For | Quads / SubD | Native Instancing | Units |
| :--- | :--- | :--- | :--- | :--- |
| **`.glb` (glTF 2.0)** | Web previews, Godot, quick sharing, PBR viewers | Triangulated | Shared mesh nodes | Meters (Y-Up) |
| **`.duf` (Daz DSON)** | Daz Studio 4.x+ | **Yes** (quads + SubD) | **Yes** (`instance` nodes) | Centimeters (Y-Up) |
| **`.usda` (OpenUSD)** | Blender USD, Houdini, Unreal, Maya | **Yes** (quads + SubD + creases) | **Yes** (`PointInstancer`) | Meters (Y-Up) |
| **`.obj` (Wavefront)** | Poser, legacy 3D apps, universal mesh interchange | **Yes** (quads/ngons) | Expanded objects | Meters (Y-Up) |
