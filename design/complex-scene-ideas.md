# Digital Alchemy — Complex Procedural Scene Ideas & Stress Tests

This document collects ambitious, multi-domain procedural scene concepts designed to **push Digital Alchemy to its architectural limits** and expose edge cases across the DAG scheduler, WASM plugin sandbox, geometry algorithms, `SceneIR` exporters, host bridges, and Visual Node Editor.

Each scene deliberately combines multiple generators and utility nodes (`design/utility-nodes-plan.md`) to uncover subtle failure modes early—before real artists hit them in production.

---

## 1. The Vertical Cliffside Citadel (Terraced Coastal Town)

**Artistic Vision:** A dense Mediterranean or fantasy hilltop town clinging to a 50° eroded coastal cliff dropping into the sea—organized into distinct elevation and slope zones from a rocky waterfront harbor up through a mid-slope market quarter and narrow terraced cliff housing to a fortified radial summit acropolis, all linked by winding stone stairways, arched retaining walls, and terraced cypress gardens.

**Tag-Driven Zone Routing, Subdivision & Per-Zone Building Pools:**

`Site Finder` takes a pluggable **`SiteAlgorithm`** input (*Cliffside Elevation & Slope Zoner*), scans the heightfield, and emits a **single `sites[]` array** where each site `Polygon2D` carries semantic **`tags`** describing its zone (`"summit"`, `"cliff_terrace"`, `"market"`, `"harbor"`, `"outskirts"`). Downstream **`Tag Filter`** (`com.da.util.tag_filter`) nodes split that array by tag and route each subset into its own `Polygon Subdivider` (paired with a zone-specific `SubdivisionAlgorithm`) and its own weighted `Random Chooser` building pool:

| Cliffside Zone | Assigned `Site Finder` Tag(s) & Predicate | Subdivision Algorithm (`SubdivisionAlgorithm`) | Zone `Random Chooser` Candidate Pool & Weights |
| :--- | :--- | :--- | :--- |
| **1. Summit Acropolis** | `["summit", "flat"]` — highest elevation plateau, low slope (`< 15°`), large crest area | **Radial / Civic Hub** (`com.da.algo.subdivide.radial`) around a central citadel plaza | Fortified Keep / Citadel Hall (`40%`), Bell / Watchtower (`25%`), Domed Chapel / Observatory (`20%`), Formal Courtyard Garden (`15%`) |
| **2. Steep Cliff Terraces** | `["cliff_terrace", "steep"]` — mid-to-upper elevation, steep curved slopes (`25°–50°`) | **Skeleton / Offset-Ring** (`com.da.algo.subdivide.skeleton`) so narrow stepped lots hug contour lines | Tall Narrow Terraced Townhouse (`55%`), Bridge / Archway House (`20%`), Cypress Pocket Garden & Cistern (`15%`), Cliff-Edge Watchtower (`10%`) |
| **3. Market Quarter** | `["market", "mid_slope"]` — mid-elevation shelf, moderate slope (`10°–25°`) | **Street-Frontage / Perimeter Block** (`com.da.algo.subdivide.perimeter`, `emit_courtyard = true`) | Merchant Shopfront House (`45%`), Guildhall / Tavern (`25%`), Open Market Stalls (`20%`), Fountain & Shade Trees (`10%`) |
| **4. Waterfront Harbor** | `["harbor", "coastal"]` — lowest elevation band adjacent to `water_level` | **Grid / Ortho** (`com.da.algo.subdivide.grid`) aligned parallel to the shoreline quay | Stone Harbor Warehouse (`40%`), Boathouse / Slipway (`30%`), Customs Tower / Lighthouse (`15%`), Crate Yard & Pier Props (`15%`) |
| **5. Rocky Outskirts** | `["outskirts", "rocky"]` — irregular peripheral ledges outside the main wall | **Voronoi / Organic Cells** (`com.da.algo.subdivide.voronoi`) | Terraced Olive / Cypress Grove (`55%`), Stone Farmhouse (`30%`), Windmill / Wayside Shrine (`15%`) |

