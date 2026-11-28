# Digital Alchemy — Utility & Composition Nodes Plan

This document captures the design and roadmap for **utility nodes** (`com.da.util.*`) that let artists compose independent procedural generators (Landscapes, Modular Buildings, Skyscrapers, Rooms, Plants/Forests, and third-party WASM plugins) into cohesive environments, villages, and city districts.

All utility nodes operate on Digital Alchemy's typed port system (`SceneIR`, `Heightfield`, `Polygon2D`, `CurveSet`, `PointCloud`, `Graph`, `FloorplanGraph`, `AssetCatalog`, plus pluggable strategy ports such as `SubdivisionAlgorithm` and `SiteAlgorithm`), remain 100% deterministic under `SeedStream`, and work identically across the Visual Node Editor, CLI, and all host bridges.

### Core Data Model Addition: Universal Optional `tags` Attribute

Every data object flowing through Digital Alchemy ports (`SceneIR`, `Heightfield`, `Polygon2D`, `CurveSet`, `PointCloud`, `Graph`, `FloorplanGraph`, `AssetCatalog`, and `Custom` payloads—as well as elements inside arrays/collections) carries an optional **`tags: Vec<String>`** attribute (omitted when empty during serialization). Upstream generators and algorithm nodes can attach semantic labels (such as `"summit"`, `"harbor"`, `"interior_edge"`, `"courtyard"`, or `"hero_lot"`) without inventing bespoke port types, and generic tagging nodes (**`Tagger`**, **`Tag Extractor`**, and **`Tag Filter`**) can attach, inspect, propagate, and route tags uniformly across **any** object type.

---

## 1. Flow Control, Tagging & Variation

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Tagger** | `com.da.util.tagger` | `item` (`Any` \| `Any[]`), `tags_in` (`TagList`, opt) → `item` (`T` \| `T[]`) | Attaches specified tags (from parameter list and/or an upstream `TagList` wire) onto any object or array of objects, with `mode` (`append` \| `replace` \| `remove`) and automatic deduplication. Ideal for labeling manual `Polygon Primitive` shapes, custom `SceneIR` prefabs, or propagating zone tags onto downstream outputs. |
| **Tag Extractor** | `com.da.util.tag_extractor` | `item` (`Any`) → `tags` (`TagList`) | Reads and outputs the list of `tags` (`String[]`) from any input object so they can be forwarded into a downstream `Tagger`, `Tag Filter`, or `AssetCatalog` query. |
| **Tag Filter** | `com.da.util.tag_filter` | `items[]` (`Any[]`) → `matched[]` (`T[]`), `unmatched[]` (`T[]`) | Polymorphic filter over an array of **any** object type by static parameter tags (`include_tags`, `exclude_tags`, `match_mode`: `any` \| `all`), outputting both `matched` and `unmatched` streams so artists can fan out in parallel or cascade filters cleanly. |
| **Select by Tag** | `com.da.util.select_by_tag` | `items[]` (`Any[]`), `tags` (`TagList`) → `selected` (`T` \| `T[]`), `unmatched[]` (`T[]`) | Dynamic tag-driven selector taking an array of any object type plus an input `TagList` wire (e.g., from `Tag Extractor`). Supports two independent modes: **`tag_match`** (`any` \| `all` — object contains at least one vs. every input tag) and **`select_mode`** (`any` \| `all` — pick a single deterministic seeded match vs. return all matching objects). Ideal for matching a site's extracted tags against a pool of tagged building or prop presets. |
| **Random Chooser** | `com.da.util.chooser` | `options[]` (multi-in) → `selected` | Picks one branch deterministically from the seed with optional per-option weights. Ideal for choosing between different building styles, tower archetypes, or terrain presets. |
| **Index Switch** | `com.da.util.switch` | `options[]` (multi-in) → `selected` | Deterministic integer or exposed enum selector for A/B comparisons or exposing a single high-level "District Style" dropdown at the graph level. |
| **Probability Gate** | `com.da.util.chance` | `in` (`SceneIR` / `Polygon2D`) → `out` | Passes geometry or a footprint through with probability `p` (`0.0–1.0`), otherwise emits an empty scene/mask (e.g., 35% chance a courtyard gets a fountain or gazebo). |
| **Variant Pool** | `com.da.util.variant_pool` | `source` → `variants[]` | Evaluates an upstream generator `N` times with deterministic seed offsets to build a pool of unique variations (e.g., 5 cottages or 4 trees) for downstream instancing. |

