# Digital Alchemy — React / Vite / TypeScript Node Editor Refactor Plan

This document outlines the architecture and phased migration plan to refactor the Visual Node Editor from the single-file vanilla HTML/CSS/JS prototype (`editor/index.html`, ~1,320 lines) into a modular **React + Vite + TypeScript** application—while preserving Digital Alchemy's **100% offline, zero-CDN, two-step artist workflow**.

---

## 1. Goals & Non-Negotiable Constraints

1. **Full Feature Parity from Day One:**
   - Refactored 3-zone top bar (scene selector, unified Seed pill with Fixed / Increment / Randomize mode toggle, LOD selector, Generate, Export popover menu for `.glb`/`.duf`/`.usda`/`.obj`/`.dagraph.json`, status badge).
   - Drag-and-drop node creation from the plugin palette with live ghost preview and zoom/pan-accurate placement.
   - Bidirectional drag-to-connect port wiring with color-coded Bezier curves, compatible-port glow, `24px` magnetic snapping, and click-to-delete wires.
   - Canvas pan (left-drag empty space), cursor-centered wheel zoom, Reset View HUD.
   - Multi-node selection (`Ctrl+click` / `Cmd+click`), group dragging, empty-click deselection, and `Delete` key removal (cleaning up connected edges, outputs, and exposed parameters).
   - Offline zero-CDN WebGL2 `.glb` orbit previewer with HiDPI support and Full-Screen / Split View toggle (`Esc` to exit).
   - Dynamic manifest-driven Parameter Inspector respecting `visible_when` predicates.
2. **Zero Added Friction for Non-Technical Artists:**
   - Artists running `setup.bat` / `./scripts/setup.sh` must **not** be forced to install Node.js.
   - **Strategy:** Build production assets into `editor/dist/` (optionally using `vite-plugin-singlefile` or a small static bundle) and keep `editor/dist/` runnable offline directly from `da-daemon`. `setup.ps1`/`setup.sh` runs `npm run build` automatically if `npm` is available, or seamlessly uses the prebuilt `editor/dist/` if Node.js is absent.
3. **100% Offline & Self-Contained:**
   - No external CDN scripts, fonts, or icons; every dependency bundles locally through Vite.
4. **Full Compatibility with `da-daemon` & Existing Tests:**
   - Preserve `__DA_DAEMON_TOKEN__` injection on `GET /` so `tests/test_phase4_editor_usd_cache.py` and existing localhost bearer-auth semantics continue working seamlessly.

---

## 2. Technology Choices & Tradeoffs

| Layer | Choice | Rationale |
| :--- | :--- | :--- |
| **Build Tool** | **Vite 6** + TypeScript (`strict: true`) | Instant HMR during development, tiny production bundles, trivial proxy to `da-daemon`. |
| **UI Framework** | **React 19** | Clean component composition for complex Inspector widgets, palette search, modals, and panels. |
| **State Store** | **Zustand** (with `immer` / undo middleware) | Lightweight, selector-based subscriptions prevent dragging a node at 60 FPS from re-rendering the Inspector or 3D viewport; makes **Undo/Redo (`Ctrl+Z`/`Ctrl+Y`)** trivial. |
| **Styling** | **CSS Modules** (or Tailwind CSS v4) with existing CSS custom properties (`--bg`, `--panel`, `--accent`, etc.) | Keeps the current dark DCC aesthetic verbatim with scoped styles and zero runtime overhead. |
| **Node Canvas** | **Recommended: Custom React + SVG Canvas** *(Alternative: `@xyflow/react`)* | See comparison below. |
| **3D Viewport** | **Phase 1: Isolated TypeScript WebGL2 GLB Renderer** *(Phase 2 optional: Three.js)* | Zero-bundle-bloat immediate port of our working GLB orbit viewer, cleanly encapsulated behind a `<Viewport3D glbBuffer={...} />` boundary so upgrading to GPU instancing / PBR environment lighting later touches one module. |
| **Testing** | **Vitest** + **React Testing Library** | Fast unit tests for graph mutations, `visible_when` evaluation, port compatibility, undo/redo, and UI interactions. |

### Canvas Architecture Decision: Custom Canvas vs. React Flow (`@xyflow/react`)
- **Custom React + SVG Canvas (Recommended for E1–E3):**
  - Directly preserves our exact Digital Alchemy semantics (custom port cardinality, `PortType` color snapping, `NodeGroup` frames, exact `*.dagraph.json` coordinate fidelity without syncing two parallel graph representations).
  - Tiny bundle size (~5 KB vs ~150 KB), zero fighting library defaults around pan/zoom/multi-select/drag-from-palette.
- **React Flow (`@xyflow/react`) (Alternative):**
  - Gives minimap, background grid, marquee box-select, and edge routing helpers out of the box—worth choosing *if* we want a minimap and built-in keyboard accessibility immediately and are happy maintaining a `GraphDocument ↔ ReactFlow` adapter layer.

---

## 3. Target Directory Structure