**Composed Graph Architecture:**
```mermaid
flowchart LR
  L["Eroded Landscape (257x257, coastal cliff)"] -->|heightfield| SF["Site Finder"]
  SA["SiteAlgo: Cliffside Elevation & Slope Zoner"] -->|algorithm| SF
  L -->|heightfield| TF["Terrain Flatten (terraced pads)"]

  SF -->|"sites[] (tagged)"| F1["Tag Filter: summit"]
  SF -->|"sites[] (tagged)"| F2["Tag Filter: cliff_terrace"]
  SF -->|"sites[] (tagged)"| F3["Tag Filter: market"]
  SF -->|"sites[] (tagged)"| F4["Tag Filter: harbor"]
  SF -->|"sites[] (tagged)"| F5["Tag Filter: outskirts"]

  F1 -->|matched| PS1["Polygon Subdivider (Summit)"]
  A1["SubAlgo: Radial Hub"] -->|algorithm| PS1
  PS1 -->|lots| CH1["Random Chooser (Citadel Pool)"]

  F2 -->|matched| PS2["Polygon Subdivider (Cliff Terraces)"]
  A2["SubAlgo: Skeleton Ring"] -->|algorithm| PS2
  PS2 -->|lots| CH2["Random Chooser (Terrace Pool)"]

  F3 -->|matched| PS3["Polygon Subdivider (Market)"]
  A3["SubAlgo: Perimeter Block"] -->|algorithm| PS3
  PS3 -->|lots| CH3["Random Chooser (Market Pool)"]

  F4 -->|matched| PS4["Polygon Subdivider (Harbor)"]
  A4["SubAlgo: Grid Ortho"] -->|algorithm| PS4
  PS4 -->|lots| CH4["Random Chooser (Harbor Pool)"]

  F5 -->|matched| PS5["Polygon Subdivider (Outskirts)"]
  A5["SubAlgo: Voronoi Cells"] -->|algorithm| PS5
  PS5 -->|lots| CH5["Random Chooser (Outskirts Pool)"]

  PS1 & PS2 & PS3 & PS4 & PS5 -->|edge_graph| GM["Graph Merge & Stitch"]
  GM -->|edge_graph| ST["Stairway, Ramp & Retaining Wall Gen"]
  TF -->|heightfield| CH1 & CH2 & CH3 & CH4 & CH5 & ST
  CH1 & CH2 & CH3 & CH4 & CH5 -->|floorplan| RM["Room & Interior"]
  CH1 & CH2 & CH3 & CH4 & CH5 -->|exclusion_mask| PL["Botanical Shrubs & Cypress"]
```

**Limits & Edge Cases Tested:**
- **Universal object tagging & polymorphic `Tag Filter` routing:** Attaching `tags` to every `Polygon2D` emitted by `Site Finder` (per its input `SiteAlgorithm`) and filtering/routing arrays cleanly without custom per-zone ports—plus handling empty `matched[]` arrays gracefully when a seed produces no valid harbor or summit sites.
- **Per-lot vs. per-site `Random Chooser` evaluation:** When a `Polygon Subdivider` emits `N` child lots, each zone's `Random Chooser` must evaluate **independently per lot** (keyed by `(node_seed, lot_index)`) and pass each lot's individual `Polygon2D` footprint into the chosen building generator—never picking a single building once and cloning it across the whole zone.
- **Footprint-aware candidate filtering:** A zone's `Random Chooser` must handle size/aspect-ratio mismatches gracefully (e.g., skipping a wide Guildhall or Keep on a narrow 4m cliff sliver and re-weighting toward a narrow Townhouse or Cypress Garden).
- **Multi-zone `edge_graph` stitching:** Merging four separate `Polygon Subdivider` `edge_graph` outputs (`Graph`) across elevation tiers and synthesizing connector stairways/ramps across zone boundaries.
- **Extreme slope seating:** Retaining skirts 15–30m tall on steep slopes without floating corners or inverted normals.
- **Overlapping terrain grade pads:** Adjacent `Terrain Flatten` footprints at different elevations fighting over shared falloff zones (requires deterministic priority or terrace step-blending).
- **3D edge-graph elevation jumps:** `edge_graph` (`Graph`) vertices projected onto steep terrain where neighboring vertices differ in height by 6m+ (detecting when an edge becomes a staircase vs. a ramped lane vs. a sheer cliff wall).
- **Concave & narrow curved lots:** Ear-clipping triangulation and miter-clamped offsets on crescent-shaped coastal strips.

---

## 2. Multi-District Downtown Metropolis (Skyline Scale Test)

**Artistic Vision:** A 500m × 500m downtown core with avenues, cross-streets, varied city blocks, 15–30 skyscrapers of mixed architectural eras, mid-rise infill buildings, streetlights, a central park, and street-level plazas.

