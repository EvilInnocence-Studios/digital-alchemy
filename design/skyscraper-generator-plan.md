# Digital Alchemy — Skyscraper Generator Plugin Plan

> **Plugin ID:** `com.da.building.skyscraper`  
> **Crate Path:** `plugins/da-gen-skyscraper`  
> **Distribution:** Write-once WebAssembly bundle (`dist/plugins/skyscraper.dapkg/plugin.wasm`) via `da-plugin-sdk`  
> **Status:** Design & Implementation Plan

---

## 1. Overview & Goals

The **Skyscraper Generator** (`com.da.building.skyscraper`) creates architecturally believable high-rise towers from an arbitrary 2D city lot footprint (or parametric lot dimensions). Unlike simple stacked boxes, it produces:

1. **Lot-Aware Building Footprints:** Derives a buildable envelope from any convex/concave `lot_footprint` polygon (respecting street frontage orientation and configurable setbacks) and generates an architectural ground footprint (podium + tower core).
2. **Multi-Profile Vertical Massing:** Transitions cleanly through **multiple distinct profile changes** as the tower rises—combining podium bases, Art Deco setbacks, shape morphs (rectangle → chamfered octagon → cruciform/slender shaft), asymmetric cantilever shifts, subtle tapers/twists, recessed mechanical floors, and sculpted crowns/spires.
3. **Optional Lot & Sky-Terrace Landscaping:** Uses the unbuilt lot margin (`lot \ building`) and setback roof ledges to generate urban plazas, granite curbs, planter beds, benches, street lamps, reflecting pools, and trees (leveraging `AssetCatalog` native props when available, with clean procedural fallbacks).
4. **High-Efficiency Multi-Host Output:** Uses `InstanceBatch` instancing for curtain-wall bays, mullions, rooftop equipment, and plaza trees/props so a 50-story tower exports cleanly and fast to **Blender** (linked quad meshes), **Daz Studio** (native `.duf` instances in cm), **OpenUSD** (`PointInstancer`), **Unity Editor**, **Poser**, and **glTF `.glb`**.

---

## 2. Plugin Interface & DAG Composability

```mermaid
flowchart LR
    LOT["City Block / Host Curve\n(lot_footprint: Polygon2D)"] --> SKY
    TER["Eroded Landscape\n(heightfield: Heightfield)"] --> SKY
    CAT["Host Asset Library\n(asset_catalog: AssetCatalog)"] --> SKY

    SKY["Skyscraper Generator\n(com.da.building.skyscraper — WASM)"]

    SKY -->|"scene: SceneIR"| OUT["Final Scene"]
    SKY -->|"building_footprint: Polygon2D"| ROAD["Sidewalk / Road / Collision"]
    SKY -->|"exclusion_mask: Polygon2D"| PLANT["Vegetation Generator\n(Avoids Entire Lot)"]
    SKY -->|"floorplan: FloorplanGraph"| ROOM["Room Generator\n(Lobby / Observation Deck)"]
```

### Input Ports

| Port Name | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `lot_footprint` | `Polygon2D` | No | 2D city lot boundary in canonical XZ meters. If unconnected, generates a rectangular lot from `lot_width × lot_depth` centered at `(pos_x, pos_z)`. |
| `terrain` | `Heightfield` | No | Optional terrain heightfield used to seat the lot plaza and build a deep retaining foundation skirt on sloped sites. |
| `asset_catalog` | `AssetCatalog` | No | Optional host asset catalog for native plaza benches, planters, street lamps, and urban trees. |

### Output Ports

| Port Name | Type | Description |
| :--- | :--- | :--- |
| `scene` | `SceneIR` | Complete skyscraper hierarchy (podium, tiered tower shafts, facade instances, mechanical bands, crown/spire, rooftop equipment, and optional landscaped plaza). |
| `building_footprint` | `Polygon2D` | World-space ground-level building podium polygon carved inside the lot. |
| `exclusion_mask` | `Polygon2D` | World-space full lot polygon (plus optional margin) for downstream vegetation/scatter exclusion. |
| `floorplan` | `FloorplanGraph` | Optional ground-floor grand lobby + top observation/penthouse floorplate for `com.da.room.interior`. |