> **Core Scheduler Enhancement (Lazy Evaluation):** Updating `da-core`'s DAG scheduler so `chooser` and `switch` nodes only evaluate their *selected* upstream branch avoids wasted computation on unselected subgraphs (such as unselected eroded terrains or high-rise towers).

---

## 2. 2D Lots, Parcels & Masks (`Polygon2D`)

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Polygon Subdivider** | `com.da.util.polygon_subdivide` | `polygon` (`Polygon2D`), `algorithm` (`SubdivisionAlgorithm`, opt), `exclusion_mask[]` (`Polygon2D`, opt) → `lots[]` / `lot_0..N` (`Polygon2D`), `edge_graph` (`Graph`), `edge_mask` (`Polygon2D`), `centers` (`PointCloud`) | Generalized 2D space-partitioning engine for city blocks, farmland, parks, plazas, or floorplates. Applies whatever `SubdivisionAlgorithm` node is wired in (defaulting to Recursive OBB/BSP if unconnected), enforces shared `outer_margin`, `edge_gap`, and `min_area` cleanup, and emits child polygons, a topological `edge_graph` (`Graph` with perimeter vs. interior edge tags), an `edge_mask` corridor polygon, and oriented parcel centers. |
| **Polygon Primitive** | `com.da.util.polygon_shape` | *(params)* → `polygon` (`Polygon2D`) | Generates parametric 2D footprints (rotated rectangle, trapezoid, L-shape, hexagon, or organic clearing) to drive Skyscraper lots or manual forest clearings. |
| **Polygon Buffer / Offset** | `com.da.util.polygon_offset` | `polygon` (`Polygon2D`) → `polygon` (`Polygon2D`), `edge_graph` (`Graph`) | Expands or insets a 2D polygon by a distance in meters (e.g., add a 6m lawn buffer around an `exclusion_mask`, or inset a block for sidewalks) and emits its perimeter `edge_graph` (`Graph`) for curbs, fences, hedges, or boundary lighting. |
| **Site Finder** | `com.da.util.find_buildable_sites` | `terrain` (`Heightfield`), `algorithm` (`SiteAlgorithm`, opt), `exclusion_mask[]` → `sites[]` (`Polygon2D[]`), `anchors` (`PointCloud`) | Scans a terrain for buildable regions according to its input `SiteAlgorithm` (e.g., Elevation & Slope Zoner, Coastal Proximity Zoner, Biome Zoner), attaches zone/terrain `tags` to every emitted site `Polygon2D`, and outputs a single tagged `sites[]` array that downstream **`Tag Filter`** nodes route to specialized subdividers and generators. |
| **Bounds-to-Mask** | `com.da.util.scene_to_mask` | `scene` (`SceneIR`) → `mask` (`Polygon2D`) | Extracts the 2D XZ bounding footprint of *any* `SceneIR`, enabling third-party plugins that don't emit an `exclusion_mask` to clear trees and props automatically. |

### 2.1 Pluggable Subdivision Algorithm Nodes (`SubdivisionAlgorithm`)

Separating the **subdivision executor** (`com.da.util.polygon_subdivide`) from **algorithm strategy nodes** (`com.da.algo.subdivide.*`) lets artists swap partitioning strategies with a single wire, feed multiple algorithms into a **Random Chooser** (`com.da.util.chooser`) or **Index Switch** so each seed changes the entire parcel geometry, or chain two Subdividers with different algorithms (e.g., *Voronoi* districts → *Street-Frontage* blocks → *Skyscraper* lots).