**Composed Graph Architecture:**
- **Stage 1 (Macro Grid):** `Polygon Primitive` (500m × 500m) → `Polygon Subdivider` (`Grid` algorithm, `edge_gap = 18m` avenues) → emits district blocks + avenue `edge_graph`.
- **Stage 2 (Block Subdivision):** Each block feeds a second `Polygon Subdivider` driven by a `Random Chooser` picking between `Recursive BSP`, `Perimeter Block`, and `Grid` → emits individual tower lots + local street `edge_graph`.
- **Stage 3 (Architecture & Streetscape):** `Random Chooser` routes lots to `Skyscraper` (varied heights/styles), `Modular Building`, or Central Park (`Scatter Points` + `Botanical Plant`); `edge_graph` drives asphalt roads, sidewalks, crosswalks, and `Scatter Along Curve` streetlights.

**Limits & Edge Cases Tested:**
- **Massive instancing scale:** 30,000–100,000+ instanced facade bays, windows, lamps, and trees inside `InstanceBatch` across `.glb`, `.usda` (`PointInstancer`), `.duf` (`DzInstanceNode`), Blender linked Mesh data-blocks, and the offline WebGL2 previewer.
- **WASM sandbox fuel & memory ceilings:** Running 20+ parallel WASM `da-gen-skyscraper` instances via Rayon without tripping `DEFAULT_FUEL_BUDGET` or excessive linear-memory allocations.
- **Partial L1/L2 cache invalidation:** Editing one tower's `crown_style` in a 35-node DAG must hit cache on the other 34 nodes in milliseconds.
- **LOD scaling:** Comparing `LOD 0` (hero close-up) vs. `LOD 2` (lightweight city-block skyline proxy) for memory and frame-rate targets.
- **Visual Node Editor usability:** Navigating, grouping, panning, zooming, and wiring a 30+ node graph cleanly without wire spaghetti.

---

## 3. Multi-Level Flooded Cyberpunk Canal Megacity

**Artistic Vision:** A rain-soaked neon metropolis built over deep flooded canals, featuring cantilevered and twisted megastructures, elevated transit skybridges linking buildings at Floors 15 and 30, canal-level docks, hanging cables, and glowing signage.

**Composed Graph Architecture:**
- `Terrain Carver` carves intersecting canal trenches below `water_level` → `Polygon Subdivider` (`Voronoi` + `Grid`) creates canal islands.
- `Skyscraper` (`cantilever_shift` / `twisted_sculptural`) nodes emit upper-floor connection `SocketDef`s and `building_footprint` masks.
- A **Skybridge Connector** builds elevated trusses between pairs of nearby `SocketDef`s across canal gaps.
- `Material Palette Remap` applies a unified dark-wet-concrete + emissive-neon look across all merged buildings, docks, and bridges.

**Limits & Edge Cases Tested:**
- **True 3D vertical stacking (breaking 2D-only assumptions):** A single `(x, z)` coordinate simultaneously holds canal water (`y = 0m`), a pedestrian dock (`y = 2m`), an elevated monorail/skybridge (`y = 48m`), and a cantilevered tower overhang (`y = 110m`). Tests whether 2D `exclusion_mask` polygons are overly aggressive when props should exist *under* overhangs or *on* bridges.
- **Cross-node `SocketDef` snapping:** Matching semantic sockets emitted by independent generator nodes in world space.
- **Emissive & translucent PBR materials:** Ensuring glowing signage and reflective wet glass/water translate consistently across glTF, OpenUSD `UsdPreviewSurface`, Daz Iray `.duf`, and Blender Principled BSDF.

---

## 4. Overgrown Post-Apocalyptic Ruined Skyline

**Artistic Vision:** A reclaimed downtown block where nature has taken over—cracked asphalt, a flooded sinkhole in the main intersection, weathered skyscrapers, and dense trees, shrubs, and vines growing **out of** shattered plazas, setback sky-terraces, and broken rooftops.

**Composed Graph Architecture:**
- Standard downtown skyscraper block + street `edge_graph` → `Terrain Carver` punches a flooded crater into the central intersection.
- `Material Palette Remap` shifts all architectural slots to cracked concrete, oxidized steel, and dark broken glass.
- **Inverted Exclusion / Surface Scatter:** Instead of *avoiding* building footprints, a vegetation scatter node targets **elevated horizontal mesh surfaces** (setback ledges, roofs, plaza cracks) and emits dense oak/shrub/vine instances.

**Limits & Edge Cases Tested:**
- **Mesh-surface scattering (beyond `Heightfield`):** Scattering points onto arbitrary upward-facing `SceneIR` mesh faces (rooftops, ledges, rubble) rather than only a 2D heightfield.
- **Inverted & boolean polygon masks:** Combining `Polygon2D` unions/differences (inside plaza AND outside standing walls AND inside rooftop ledges).
- **Non-destructive host material override:** Verifying artists can swap procedural "ruined concrete" slots in Blender/Unity with bespoke shader graphs and re-seed the entire ruined city without losing material assignments.