---

## 3. Architectural Generation Pipeline

### Stage 1 — Lot Analysis, Orientation & Building Footprint Derivation

1. **Polygon Normalization:** Normalize `lot_footprint` to canonical CCW winding (viewed from `+Y`), compute signed area, centroid, and **minimum-area / longest-edge oriented bounding frame** `(origin, axis_u, axis_v, size_u, size_v)` so rotated urban parcels align facades cleanly with the primary street edge (`edge 0` or longest edge).
2. **Setbacks & Buildable Envelope:**
   - Apply configurable setbacks (`front_setback`, `side_setback`, `rear_setback`) or automatic `lot_coverage` scaling (`0.35–0.95`) via inward 2D polygon offsetting (`da_stdlib::polygon2d::inset_polygon`).
   - Guarantee minimum viable core dimensions (`>= 10m × 10m`) with graceful clamping on tight lots.
3. **Footprint Archetype Selection (`footprint_style`):**
   - `lot_inset`: Follows the exact inset shape of an irregular/trapezoidal city lot (great for Flatiron-style or corner parcels!).
   - `rectangle`: Clean orthogonal corporate footprint aligned to the lot's primary street axis.
   - `chamfered`: Beveled/octagonal corners (classic modern high-rise).
   - `l_shape` / `u_shape`: Creates an inviting front street plaza courtyard.
   - `cruciform` / `bundled_tube`: Stepped cross or clustered sub-tower footprint (ideal for dramatic setbacks).
   - `auto`: Deterministically chooses an archetype suited to the lot's aspect ratio and `seed`.

---

### Stage 2 — Vertical Massing & Multi-Profile Tier System

The vertical silhouette is represented as an ordered list of **Tower Tiers** (`Vec<TowerTier>`), where each tier owns a base polygon, top polygon, floor count, floor height, facade variant, and transition type.

```text
  Zone N+1 : Crown & Rooftop (parapet / stepped deco / sloped glass / spire + HVAC)
  ──────────────────────────────────────────────────────────────────────────────────
  Tier 3   : Upper Shaft     (profile morph #3: e.g., slender cruciform or tapered octagon)
             └─ Setback Terrace (glass railing + optional sky-garden planters)
  ── Band  : Mechanical Floor (recessed dark louvered band)
  Tier 2   : Mid Shaft       (profile morph #2: e.g., chamfered setback or cantilever shift)
             └─ Setback Terrace (glass railing + optional sky-garden planters)
  Tier 1   : Lower Shaft     (profile morph #1: tower rises from podium footprint)
  ── Band  : Sky Lobby / Transfer Floor
  Zone 0   : Podium & Lobby  (wider lot coverage, tall double-height lobby + street canopy)
  ══════════════════════════════════════════════════════════════════════════════════
  Site     : Landscaped Urban Plaza + Retaining Foundation Skirt (adapts to Terrain)
```

#### Profile Change Modes (`profile_style`)

| Style | How Profiles Evolve Upward (`tier_count`: 2–6) |
| :--- | :--- |
| **`setback_art_deco`** | Classic symmetric or stepped corner setbacks (`wedding-cake` silhouette); rectangular podium → stepped corners → slender tower → stepped deco crown. |
| **`tapered_modern`** | Continuous subtle inward taper within tiers combined with corner chamfer expansion (`rectangle → chamfered → octagon`) and a sloped glass crown. |
| **`cantilever_shift`** | Asymmetric horizontal offset + footprint reduction at each tier transition, creating bold cantilevered sky-decks and modern sculptural blocks. |
| **`bundled_tubes`** | Starts with a grid of 4–9 clustered rectangular tubes at the base; individual tubes terminate at staggered heights (Willis/Sears Tower profile). |
| **`twisted_sculptural`** | Lofted quad slabs where each floor progressively rotates (`twist_deg`) and tapers smoothly between profile control polygons. |
| **`mixed`** | Deterministically combines setbacks, corner morphs, and asymmetric shifts based on `seed`. |