| Algorithm Node | Proposed ID | Output Port | Key Parameters | Best For |
| :--- | :--- | :--- | :--- | :--- |
| **Grid / Ortho Subdivision** | `com.da.algo.subdivide.grid` | `algorithm` (`SubdivisionAlgorithm`) | `mode` (`count` \| `target_size`), `rows`, `cols`, `target_width`, `target_depth`, `jitter` (`0–0.4`), `merge_chance` (`0–0.5`) | Manhattan city blocks, suburban tracts, uniform agricultural plots, modular plazas. |
| **Recursive OBB / BSP Split** | `com.da.algo.subdivide.bsp` | `algorithm` (`SubdivisionAlgorithm`) | `min_width`, `min_area`, `max_depth`, `split_ratio_min`..`max` (e.g. `0.32–0.68`), `prefer_longest_axis`, `angle_jitter_deg` | Varied downtown commercial blocks, mixed-size high-rise lots, realistic parcel diversity. |
| **Street-Frontage / Perimeter Block** | `com.da.algo.subdivide.perimeter` | `algorithm` (`SubdivisionAlgorithm`) | `lot_width_min`..`max`, `lot_depth`, `corner_merge`, `emit_courtyard` (`bool`), `courtyard_inset` | European perimeter blocks, courtyard apartments, historic town squares (inner courtyard emitted cleanly for parks/plazas). |
| **Voronoi / Organic Cells** | `com.da.algo.subdivide.voronoi` | `algorithm` (`SubdivisionAlgorithm`) | `cell_count`, `distribution` (`poisson` \| `random` \| `clustered`), `lloyd_relaxation` (`0–5`), `boundary_clip` | Medieval villages, organic farmland fields, natural park clearings, fantasy districts. |
| **Skeleton / Offset-Ring** | `com.da.algo.subdivide.skeleton` | `algorithm` (`SubdivisionAlgorithm`) | `ring_depth`, `ring_count`, `subdivide_rings_by_width`, `keep_core` (`bool`) | Irregular coastal, riverfront, and hilltop contours where parcels should hug curved outer boundaries. |
| **Radial / Civic Hub** | `com.da.algo.subdivide.radial` | `algorithm` (`SubdivisionAlgorithm`) | `spokes` (`3–16`), `rings` (`1–4`), `hub_radius`, `angle_offset_deg`, `emit_hub_plaza` (`bool`) | Star cities, civic roundabouts, radial parks, amphitheater and campus layouts. |

#### Compositional Patterns Unlocked
- **Seed-Randomized District Layouts:** Wire `Grid`, `Recursive BSP`, `Perimeter Block`, and `Voronoi` into `Random Chooser` → `Polygon Subdivider.algorithm` so every seed generates a structurally different urban layout.
- **Multi-Scale Chaining:** Feed a large parcel into `Polygon Subdivider` (with **Voronoi** or **Radial** algorithm) to create districts, then feed each child district into a second `Polygon Subdivider` (with **Street-Frontage** or **Recursive BSP**) to carve buildable Skyscraper and Cottage lots.
- **Shared Geometry Hygiene:** Because `outer_margin`, `edge_gap`, `exclusion_mask` pruning, CCW normalization, `edge_graph` extraction, and sliver filtering live in `Polygon Subdivider`, every algorithm node stays focused purely on partitioning math—and future third-party WASM plugins can provide new `SubdivisionAlgorithm` strategies without reimplementing polygon cleanup.
- **Graph-Driven Roads, Fences & Utilities:** Wiring `Polygon Subdivider.edge_graph` (`Graph`) into downstream road, fence, hedgerow, lighting, or pipe/cable generators turns every subdivision edge directly into connected 3D infrastructure without redundant geometry reconstruction.

---