```text
editor/
├── index.html                      # Vite entry HTML (contains <meta name="da-token" content="__DA_DAEMON_TOKEN__" />)
├── package.json
├── tsconfig.json
├── vite.config.ts                  # Dev proxy (/v1 -> 127.0.0.1:8765) + production output to editor/dist/
├── dist/                           # Built production bundle served by da-daemon
└── src/
    ├── main.tsx
    ├── App.tsx                     # Root CSS Grid shell (handles previewFullscreen mode)
    ├── styles/
    │   └── theme.css               # Shared CSS variables & dark DCC theme tokens
    ├── types/
    │   ├── schema.ts               # Exact TS types mirroring crates/da-schema (GraphDocument, GeneratorManifest, ParamSpec, PortType, etc.)
    │   └── daemon.ts               # JobRecord, HealthResponse, DiagnosticsResponse
    ├── api/
    │   └── daemonClient.ts         # Typed fetch client with Bearer token auth & job polling
    ├── store/
    │   ├── useEditorStore.ts       # Graph, selection Set, pan/zoom, seedMode, lod, diagnostics, previewFullscreen, undo/redo history
    │   └── graphOps.ts             # Pure immutable graph helpers (addNode, deleteNodes, connectPorts, removeEdge, evalVisibleWhen)
    ├── components/
    │   ├── TopBar/
    │   │   ├── TopBar.tsx          # 3-zone refactored toolbar
    │   │   ├── SeedControl.tsx     # Seed input + Fixed / Increment / Randomize 3-way toggle
    │   │   └── ExportMenu.tsx      # Popover menu (.glb, .duf, .usda, .obj, .dagraph.json)
    │   ├── Palette/
    │   │   ├── PluginPalette.tsx   # Categorized, searchable plugin list + drag-to-canvas ghost
    │   │   └── DiagnosticsPanel.tsx
    │   ├── Canvas/
    │   │   ├── NodeCanvas.tsx      # Pan/zoom container, drop target, empty-click deselect, marquee box-select
    │   │   ├── NodeCard.tsx        # Node header drag (single & multi-node group move), Ctrl+click toggle
    │   │   ├── PortRow.tsx         # Bidirectional drag-to-connect handle + magnetic snap feedback
    │   │   ├── WireLayer.tsx       # Color-coded Bezier SVG wires + live dashed drag-preview wire
    │   │   ├── GroupBox.tsx        # Visual graph group frames
    │   │   └── CanvasHud.tsx       # Zoom readout + Reset View + Fit-to-Graph button
    │   ├── Viewport/
    │   │   ├── Viewport3D.tsx      # Canvas wrapper, orbit/zoom handlers, Full Screen / Split View toggle, cache overlay
    │   │   └── glbRenderer.ts      # Pure TypeScript WebGL2 GLB loader & renderer (HiDPI, auto-framing)
    │   └── Inspector/
    │       ├── InspectorPanel.tsx  # Single-node grouped params + multi-selection summary
    │       └── ParamField.tsx      # Typed inputs for all 12 ParamTypes (bool, int, float slider, enum, vec2/vec3, color_rgba, seed, material_ref, asset_query, curve_ramp)
    └── __tests__/
        ├── graphOps.test.ts
        ├── visibleWhen.test.ts
        └── editorFlow.test.tsx
```

---

## 4. Required `da-daemon` Backend Updates

Currently `crates/da-daemon/src/lib.rs` only serves `GET /` by reading `editor/index.html` as a single string. To serve a standard Vite build (`editor/dist/`) cleanly while keeping development fast:

1. **Static Asset Serving (`GET /assets/*` & root static files):**
   - Look for built editor files in `editor/dist/` (relative to CWD or `CARGO_MANIFEST_DIR/../../editor/dist/`), falling back to legacy `editor/index.html` if `editor/dist/` does not exist yet.
   - Serve `GET /` and `GET /index.html` from `editor/dist/index.html` with `__DA_DAEMON_TOKEN__` replaced by the live per-session bearer token (injected into `<meta name="da-token" content="__DA_DAEMON_TOKEN__" />` so `daemonClient.ts` reads it cleanly without global script hacks).
   - Serve `GET /assets/<file>` with proper `Content-Type` headers (`application/javascript`, `text/css`, `image/svg+xml`, `font/woff2`, `application/wasm`) and strict canonical-path sandboxing so `..` traversal is impossible.
   - *(Optional alternative: use `vite-plugin-singlefile` to inline JS+CSS into a single `editor/dist/index.html`, keeping `da-daemon` at zero new routes while still getting full React + Vite + TypeScript ergonomics!)*
2. **Fast Development Mode (Vite HMR):**
   - Start `da daemon --port 8765 --discovery-file target/dev-daemon.json` and run `npm run dev` in `editor/`.
   - `vite.config.ts` proxies `/v1/*` to `http://127.0.0.1:8765` and injects the dev token from `target/dev-daemon.json` automatically via a small Vite HTML transform plugin—giving sub-50ms hot reload with live WASM plugins!

---

## 5. Phased Migration Roadmap