#### Transition & Interstitial Details
- **Setback Terraces:** Whenever Tier `k+1` is inset inside Tier `k`, the exposed horizontal ring (`poly_k \ poly_{k+1}`) is capped cleanly as a roof deck with a perimeter glass/stone parapet railing (`1.1m` high) and optional terrace greenery.
- **Mechanical Louver Bands:** Inserted automatically at major tier transitions (or every `mechanical_interval` floors, e.g., 16 floors), slightly recessed (`-0.25m`) with dark metallic louver material so real-world skyscraper scale reads immediately.
- **Crown & Rooftop (`crown_style`):**
  - `flat_parapet`: Deep architectural cornice + recessed rooftop mechanical penthouse & cooling units.
  - `stepped_deco`: Multi-step illuminated crown tiers tapering inward.
  - `sloped_glass`: Diagonal chamfered glass penthouse top (classic modern skyline profile).
  - `spire`: Crown pedestal + tapered metallic mast/antenna (`spire_height`) with aviation beacon socket.
  - `helipad`: Rooftop landing pad platform with safety perimeter frame.

---

### Stage 3 — Modular Facade Detailing & Instancing

To maintain crisp quad topology and fast performance at 30–100+ stories:

1. **Continuous Floor Spandrel Slabs & Core Shell:** Extruded/lofted per tier (`MeshData` preserving quads, clean box-mapped world-scale UVs so textures never stretch across varying floor heights!).
2. **Instanced Facade Bays (`InstanceBatch`):**
   - Along every perimeter wall segment of every tier, subdivide edges by `bay_width` (default `2.8m`).
   - Emit instanced modular facade elements per `facade_style`:
     - **`glass_curtain`:** Reflective glazed curtain panel + projecting vertical aluminum mullion fins + horizontal floor transoms.
     - **`art_deco_stone`:** Deep vertical masonry pilasters + recessed punched window frames + decorative spandrel panels.
     - **`diagrid_modern`:** Structural diagonal steel cross-bracing members over flush glass skin.
     - **`brutalist_grid`:** Deep projecting concrete brise-soleil shadow-box frames.
3. **Ground-Floor Street Entrance:**
   - Identifies the primary street-facing podium edge (`edge 0`).
   - Places a double-height recessed glazed lobby portal, overhanging steel/glass entrance canopy, and flanking granite columns.
4. **LOD Scaling (`ctx.lod`):**
   - `LOD 0 (Hero)`: Full instanced mullions/frames, entrance canopy, rooftop HVAC units, and detailed plaza props/trees.
   - `LOD 1 (Mid)`: Simplified facade ribs, reduced rooftop/plaza detail.
   - `LOD 2 (Skyline / Proxy)`: Clean multi-tier lofted massing shells + crown + semantic window/wall material slots for rapid multi-block cityscapes.

---

### Stage 4 — Optional Lot Landscaping & Urban Plaza

Controlled by `enable_landscaping: bool` (and `enable_terrace_greenery: bool` for upper setback ledges):

1. **Plaza Base & Sidewalk Curb:**
   - Extrudes the full `lot_footprint` into a raised urban plaza slab (`+0.18m` granite curb above street/terrain grade) with a deep retaining skirt when seated on a sloped `Heightfield`.
   - Material slots: `plaza_paving`, `plaza_granite_curb`.
2. **Buildable Margin Sampling (`lot_footprint \ building_footprint`):**
   - Keeps a clear pedestrian walkway cone (`>= 4.0m` wide) leading from the street edge straight to the lobby entrance.
   - Places **raised stone planter beds** along non-entrance lot perimeters and courtyard corners (`plaza_planter_stone`, `plaza_turf_grass`).
   - Optional **reflecting pool / modern plaza fountain** (`include_water_feature`) in front/side setback courtyards when sufficient plaza area (`>= 40 m²`) exists.