## 3. Terrain Modifiers (`Heightfield`)

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Terrain Flatten / Grade Pad** | `com.da.util.terrain_flatten` | `terrain` (`Heightfield`), `footprints[]` (`Polygon2D`) → `heightfield` (`Heightfield`), `scene` (`SceneIR`) | Smoothly grades flat building pads or urban plazas into sloped hillsides using a configurable falloff blend radius so architecture seats organically into terrain. |
| **Path / River Carver** | `com.da.util.terrain_carve` | `terrain` (`Heightfield`), `curves` (`CurveSet`) → `heightfield` (`Heightfield`), `exclusion_mask` (`Polygon2D`) | Carves a smooth road cut, embankment, or riverbed along a `CurveSet` while emitting an exclusion corridor so trees and buildings never overlap roads or rivers. |
| **Heightfield Blend** | `com.da.util.heightfield_blend` | `a` (`Heightfield`), `b` (`Heightfield`), `mask` (`Polygon2D`, opt) → `heightfield` (`Heightfield`) | Combines two heightfields (`add`, `max`, `min`, `lerp`, or polygon-masked blend) to merge coastal plains with alpine backdrops. |

---

## 4. Curves, Roads & Linear Layouts (`CurveSet`)

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Road / Path Network** | `com.da.util.road_network` | `terrain` (`Heightfield`, opt) → `curves` (`CurveSet`), `scene` (`SceneIR`), `exclusion_mask` (`Polygon2D`), `blocks[]` (`Polygon2D`) | Generates street grids, country lanes, or terrain-following switchbacks, producing road geometry, tree exclusion masks, and adjacent city blocks. |
| **Curve-to-Ribbon** | `com.da.util.curve_to_polygon` | `curves` (`CurveSet`) → `polygon` (`Polygon2D`) | Converts any curve network plus a width parameter into a 2D corridor polygon for exclusion zones, linear plazas, or terrain grading. |
| **Scatter Along Curve** | `com.da.util.scatter_along_curve` | `curves` (`CurveSet`), `terrain` (`Heightfield`, opt) → `points` (`PointCloud`) | Emits tangent-aligned points at fixed or jittered intervals along paths (for street lamps, avenue trees, fence posts, power poles, or roadside props). |

---

## 5. Scattering & Instancing (`PointCloud` + `SceneIR`)

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Terrain / Polygon Scatter** | `com.da.util.scatter_points` | `terrain` (`Heightfield`, opt), `bounds` (`Polygon2D`, opt), `exclusion_mask[]` → `points` (`PointCloud`) | Poisson-disk, jittered-grid, or clustered point scattering filtered by elevation, slope, biome mask, and exclusion polygons. |
| **Instance on Points** | `com.da.util.instance_on_points` | `points` (`PointCloud`), `prototypes[]` (`SceneIR`), `asset_catalog` (`AssetCatalog`, opt) → `scene` (`SceneIR`) | Converts any point cloud and one or more `SceneIR` prototypes (or tagged host assets) into a lightweight `InstanceBatch` with randomized yaw, scale jitter, and optional terrain-normal alignment. |
| **Point Filter / Prune** | `com.da.util.filter_points` | `points` (`PointCloud`), `exclusion_mask[]` (`Polygon2D`), `curves` (`CurveSet`, opt) → `points` (`PointCloud`) | Removes points inside exclusion polygons, within a clearance distance of roads/rivers, outside slope/elevation bounds, or thins randomly by density. |

---

## 6. Scene Composition, Styling & Assets (`SceneIR` & `AssetCatalog`)