### Milestone E1 — Scaffold, Build Pipeline & Daemon Serving
- Initialize `editor/` with Vite + React + TypeScript + Vitest (`strict: true`).
- Define strongly typed `src/types/schema.ts` and `src/types/daemon.ts` matching `da-schema` v1.
- Implement `src/api/daemonClient.ts` reading the injected session token from `<meta name="da-token">`.
- Update `crates/da-daemon/src/lib.rs` to serve `editor/dist/` (with `index.html` token injection + `/assets/*` static handler or single-file bundle).
- Configure `vite.config.ts` dev proxy for live HMR against a running `da daemon`.
- **Exit Criteria:** `npm run build` produces `editor/dist/`, `da daemon` serves the React shell at `http://127.0.0.1:8765/`, and `tests/test_phase4_editor_usd_cache.py` passes.

### Milestone E2 — Store, Top Bar, Plugin Palette & Diagnostics
- Implement `src/store/graphOps.ts` (pure functions for node creation with unique IDs, multi-node deletion with edge/output/exposed-param cleanup, cardinality-aware port connection, and `evalVisibleWhen`) + unit tests in Vitest.
- Implement `src/store/useEditorStore.ts` with Undo/Redo history (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`).
- Build `TopBar`, `SeedControl` (Fixed / Increment / Randomize), `ExportMenu`, `PluginPalette` (with category grouping, search filter, and drag-and-drop ghost), and `DiagnosticsPanel`.
- **Exit Criteria:** Example graphs load, validate, generate, and export in all 5 formats with zero regressions.

### Milestone E3 — Interactive Node Canvas
- Build `NodeCanvas`, `NodeCard`, `PortRow`, `WireLayer`, `GroupBox`, and `CanvasHud`.
- Implement full interaction parity:
  - Left-drag pan & cursor-centered wheel zoom + `Reset View` + new **`Fit Graph`** button.
  - Drag-and-drop node creation from `PluginPalette` at exact world coordinates.
  - `Ctrl+click` multi-select, group drag, empty-click deselect, `Delete` key removal.
  - Bidirectional drag-to-connect ports with live Bezier preview, compatible-port glow, `24px` magnetic snapping, and color-coded wires.
- Add high-value React upgrades enabled by the clean store: **Undo/Redo** and **Shift+drag marquee box selection**.
- **Exit Criteria:** All canvas interactions feel crisp at 60 FPS with 30+ nodes and zero stale DOM/wire alignment bugs.

### Milestone E4 — 3D Viewport & Complete Typed Inspector
- Port the offline WebGL2 GLB viewer into `src/components/Viewport/glbRenderer.ts` + `Viewport3D.tsx` (preserving HiDPI resize, auto-framing, orbit/zoom, cache telemetry overlay, and Full-Screen / Split View toggle + `Esc`).
- Build `InspectorPanel.tsx` and `ParamField.tsx` covering **all 12 `ParamType`s** from `da-schema`:
  - `float` (synchronized range slider + numeric box), `int`, `bool`, `enum`, `string`, `seed`, `material_ref`, `vec2`, `vec3`, `color_rgba` (color swatch + alpha), `asset_query` (tag chips), and `curve_ramp` (interactive 1D curve editor).
- **Exit Criteria:** Selecting any built-in or WASM generator (Landscape, Building, Skyscraper, Room, Plant) renders rich grouped controls with live `visible_when` toggling.

### Milestone E5 — Setup Integration, Testing & Cleanup
- Update `scripts/setup.ps1` and `scripts/setup.sh` to run `npm ci && npm run build` inside `editor/` if `npm` is available (and gracefully reuse prebuilt `editor/dist/` if Node.js is not installed).
- Run full test matrix:
  - `npm test` (Vitest unit & component tests)
  - `npm run typecheck` (`tsc --noEmit`) & `npm run build`
  - `cargo clippy --workspace --all-targets -- -D warnings` & `cargo test --workspace`
  - `tests/test_phase4_editor_usd_cache.py`
- Update `docs/user-guide.md` and `README.md` with any new shortcuts (`Ctrl+Z`/`Ctrl+Y`, marquee select, palette search) and frontend developer instructions.

---

## 6. Key Design Decisions to Confirm Before Starting

1. **Bundle Packaging (`editor/dist/`):**
   - **Single-file build (`vite-plugin-singlefile`)** emits one self-contained `editor/dist/index.html` (zero changes to `da-daemon` routing, trivially embeddable with `include_str!` into `da.exe` if desired).
   - **Standard multi-file Vite build (`editor/dist/index.html` + `assets/*.js|css`)** enables browser caching and code-splitting (requires ~30 lines in `da-daemon` for `/assets/*` static serving).
2. **Canvas Engine:**
   - **Custom React + SVG canvas** (recommended for exact `*.dagraph.json` fidelity and minimal bundle size) vs. **`@xyflow/react`** (faster minimap & built-in node-graph utilities).
3. **3D Preview Engine:**
   - Keep the **zero-dependency WebGL2 renderer** for Phase E4 (fastest, tiniest bundle) vs. adopt **Three.js** for PBR lighting, grid floor, wireframe mode, and GPU instancing (`InstancedMesh`) in dense skyscraper skylines.