---

## 5. Walled Medieval Market Town & Patchwork Farmland

**Artistic Vision:** An organic medieval settlement nestled in a river bend—a radial central market square surrounded by tight timber-framed perimeter blocks, enclosed by a fortified stone curtain wall with corner watchtowers, ringed by irregular Voronoi farmland bordered by stone walls and hedgerows, and framed by dense ancient forest.

**Composed Graph Architecture:**
- `Eroded Landscape` + `Terrain Carver` (meandering river) → outer region split into **Town Core** and **Farmland Ring**.
- **Town Core:** `Polygon Subdivider` (`Radial` hub plaza + `Perimeter Block`) → `Polygon Buffer` generates the defensive wall perimeter `edge_graph` (with watchtowers placed at high-angle vertices via `Graph` analysis!) while interior `edge_graph` edges become cobblestone lanes.
- **Farmland Ring:** `Polygon Subdivider` (`Voronoi` with Lloyd relaxation) → crop field ground meshes + `edge_graph` stone walls & hedgerows.
- **Wilderness:** `Botanical Plant & Forest` excludes river, town, and farmland polygons simultaneously (`PortCardinality::Many`).

**Limits & Edge Cases Tested:**
- **3-level nested subdivision:** Region → Town/Farm zones → Individual building lots, all deterministically linked.
- **Rich `Graph` (`edge_graph`) semantics:** Distinguishing perimeter vs. interior edges, computing vertex degree/valence (gatehouses where road edges intersect the curtain wall; watchtowers at exterior wall corners), and avoiding overlapping wall corners at acute angles.
- **Sliver & acute-angle polygon stability:** Voronoi clipping against curved river boundaries routinely creates sharp 10°–20° triangles and tiny slivers—an ideal torture test for `inset_polygon_2d`, ear-clipping triangulation, and building footprint fitting.

---

## 6. Alpine Ski Resort & Switchback Mountain Highway

**Artistic Vision:** A sweeping high-altitude mountain valley with a snow-capped peak, winding switchback highway with trestle bridges over eroded gullies, ski runs cut through alpine pine forests, a cable-car gondola rising to a summit station, and a timber chalet village with furnished interiors.

**Composed Graph Architecture:**
- High-resolution `Eroded Landscape` (`257×257`, heavy hydraulic erosion + snowline/cliff masks).
- Slope-constrained `CurveSet` / `Graph` highway carved with `Terrain Carver` (emitting bridge spans where terrain drops sharply below grade) + gondola `CurveSet` with `Scatter Along Curve` pylons.
- `Site Finder` locates flat valley-floor pads → `Terrain Flatten` → `Modular Building` chalets → `Room & Interior` wired to a host `AssetCatalog` filtered by `"rustic"` tags.
- `Botanical Plant & Forest` (`pine`) respects elevation treeline, cliff slope masks, chalet `exclusion_mask`s, AND `Curve-to-Ribbon` ski-run clearings.

**Limits & Edge Cases Tested:**
- **Large `Heightfield` throughput:** 257×257+ grid erosion speed, memory footprint, L2 `.dacache` serialization size, and quad mesh transfer over C FFI (`DaSliceView`).
- **Simultaneous indoor + outdoor composition with host `AssetCatalog`:** Mixing massive landscape/forest geometry with fine centimeter-scale interior furniture and host-native assets in one unified graph.
- **Multi-host coordinate & unit fidelity:** Verifying that a 500m alpine valley containing 0.4m coffee mugs exports cleanly to Blender (Z-Up m), Unity (LH Y-Up m), Daz Studio (RH Y-Up cm), and Poser (PNU) with zero precision loss or flipped winding.

---

## 7. Interior-First Procedural Museum / Mega-Dungeon

**Artistic Vision:** A sprawling multi-wing grand museum or subterranean fortress generated **from the inside out**: a topological connectivity graph defines grand rotundas, vaulted galleries, looping corridors, secret wings, multi-story balconies, and central courtyards—automatically furnished by themed `AssetCatalog` filters and wrapped in a matching exterior architectural shell.

**Composed Graph Architecture:**
- **Topology Generator** emits a `Graph` (vertices = rooms with size/theme/floor tags; edges = doorways, archways, staircases, bridges—including cycles/loops!).
- **Graph-to-Floorplan Converter** packs non-overlapping room polygons, carves portal openings along shared edges, and outputs a rich multi-floor `FloorplanGraph` + exterior shell `Polygon2D`.
- Multiple `Room & Interior` nodes receive themed subsets of the host `AssetCatalog` via `Asset Catalog Filter` (`"gallery"`, `"library"`, `"courtyard"`, `"vault"`).