| Node | Proposed ID | Inputs → Outputs | Purpose & Workflow |
| :--- | :--- | :--- | :--- |
| **Scene Merge** | `com.da.util.scene_merge` | `scenes[]` (`SceneIR`) → `scene` (`SceneIR`) | Combines multiple `SceneIR` streams into one unified prefab or layer before feeding into a Chooser, Transform, or Instancer. |
| **Scene Transform / Snap** | `com.da.util.scene_transform` | `scene` (`SceneIR`), `terrain` (`Heightfield`, opt) → `scene` (`SceneIR`) | Translates, rotates, scales, or snaps any `SceneIR` onto a terrain surface (with optional upright-keep vs. slope alignment). |
| **Material Palette / Theme Remap** | `com.da.util.material_remap` | `scene` (`SceneIR`) → `scene` (`SceneIR`) | Remaps semantic material slot names or applies coordinated PBR color/roughness themes (e.g., "Historic Brick", "Cyberpunk Night", "Winter Snow") across an entire downstream scene. |
| **Asset Catalog Filter** | `com.da.util.catalog_filter` | `asset_catalog` (`AssetCatalog`) → `asset_catalog` (`AssetCatalog`) | Filters a host `AssetCatalog` by tag or bounding-box constraints so different rooms or buildings in the same graph draw from distinct prop sets (e.g., `"modern"` skyscraper lobby vs. `"rustic"` cottage). |

---

## 7. Recommended Phased Implementation Roadmap

### Phase U1 — Core Composition Starter Pack (Highest Immediate Impact)
1. **Universal Object `tags` + Tagging Suite (`Tagger`, `Tag Extractor`, `Tag Filter`, `Select by Tag`)** — add optional `tags: Vec<String>` across all port object types and implement `com.da.util.tagger`, `com.da.util.tag_extractor`, `com.da.util.tag_filter`, and `com.da.util.select_by_tag` (`tag_match`: `any` \| `all`, `select_mode`: `any` \| `all`).
2. **Random Chooser** (`com.da.util.chooser`) + **Index Switch** (`com.da.util.switch`) — supporting `SceneIR`, `Polygon2D`, and `SubdivisionAlgorithm` ports (plus lazy branch skipping in `da-core`).
3. **Scene Merge** (`com.da.util.scene_merge`) & **Scene Transform / Snap** (`com.da.util.scene_transform`).
4. **Polygon Primitive** (`com.da.util.polygon_shape`), **Polygon Offset** (`com.da.util.polygon_offset`), and **Generalized Polygon Subdivider** (`com.da.util.polygon_subdivide`) + initial `SubdivisionAlgorithm` nodes (**Grid**, **Recursive BSP**, **Street-Frontage Perimeter**, and **Voronoi**) — immediately enables multi-tower city blocks and seed-varied parcel layouts feeding Skyscrapers and Buildings.
5. **Terrain Flatten / Grade Pad** (`com.da.util.terrain_flatten`) — lets Buildings and Skyscrapers seat cleanly into eroded hills.

### Phase U2 — General-Purpose Scattering & Instancing
1. **Terrain / Polygon Scatter** (`com.da.util.scatter_points`).
2. **Point Filter / Prune** (`com.da.util.filter_points`).
3. **Instance on Points** (`com.da.util.instance_on_points`) + **Variant Pool** (`com.da.util.variant_pool`) — enables full procedural villages, mixed forests, and prop fields with native instancing across Blender, Daz, Poser, Unity, and USD.
4. **Site Finder** (`com.da.util.find_buildable_sites`), **Bounds-to-Mask** (`com.da.util.scene_to_mask`), and remaining `SubdivisionAlgorithm` nodes (**Skeleton / Offset-Ring** & **Radial / Civic Hub**).

### Phase U3 — Roads, Curves & Styling
1. **Road / Path Network** (`com.da.util.road_network`), **Curve-to-Ribbon** (`com.da.util.curve_to_polygon`), **Path / River Carver** (`com.da.util.terrain_carve`), and **Scatter Along Curve** (`com.da.util.scatter_along_curve`).
2. **Heightfield Blend** (`com.da.util.heightfield_blend`), **Material Palette Remap** (`com.da.util.material_remap`), and **Asset Catalog Filter** (`com.da.util.catalog_filter`).