3. **Urban Greenery & Street Furniture (`InstanceBatch` & `AssetRefData`):**
   - Uses `da_stdlib::poisson_disk_2d` restricted to `point_in_polygon_2d(p, lot) && !point_in_polygon_2d(p, building_plus_margin)` to scatter:
     - Compact ornamental street trees (built via `da_stdlib::build_tree_prototype` or bound via `AssetCatalog` tags `["tree", "urban"]`),
     - Plaza benches aligned parallel to lot/plaza edges (bound via `AssetCatalog` tags `["bench", "street"]` with wood+steel proxy fallback),
     - Modern pedestrian bollard/street lights (with `SocketDef` light mount points!).
4. **Setback Sky-Terrace Greenery (`enable_terrace_greenery`):**
   - Places low shrub planter strips along the outer edge of each setback terrace created by the tower's profile changes.

---

## 4. Declarative Parameter Schema (Auto-Generated UI)

| Group | Parameter ID | Type | Default | Range / Options | `visible_when` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Lot & Placement** | `pos_x`, `pos_z` | `float` | `0.0` | `-2048..2048 m` | *(ignored if `lot_footprint` connected)* |
| **Lot & Placement** | `lot_width`, `lot_depth` | `float` | `46.0`, `38.0` | `16..200 m` | — |
| **Footprint & Podium** | `footprint_style` | `enum` | `"auto"` | `auto`, `lot_inset`, `rectangle`, `chamfered`, `l_shape`, `cruciform` | — |
| **Footprint & Podium** | `lot_coverage` | `float` | `0.68` | `0.35..0.95` | — |
| **Footprint & Podium** | `podium_floors` | `int` | `3` | `0..8` | — |
| **Footprint & Podium** | `lobby_height` | `float` | `6.0` | `3.5..12.0 m` | `podium_floors > 0` |
| **Tower Profile** | `total_floors` | `int` | `36` | `8..120` | — |
| **Tower Profile** | `floor_height` | `float` | `3.6` | `2.8..5.5 m` | — |
| **Tower Profile** | `profile_style` | `enum` | `"setback_art_deco"` | `setback_art_deco`, `tapered_modern`, `cantilever_shift`, `bundled_tubes`, `twisted_sculptural`, `mixed` | — |
| **Tower Profile** | `tier_count` | `int` | `4` | `2..6` | — |
| **Tower Profile** | `setback_strength` | `float` | `0.22` | `0.05..0.45` | — |
| **Tower Profile** | `twist_total_deg` | `float` | `30.0` | `-90..90 deg` | `profile_style in ["twisted_sculptural", "mixed"]` |
| **Tower Profile** | `mechanical_interval` | `int` | `16` | `0..40` | — |
| **Facade & Crown** | `facade_style` | `enum` | `"glass_curtain"` | `glass_curtain`, `art_deco_stone`, `diagrid_modern`, `brutalist_grid` | — |
| **Facade & Crown** | `bay_width` | `float` | `2.8` | `1.8..6.0 m` | — |
| **Facade & Crown** | `crown_style` | `enum` | `"spire"` | `flat_parapet`, `stepped_deco`, `sloped_glass`, `spire`, `helipad` | — |
| **Facade & Crown** | `spire_height` | `float` | `24.0` | `5..80 m` | `crown_style == "spire"` |
| **Landscaping** | `enable_landscaping` | `bool` | `true` | — | — |
| **Landscaping** | `include_water_feature` | `bool` | `true` | — | `enable_landscaping == true` |
| **Landscaping** | `tree_density` | `float` | `0.65` | `0.0..1.5` | `enable_landscaping == true` |
| **Landscaping** | `enable_terrace_greenery` | `bool` | `true` | — | `enable_landscaping == true` |
| **Materials** | `glass_material` | `material_ref` | `"skyscraper_glass_curtain"` | — | — |
| **Materials** | `structure_material` | `material_ref` | `"skyscraper_stone_cladding"` | — | — |
| **Materials** | `metal_material` | `material_ref` | `"skyscraper_dark_aluminum"` | — | — |

---