**Limits & Edge Cases Tested:**
- **Complex & cyclic `Graph` → `FloorplanGraph` conversion:** Handling loops, multi-floor stair connections, and non-rectangular (L-shaped, octagonal, circular) room footprints.
- **Interior/exterior synchronization:** Ensuring exterior windows and doors align accurately with interior `PortalDef` openings without z-fighting or blocked hallways.
- **Dense `AssetCatalog` constraint solving:** Furnishing 25+ connected rooms without overlapping props, blocked portals, or fallback-proxy mismatches.

---

## 8. Archipelago Harbor & Container Port

**Artistic Vision:** A 2km volcanic archipelago of 5–6 islands connected by suspension bridges, featuring a working container terminal on the main harbor (stacked shipping containers with varied colors, rail-mounted gantry cranes, concrete piers), a coastal village on a secondary island, and a rocky lighthouse islet.

**Composed Graph Architecture:**
- `Eroded Landscape` (`water_level` tuned to produce disconnected islands) → **Contour Extractor** emits a multi-polygon archipelago (`Polygon2D[]`).
- **Port Island:** `Polygon Subdivider` (`Grid` container yards + `Skeleton` quay apron) → `Instance on Points` stacks 5,000+ shipping containers using `per_instance_tint` color variation; gantry cranes ride parallel rail `CurveSet`s.
- **Inter-Island Network:** `Graph` connecting island harbors generates suspension bridges spanning open water channels.
- **Secondary Islands:** `Random Chooser` assigns coastal cottages, lighthouses, and windswept pines.

**Limits & Edge Cases Tested:**
- **Disconnected multi-island topology:** Handling multiple disjoint `Polygon2D` components and routing bridges across water gaps.
- **`per_instance_tint` parity across all hosts & exporters:** Verifying per-instance color variation on thousands of stacked containers in `.glb`, `.usda`, `.duf`, Blender, Unity, and WebGL2.
- **Large dynamic scale range (2km world + 0.1m details):** Stress-testing floating-point precision, camera near/far clip planes in the 3D previewer, and spatial culling/bounds computation (`Aabb3`).

---

## Stress-Test Coverage Matrix

| Scene | Core Limits & Edge Cases Targeted | Key Missing / Upcoming Capabilities Exposed |
| :--- | :--- | :--- |
| **1. Cliffside Citadel** | Universal object `tags`, polymorphic `Tag Filter` routing, algorithm-driven site tagging, per-lot weighted `Random Chooser` + size filtering, steep slopes, stitched vertical `edge_graph` steps | Universal `tags` attribute, `Tag Filter`, pluggable `SiteAlgorithm` on `Site Finder`, per-element `Random Chooser` dispatch, `Graph` merge/stitch, `Terrain Flatten` priority blending |
| **2. Downtown Metropolis** | 50k–100k instances, WASM fuel/memory, partial L1/L2 cache hits, 30+ node editor UX | Chained `Polygon Subdivider`, `Random Chooser` lazy eval, WebGL2 GPU instancing (`drawElementsInstanced`) |
| **3. Cyberpunk Canal City** | 3D vertical stacking at same `(x, z)`, overhangs, cross-node `SocketDef` bridges, emissive PBR | 3D volume/layer-aware exclusion, `SocketDef` connector node, `Material Palette Remap` |
| **4. Ruined Overgrown Skyline** | Mesh-surface scattering, inverted/boolean masks, non-destructive material overrides | `Polygon2D` boolean ops, upward-face `SceneIR` surface scatterer |
| **5. Medieval Walled Town** | 3-level nested subdivision, `Graph` vertex valence/corners, acute Voronoi slivers | `Voronoi` & `Radial` algorithms, `Polygon Buffer` `edge_graph`, sliver-proof polygon cleanup |
| **6. Alpine Ski Resort** | 257×257 `Heightfield` perf/cache, indoor+outdoor `AssetCatalog`, multi-host unit precision | `Terrain Carver`, `Curve-to-Ribbon`, `Scatter Along Curve`, `Asset Catalog Filter` |
| **7. Mega-Dungeon / Museum** | Cyclic/multi-floor `Graph` → `FloorplanGraph`, non-rect rooms, portal/wall alignment | General `Graph` → `FloorplanGraph` layout solver, polygonal room interiors |
| **8. Archipelago Port** | Disjoint multi-island contours, `per_instance_tint` at 5k+ scale, 2km world bounds | Heightfield shoreline contour extractor, `Instance on Points` with stacking & tinting |