## 5. Required Shared Utilities in `crates/da-stdlib`

Adding a dedicated **`crates/da-stdlib/src/polygon2d.rs`** module keeps geometric primitives clean, tested, and reusable for future city-block, road, and park plugins:

- `signed_area_2d(poly)` & `ensure_ccw_2d(poly)`
- `polygon_centroid_2d(poly)` & `polygon_bounds_2d(poly)`
- `oriented_frame_2d(poly)` — computes primary frontage axis + local `(u, v)` extents so rotated lots work seamlessly
- `inset_polygon_2d(poly, distance)` — miter-clamped inward edge offset (with convexity/degeneracy guard so setbacks never invert)
- `chamfer_polygon_2d(poly, chamfer_dist)` — bevels polygon corners for octagonal/modernist profile transitions
- `scale_rotate_polygon_2d(poly, center, scale_u, scale_v, yaw_rad, offset_xz)` — powers tapered, shifted, and twisted profile transitions
- `loft_polygon_ring(id, bottom_poly, top_poly, y0, y1, wall_mat, cap_top_mat, cap_bot_mat)` — builds clean quad side faces + caps between two matching-vertex profile polygons (supporting smooth tapers & twists!)

---

## 6. Phased Implementation Plan

### Milestone S1 — 2D Polygon & Lofting Primitives (`crates/da-stdlib`)
- Implement `crates/da-stdlib/src/polygon2d.rs` with unit tests for CCW normalization, inward inset (convex & L-shaped), chamfering, OBB orientation, and `loft_polygon_ring` quad mesh validation.

### Milestone S2 — Core Skyscraper Plugin & Multi-Profile Massing (`plugins/da-gen-skyscraper`)
- Scaffold `plugins/da-gen-skyscraper` (`crate-type = ["cdylib", "rlib"]`) using `da-plugin-sdk`, added to workspace `Cargo.toml`.
- Implement lot footprint analysis → buildable envelope → ground footprint generation (`footprint_style`).
- Implement the vertical `TowerTier` stack with all 6 `profile_style` modes, mechanical louver bands, setback parapets, and all 5 `crown_style` roofs/spires.
- Implement modular `InstanceBatch` facade bays for `glass_curtain`, `art_deco_stone`, `diagrid_modern`, and `brutalist_grid`, plus ground-floor entrance canopy and `ctx.lod` simplification.

### Milestone S3 — Optional Lot Landscaping, Sky Terraces & Floorplan Output
- Implement `landscaping.rs`: granite curb + plaza paving, walkway clearance reservation, perimeter planter beds, optional reflecting pool, Poisson-disk scattered street trees (`build_tree_prototype`), benches, and pedestrian lamps (`AssetCatalog` + proxy fallbacks).
- Implement sky-terrace planter strips on setback ledges (`enable_terrace_greenery`).
- Emit `building_footprint`, `exclusion_mask`, and lobby/penthouse `FloorplanGraph`.

### Milestone S4 — WASM Packaging, Examples, Docs & Full Cross-Host Verification
- Update `scripts/setup.ps1` and `scripts/setup.sh` to compile & package `skyscraper.dapkg/plugin.wasm` alongside `plant.dapkg/plugin.wasm` into `dist/plugins/` and `dist/digital_alchemy_blender_addon.zip`.
- Add example graphs:
  - `examples/downtown-skyscraper.dagraph.json` (standalone lot + Art Deco/modern skyscraper + landscaped plaza).
  - `examples/skyline-plaza.dagraph.json` (terrain + 2 contrasting skyscrapers with different profiles/seeds).
- Add unit & determinism tests (verifying all 6 profile styles, arbitrary rotated lot polygons, landscaping on/off, terrain seating, and identical BLAKE3 hashes across native vs WASM).
- Verify end-to-end in CLI (`.glb`, `.duf`, `.usda`), Visual Node Editor, and headless Blender 3.3.1.
- Update [docs/user-guide.md](../docs/user-guide.md) and [README.md](../README.md) with the new Skyscraper generator reference.
