//! 2D Polygon utilities (`Polygon Primitive`, `Polygon Buffer / Offset`, `Polygon Subdivider`)
//! and pluggable `SubdivisionAlgorithm` strategy nodes (`Grid`, `Recursive BSP`, `Perimeter Block`,
//! and `Voronoi Cells`), all emitting canonical `Polygon2D` and topological `edge_graph` (`Graph`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_ir::{
    GraphData, MaterialDef, NodePayload, PointCloudData, Polygon2DData, SceneIr, SceneNode,
    SubdivisionAlgorithmData, SubdivisionAlgorithmSpec, Transform,
};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamValue, PortCardinality, PortType,
    RuntimeSpec,
};
use da_stdlib::{
    OrientedFrame2D, chamfer_polygon_2d, ensure_ccw_xz, inset_polygon_2d, loft_polygon_ring,
    merge_meshes, oriented_frame_2d, point_in_polygon_2d, polygon_centroid_2d, rect_polygon_2d,
    scale_rotate_polygon_2d, signed_area_xz,
};
use rand::Rng;

use crate::params::{
    get_bool, get_f32, get_i64, get_str, param_bool, param_enum, param_float, param_int, param_str,
    parse_csv_tags,
};

/// Builds a closed topological `GraphData` around a single 2D polygon perimeter (XZ -> [x, 0, z]).
pub fn polygon_to_edge_graph(id: impl Into<String>, poly: &[[f32; 2]], role: &str) -> GraphData {
    let mut g = GraphData::new(id);
    if poly.len() < 2 {
        return g;
    }
    let mut v_ids = Vec::with_capacity(poly.len());
    for &p in poly {
        let vid = g.add_vertex([p[0], 0.0, p[1]]);
        g.vertices[vid as usize]
            .tags
            .insert("role".to_string(), role.to_string());
        v_ids.push(vid);
    }
    for i in 0..v_ids.len() {
        let a = v_ids[i];
        let b = v_ids[(i + 1) % v_ids.len()];
        let eid = g.add_edge(a, b, false);
        g.edges[eid]
            .tags
            .insert("role".to_string(), role.to_string());
    }
    g
}

/// Extracts a welded, deduplicated topological `edge_graph` (`GraphData`) from a parent polygon
/// and all its subdivided child lots, tagging every edge as `"perimeter"` or `"interior"`.
pub fn subdivision_to_edge_graph(
    id: impl Into<String>,
    outer_poly: &[[f32; 2]],
    lots: &[Polygon2DData],
) -> GraphData {
    let mut g = GraphData::new(id);
    g.metadata
        .insert("kind".to_string(), "subdivision_edges".to_string());

    let weld_eps = 0.25f32;
    let find_or_add = |graph: &mut GraphData, pt: [f32; 2]| -> u32 {
        for (idx, v) in graph.vertices.iter().enumerate() {
            let dx = v.position[0] - pt[0];
            let dz = v.position[2] - pt[1];
            if dx * dx + dz * dz <= weld_eps * weld_eps {
                return idx as u32;
            }
        }
        graph.add_vertex([pt[0], 0.0, pt[1]])
    };

    let mut seen_edges: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut add_ring = |poly: &[[f32; 2]], role: &str| {
        if poly.len() < 2 {
            return;
        }
        let v_ids: Vec<u32> = poly.iter().map(|&p| find_or_add(&mut g, p)).collect();
        for i in 0..v_ids.len() {
            let a = v_ids[i];
            let b = v_ids[(i + 1) % v_ids.len()];
            if a == b {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            if seen_edges.insert(key) {
                let eid = g.add_edge(a, b, false);
                g.edges[eid]
                    .tags
                    .insert("role".to_string(), role.to_string());
            }
        }
    };

    // Add outer perimeter first so shared edges keep `"perimeter"` classification.
    add_ring(outer_poly, "perimeter");
    for lot in lots {
        add_ring(&lot.points, "interior");
    }
    g
}

// =============================================================================
// 1. Polygon Primitive (`com.da.util.polygon_shape`)
// =============================================================================

pub struct PolygonShapeGenerator;

impl Generator for PolygonShapeGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.polygon_shape".to_string(),
            version: "0.1.0".to_string(),
            name: "Polygon Primitive".to_string(),
            category: "Utilities/Polygon".to_string(),
            description: Some(
                "Creates a parametric 2D footprint polygon and its perimeter edge_graph (Graph)."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![
                OutputPortSpec {
                    name: "polygon".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Canonical CCW 2D polygon in XZ meters".to_string()),
                },
                OutputPortSpec {
                    name: "edge_graph".to_string(),
                    port_type: PortType::Graph,
                    description: Some("Closed perimeter edge graph".to_string()),
                },
            ],
            parameters: vec![
                param_enum(
                    "shape",
                    "Shape",
                    "rectangle",
                    &["rectangle", "chamfered", "trapezoid", "l_shape", "hexagon"],
                    "Shape",
                    None,
                ),
                param_float("center_x", "Center X", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Placement", None)
                    .as_advanced(),
                param_float("center_z", "Center Z", 0.0, -2048.0, 2048.0, 1.0, Some("meters"), "Placement", None)
                    .as_advanced(),
                param_float("width", "Width (X)", 100.0, 6.0, 1000.0, 2.0, Some("meters"), "Dimensions", None),
                param_float("depth", "Depth (Z)", 84.0, 6.0, 1000.0, 2.0, Some("meters"), "Dimensions", None),
                param_float("rotation_deg", "Rotation", 0.0, -180.0, 180.0, 5.0, Some("degrees"), "Placement", None)
                    .as_advanced(),
                param_str("tags", "Tags (CSV)", "block", "Tagging").as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let shape = get_str(params, "shape", "rectangle");
        let cx = get_f32(params, "center_x", 0.0);
        let cz = get_f32(params, "center_z", 0.0);
        let w = get_f32(params, "width", 100.0).max(4.0);
        let d = get_f32(params, "depth", 84.0).max(4.0);
        let rot = get_f32(params, "rotation_deg", 0.0).to_radians();
        let tags = parse_csv_tags(get_str(params, "tags", "block"));

        let hw = w * 0.5;
        let hd = d * 0.5;
        let base_pts: Vec<[f32; 2]> = match shape {
            "chamfered" => chamfer_polygon_2d(&rect_polygon_2d([cx, cz], w, d), 0.18),
            "trapezoid" => ensure_ccw_xz(&[
                [cx - hw, cz - hd],
                [cx - hw * 0.72, cz + hd],
                [cx + hw * 0.72, cz + hd],
                [cx + hw, cz - hd],
            ]),
            "l_shape" => ensure_ccw_xz(&[
                [cx - hw, cz - hd],
                [cx - hw, cz + hd],
                [cx + hw, cz + hd],
                [cx + hw, cz + hd * 0.05],
                [cx - hw * 0.05, cz + hd * 0.05],
                [cx - hw * 0.05, cz - hd],
            ]),
            "hexagon" => {
                let mut pts = Vec::with_capacity(6);
                for i in 0..6 {
                    let a = (i as f32) * std::f32::consts::TAU / 6.0;
                    pts.push([cx + hw * a.cos(), cz + hd * a.sin()]);
                }
                ensure_ccw_xz(&pts)
            }
            _ => rect_polygon_2d([cx, cz], w, d),
        };

        let pts = if rot.abs() > 1e-4 {
            scale_rotate_polygon_2d(&base_pts, [cx, cz], 1.0, 1.0, rot, [0.0, 0.0])
        } else {
            base_pts
        };

        let edge_graph = polygon_to_edge_graph(format!("{}_edges", ctx.node_id), &pts, "perimeter");
        let poly = Polygon2DData::new(pts).with_tags(tags);

        let mut out = PortMap::new();
        out.insert_single("polygon", PortData::Polygon2D(Arc::new(poly)));
        out.insert_single("edge_graph", PortData::Graph(Arc::new(edge_graph)));
        Ok(out)
    }
}

// =============================================================================
// 2. Polygon Buffer / Offset (`com.da.util.polygon_offset`)
// =============================================================================

pub struct PolygonOffsetGenerator;

impl Generator for PolygonOffsetGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.polygon_offset".to_string(),
            version: "0.1.0".to_string(),
            name: "Polygon Buffer / Offset".to_string(),
            category: "Utilities/Polygon".to_string(),
            description: Some(
                "Expands (positive) or insets (negative) a 2D polygon and outputs both the buffered polygon and its perimeter edge_graph (Graph)."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "polygon".to_string(),
                port_type: PortType::Polygon2D,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("One or more Polygon2D inputs to offset".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![
                OutputPortSpec {
                    name: "polygon".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Buffered/offset Polygon2D(s)".to_string()),
                },
                OutputPortSpec {
                    name: "edge_graph".to_string(),
                    port_type: PortType::Graph,
                    description: Some("Perimeter edge graph of the offset polygon(s)".to_string()),
                },
            ],
            parameters: vec![param_float(
                "offset_distance",
                "Offset Distance (+expand / -inset)",
                4.0,
                -40.0,
                60.0,
                0.5,
                Some("meters"),
                "Buffer",
                None,
            )],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let dist = get_f32(params, "offset_distance", 4.0);
        let mut out = PortMap::new();
        let mut combined_graph = GraphData::new(format!("{}_edge_graph", ctx.node_id));

        for (i, poly) in inputs.get_polygons("polygon").into_iter().enumerate() {
            // da_stdlib::inset_polygon_2d takes positive = inward inset, so negate dist.
            let buffered_pts = ensure_ccw_xz(&inset_polygon_2d(&poly.points, -dist));
            let ring_graph =
                polygon_to_edge_graph(format!("{}_ring_{i}", ctx.node_id), &buffered_pts, "perimeter");
            let v_base = combined_graph.vertices.len() as u32;
            combined_graph.vertices.extend(ring_graph.vertices);
            for mut e in ring_graph.edges {
                e.from += v_base;
                e.to += v_base;
                combined_graph.edges.push(e);
            }
            let buffered = Polygon2DData::new(buffered_pts).with_tags(poly.tags.clone());
            out.push("polygon", PortData::Polygon2D(Arc::new(buffered)));
        }

        out.insert_single("edge_graph", PortData::Graph(Arc::new(combined_graph)));
        Ok(out)
    }
}

// =============================================================================
// 3. Pluggable Subdivision Algorithm Nodes (`com.da.algo.subdivide.*`)
// =============================================================================

pub struct SubdivideGridAlgoGenerator;

impl Generator for SubdivideGridAlgoGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.algo.subdivide.grid".to_string(),
            version: "0.1.0".to_string(),
            name: "Subdivide: Grid / Ortho".to_string(),
            category: "Algorithms/Subdivision".to_string(),
            description: Some(
                "OBB-aligned orthogonal grid subdivision strategy for city blocks, tracts, and plazas."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "algorithm".to_string(),
                port_type: PortType::SubdivisionAlgorithm,
                description: Some("Grid SubdivisionAlgorithm strategy".to_string()),
            }],
            parameters: vec![
                param_enum("mode", "Grid Mode", "count", &["count", "target_size"], "Grid", None)
                    .as_advanced(),
                param_int("rows", "Rows", 2, 1, 12, "Grid", None),
                param_int("cols", "Columns", 2, 1, 12, "Grid", None),
                param_float("target_width", "Target Lot Width", 36.0, 8.0, 200.0, 2.0, Some("meters"), "Grid", None)
                    .as_advanced(),
                param_float("target_depth", "Target Lot Depth", 36.0, 8.0, 200.0, 2.0, Some("meters"), "Grid", None)
                    .as_advanced(),
                param_float("jitter", "Split Jitter", 0.12, 0.0, 0.38, 0.02, None, "Variation", None)
                    .as_advanced(),
                param_float("merge_chance", "Merge Neighbor Chance", 0.0, 0.0, 0.5, 0.05, None, "Variation", None)
                    .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let data = SubdivisionAlgorithmData {
            spec: SubdivisionAlgorithmSpec::Grid {
                mode: get_str(params, "mode", "count").to_string(),
                rows: get_i64(params, "rows", 2).clamp(1, 12) as u32,
                cols: get_i64(params, "cols", 2).clamp(1, 12) as u32,
                target_width: get_f32(params, "target_width", 36.0).max(6.0),
                target_depth: get_f32(params, "target_depth", 36.0).max(6.0),
                jitter: get_f32(params, "jitter", 0.12).clamp(0.0, 0.38),
                merge_chance: get_f32(params, "merge_chance", 0.0).clamp(0.0, 0.5),
            },
            tags: vec!["grid".to_string()],
        };
        let mut out = PortMap::new();
        out.insert_single("algorithm", PortData::SubdivisionAlgorithm(Arc::new(data)));
        Ok(out)
    }
}

pub struct SubdivideBspAlgoGenerator;

impl Generator for SubdivideBspAlgoGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.algo.subdivide.bsp".to_string(),
            version: "0.1.0".to_string(),
            name: "Subdivide: Recursive BSP".to_string(),
            category: "Algorithms/Subdivision".to_string(),
            description: Some(
                "Recursive OBB binary-space-partitioning strategy for varied downtown parcel sizes."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "algorithm".to_string(),
                port_type: PortType::SubdivisionAlgorithm,
                description: Some("Recursive BSP SubdivisionAlgorithm strategy".to_string()),
            }],
            parameters: vec![
                param_float("min_width", "Min Parcel Span", 22.0, 6.0, 120.0, 1.0, Some("meters"), "BSP", None),
                param_float("min_area", "Min Parcel Area", 500.0, 40.0, 10000.0, 25.0, Some("m2"), "BSP", None)
                    .as_advanced(),
                param_int("max_depth", "Max Split Depth", 3, 1, 6, "BSP", None),
                param_float("split_ratio_min", "Split Ratio Min", 0.35, 0.2, 0.48, 0.02, None, "BSP", None)
                    .as_advanced(),
                param_float("split_ratio_max", "Split Ratio Max", 0.65, 0.52, 0.8, 0.02, None, "BSP", None)
                    .as_advanced(),
                param_bool("prefer_longest_axis", "Prefer Longest Axis", true, "BSP", None)
                    .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let rmin = get_f32(params, "split_ratio_min", 0.35).clamp(0.2, 0.48);
        let rmax = get_f32(params, "split_ratio_max", 0.65).clamp(rmin + 0.04, 0.8);
        let data = SubdivisionAlgorithmData {
            spec: SubdivisionAlgorithmSpec::Bsp {
                min_width: get_f32(params, "min_width", 22.0).max(4.0),
                min_area: get_f32(params, "min_area", 500.0).max(20.0),
                max_depth: get_i64(params, "max_depth", 3).clamp(1, 6) as u32,
                split_ratio_min: rmin,
                split_ratio_max: rmax,
                prefer_longest_axis: get_bool(params, "prefer_longest_axis", true),
            },
            tags: vec!["bsp".to_string()],
        };
        let mut out = PortMap::new();
        out.insert_single("algorithm", PortData::SubdivisionAlgorithm(Arc::new(data)));
        Ok(out)
    }
}

pub struct SubdividePerimeterAlgoGenerator;

impl Generator for SubdividePerimeterAlgoGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.algo.subdivide.perimeter".to_string(),
            version: "0.1.0".to_string(),
            name: "Subdivide: Perimeter Block".to_string(),
            category: "Algorithms/Subdivision".to_string(),
            description: Some(
                "Slices street-frontage perimeter lots around the outer boundary with an optional inner courtyard parcel."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "algorithm".to_string(),
                port_type: PortType::SubdivisionAlgorithm,
                description: Some("Perimeter Block SubdivisionAlgorithm strategy".to_string()),
            }],
            parameters: vec![
                param_float("lot_width_min", "Min Frontage Width", 22.0, 6.0, 100.0, 1.0, Some("meters"), "Perimeter", None)
                    .as_advanced(),
                param_float("lot_width_max", "Max Frontage Width", 38.0, 8.0, 140.0, 1.0, Some("meters"), "Perimeter", None)
                    .as_advanced(),
                param_float("lot_depth", "Perimeter Lot Depth", 22.0, 6.0, 80.0, 1.0, Some("meters"), "Perimeter", None),
                param_bool("emit_courtyard", "Emit Inner Courtyard", true, "Courtyard", None),
                param_float("courtyard_inset", "Courtyard Margin", 2.0, 0.0, 15.0, 0.5, Some("meters"), "Courtyard", None)
                    .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let wmin = get_f32(params, "lot_width_min", 22.0).max(5.0);
        let wmax = get_f32(params, "lot_width_max", 38.0).max(wmin + 1.0);
        let data = SubdivisionAlgorithmData {
            spec: SubdivisionAlgorithmSpec::Perimeter {
                lot_width_min: wmin,
                lot_width_max: wmax,
                lot_depth: get_f32(params, "lot_depth", 22.0).max(5.0),
                emit_courtyard: get_bool(params, "emit_courtyard", true),
                courtyard_inset: get_f32(params, "courtyard_inset", 2.0).max(0.0),
            },
            tags: vec!["perimeter".to_string()],
        };
        let mut out = PortMap::new();
        out.insert_single("algorithm", PortData::SubdivisionAlgorithm(Arc::new(data)));
        Ok(out)
    }
}

pub struct SubdivideVoronoiAlgoGenerator;

impl Generator for SubdivideVoronoiAlgoGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.algo.subdivide.voronoi".to_string(),
            version: "0.1.0".to_string(),
            name: "Subdivide: Voronoi Cells".to_string(),
            category: "Algorithms/Subdivision".to_string(),
            description: Some(
                "Lloyd-relaxed Voronoi polygon partitioning clipped cleanly to the parent boundary."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![],
            outputs: vec![OutputPortSpec {
                name: "algorithm".to_string(),
                port_type: PortType::SubdivisionAlgorithm,
                description: Some("Voronoi SubdivisionAlgorithm strategy".to_string()),
            }],
            parameters: vec![
                param_int("cell_count", "Cell Count", 6, 2, 32, "Voronoi", None),
                param_int("lloyd_relaxation", "Lloyd Relaxation Passes", 2, 0, 5, "Voronoi", None),
            ],
        }
    }

    fn generate(
        &self,
        _inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let data = SubdivisionAlgorithmData {
            spec: SubdivisionAlgorithmSpec::Voronoi {
                cell_count: get_i64(params, "cell_count", 6).clamp(2, 32) as u32,
                lloyd_relaxation: get_i64(params, "lloyd_relaxation", 2).clamp(0, 5) as u32,
            },
            tags: vec!["voronoi".to_string()],
        };
        let mut out = PortMap::new();
        out.insert_single("algorithm", PortData::SubdivisionAlgorithm(Arc::new(data)));
        Ok(out)
    }
}

// =============================================================================
// 4. Generalized Polygon Subdivider (`com.da.util.polygon_subdivide`)
// =============================================================================

pub struct PolygonSubdivideGenerator;

impl Generator for PolygonSubdivideGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.polygon_subdivide".to_string(),
            version: "0.1.0".to_string(),
            name: "Polygon Subdivider".to_string(),
            category: "Utilities/Polygon".to_string(),
            description: Some(
                "Generalized 2D polygon subdivider driven by a pluggable SubdivisionAlgorithm input; outputs child lots, an edge_graph (Graph), edge_mask, centers, and optional preview geometry."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![
                InputPortSpec {
                    name: "polygon".to_string(),
                    port_type: PortType::Polygon2D,
                    required: true,
                    cardinality: PortCardinality::Many,
                    description: Some("Parent Polygon2D parcel(s) to subdivide".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "algorithm".to_string(),
                    port_type: PortType::SubdivisionAlgorithm,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("SubdivisionAlgorithm node (or choose default strategy inline when unconnected)".to_string()),
                    default_param: Some(param_enum(
                        "algorithm",
                        "Algorithm",
                        "bsp",
                        &["bsp", "grid", "perimeter", "voronoi"],
                        "Subdivision",
                        None,
                    )),
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "exclusion_mask".to_string(),
                    port_type: PortType::Polygon2D,
                    required: false,
                    cardinality: PortCardinality::Many,
                    description: Some("Optional keep-out polygons whose overlapping child lots are skipped".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
            ],
            outputs: vec![
                OutputPortSpec {
                    name: "lots".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("All subdivided child lot polygons (array)".to_string()),
                },
                OutputPortSpec {
                    name: "lot_0".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Convenience slot: 1st emitted child lot".to_string()),
                },
                OutputPortSpec {
                    name: "lot_1".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Convenience slot: 2nd emitted child lot".to_string()),
                },
                OutputPortSpec {
                    name: "lot_2".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Convenience slot: 3rd emitted child lot".to_string()),
                },
                OutputPortSpec {
                    name: "lot_3".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Convenience slot: 4th emitted child lot".to_string()),
                },
                OutputPortSpec {
                    name: "edge_graph".to_string(),
                    port_type: PortType::Graph,
                    description: Some("Topological subdivision edge graph (perimeter & interior edges)".to_string()),
                },
                OutputPortSpec {
                    name: "edge_mask".to_string(),
                    port_type: PortType::Polygon2D,
                    description: Some("Parent boundary mask for downstream clearing/exclusion".to_string()),
                },
                OutputPortSpec {
                    name: "centers".to_string(),
                    port_type: PortType::PointCloud,
                    description: Some("Centroids of every subdivided parcel".to_string()),
                },
                OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: Some("Lightweight 3D parcel pad preview visualization".to_string()),
                },
            ],
            parameters: vec![
                param_float("outer_margin", "Outer Margin Inset", 2.0, 0.0, 20.0, 0.5, Some("meters"), "Subdivision", None)
                    .as_advanced(),
                param_float("edge_gap", "Edge Gap Between Lots", 3.0, 0.0, 24.0, 0.5, Some("meters"), "Subdivision", None),
                param_float("min_area", "Min Child Lot Area", 80.0, 4.0, 5000.0, 10.0, Some("m2"), "Cleanup", None)
                    .as_advanced(),
                param_int("max_lots", "Max Lots", 24, 1, 128, "Cleanup", None).as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let outer_margin = get_f32(params, "outer_margin", 2.0).max(0.0);
        let edge_gap = get_f32(params, "edge_gap", 3.0).max(0.0);
        let min_area = get_f32(params, "min_area", 80.0).max(1.0);
        let max_lots = get_i64(params, "max_lots", 24).clamp(1, 128) as usize;

        let algo = inputs
            .get_subdivision_algorithm("algorithm")
            .map(|a| a.spec.clone())
            .unwrap_or_default();
        let exclusions = inputs.get_polygons("exclusion_mask");

        let mut rng = ctx.seed.derive_str("subdivide").into_rng();
        let mut all_lots: Vec<Polygon2DData> = Vec::new();
        let mut combined_edges = GraphData::new(format!("{}_edge_graph", ctx.node_id));
        combined_edges
            .metadata
            .insert("kind".to_string(), "subdivision_edges".to_string());
        let mut first_parent_poly: Option<Polygon2DData> = None;

        for parent in inputs.get_polygons("polygon") {
            if parent.points.len() < 3 {
                continue;
            }
            if first_parent_poly.is_none() {
                first_parent_poly = Some((**parent).clone());
            }
            let ccw_parent = ensure_ccw_xz(&parent.points);
            let inner = if outer_margin > 0.05 {
                ensure_ccw_xz(&inset_polygon_2d(&ccw_parent, outer_margin))
            } else {
                ccw_parent.clone()
            };
            if signed_area_xz(&inner) < min_area {
                continue;
            }

            let raw_cells = match &algo {
                SubdivisionAlgorithmSpec::Grid {
                    mode,
                    rows,
                    cols,
                    target_width,
                    target_depth,
                    jitter,
                    merge_chance,
                } => subdivide_grid(
                    &inner,
                    mode,
                    *rows,
                    *cols,
                    *target_width,
                    *target_depth,
                    *jitter,
                    *merge_chance,
                    &mut rng,
                ),
                SubdivisionAlgorithmSpec::Bsp {
                    min_width,
                    min_area: bsp_min_area,
                    max_depth,
                    split_ratio_min,
                    split_ratio_max,
                    prefer_longest_axis,
                } => subdivide_bsp(
                    &inner,
                    *min_width,
                    bsp_min_area.max(min_area),
                    *max_depth,
                    *split_ratio_min,
                    *split_ratio_max,
                    *prefer_longest_axis,
                    &mut rng,
                ),
                SubdivisionAlgorithmSpec::Perimeter {
                    lot_width_min,
                    lot_width_max,
                    lot_depth,
                    emit_courtyard,
                    courtyard_inset,
                } => subdivide_perimeter(
                    &inner,
                    *lot_width_min,
                    *lot_width_max,
                    *lot_depth,
                    *emit_courtyard,
                    *courtyard_inset,
                    &mut rng,
                ),
                SubdivisionAlgorithmSpec::Voronoi {
                    cell_count,
                    lloyd_relaxation,
                } => subdivide_voronoi(&inner, *cell_count, *lloyd_relaxation, &mut rng),
            };

            // Build pre-gap edge graph so shared internal edges weld cleanly!
            let raw_as_data: Vec<Polygon2DData> = raw_cells
                .iter()
                .map(|(pts, tags)| Polygon2DData::new(pts.clone()).with_tags(tags.clone()))
                .collect();
            let local_graph = subdivision_to_edge_graph(
                format!("{}_local_edges", ctx.node_id),
                &ccw_parent,
                &raw_as_data,
            );
            let v_base = combined_edges.vertices.len() as u32;
            combined_edges.vertices.extend(local_graph.vertices);
            for mut e in local_graph.edges {
                e.from += v_base;
                e.to += v_base;
                combined_edges.edges.push(e);
            }

            // Apply edge_gap inset, filter slivers & exclusion masks, inherit parent tags + lot tags.
            let half_gap = edge_gap * 0.5;
            for (cell_pts, mut cell_tags) in raw_cells {
                if all_lots.len() >= max_lots {
                    break;
                }
                let final_pts = if half_gap > 0.05 {
                    ensure_ccw_xz(&inset_polygon_2d(&cell_pts, half_gap))
                } else {
                    ensure_ccw_xz(&cell_pts)
                };
                if final_pts.len() < 3 || signed_area_xz(&final_pts) < min_area {
                    continue;
                }
                let centroid = polygon_centroid_2d(&final_pts);
                if exclusions
                    .iter()
                    .any(|ex| point_in_polygon_2d(centroid, &ex.points))
                {
                    continue;
                }
                for pt in &parent.tags {
                    if !cell_tags.iter().any(|t| t == pt) {
                        cell_tags.push(pt.clone());
                    }
                }
                if !cell_tags.iter().any(|t| t == "lot") {
                    cell_tags.push("lot".to_string());
                }
                all_lots.push(Polygon2DData::new(final_pts).with_tags(cell_tags));
            }
        }

        // Build parcel centroids PointCloud + lightweight preview SceneIr pads.
        let mut centers = PointCloudData {
            id: format!("{}_centers", ctx.node_id),
            ..Default::default()
        };
        let mut scene = SceneIr::new();
        let mat_lot = scene.add_material(MaterialDef {
            slot_name: "subdivide_lot_pad".to_string(),
            base_color: [0.34, 0.44, 0.56, 1.0],
            roughness: 0.78,
            ..Default::default()
        });
        let mat_court = scene.add_material(MaterialDef {
            slot_name: "subdivide_courtyard".to_string(),
            base_color: [0.28, 0.52, 0.30, 1.0],
            roughness: 0.85,
            ..Default::default()
        });
        let mut pad_meshes = Vec::new();
        for (idx, lot) in all_lots.iter().enumerate() {
            let c = polygon_centroid_2d(&lot.points);
            centers.positions.push([c[0], 0.0, c[1]]);
            centers.normals.push([0.0, 1.0, 0.0]);
            centers.scales.push([1.0, 1.0, 1.0]);
            let is_court = lot.tags.iter().any(|t| t == "courtyard");
            let mat = if is_court { mat_court } else { mat_lot };
            pad_meshes.push(loft_polygon_ring(
                format!("lot_pad_{idx}"),
                &lot.points,
                &lot.points,
                0.0,
                if is_court { 0.25 } else { 0.45 },
                mat,
                Some(mat),
                None,
            ));
        }
        if !pad_meshes.is_empty() {
            let refs: Vec<&da_ir::MeshData> = pad_meshes.iter().collect();
            let merged = merge_meshes(format!("{}_pads", ctx.node_id), &refs);
            let midx = scene.add_mesh(merged);
            scene.add_node(SceneNode {
                id: format!("{}_lots_preview", ctx.node_id),
                parent: None,
                name: "SubdividedLots".to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::Mesh(midx),
                tags: BTreeMap::from([("role".to_string(), "subdivision_preview".to_string())]),
                sockets: Vec::new(),
            });
        }
        scene.finalize();

        let mut out = PortMap::new();
        for (idx, lot) in all_lots.iter().enumerate() {
            let arc = Arc::new(lot.clone());
            out.push("lots", PortData::Polygon2D(arc.clone()));
            if idx < 4 {
                out.insert_single(format!("lot_{idx}"), PortData::Polygon2D(arc));
            }
        }
        out.insert_single("edge_graph", PortData::Graph(Arc::new(combined_edges)));
        if let Some(edge_mask) = first_parent_poly {
            out.insert_single("edge_mask", PortData::Polygon2D(Arc::new(edge_mask)));
        }
        out.insert_single("centers", PortData::PointCloud(Arc::new(centers)));
        out.insert_single("scene", PortData::SceneIr(Arc::new(scene)));
        Ok(out)
    }
}

// =============================================================================
// Subdivision Geometry Algorithms (2D Half-Plane Clipping, Grid, BSP, Perimeter, Voronoi)
// =============================================================================

/// Clips a CCW XZ polygon against a half-plane `(p - origin) . normal >= 0` (Sutherland-Hodgman).
fn clip_polygon_half_plane(poly: &[[f32; 2]], origin: [f32; 2], normal: [f32; 2]) -> Vec<[f32; 2]> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let eval = |p: [f32; 2]| (p[0] - origin[0]) * normal[0] + (p[1] - origin[1]) * normal[1];
    let mut out = Vec::with_capacity(poly.len() + 2);
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let da = eval(a);
        let db = eval(b);
        let in_a = da >= -1e-5;
        let in_b = db >= -1e-5;
        if in_a && in_b {
            out.push(b);
        } else if in_a && !in_b {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        } else if !in_a && in_b {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            out.push(b);
        }
    }
    if out.len() >= 3 {
        ensure_ccw_xz(&out)
    } else {
        Vec::new()
    }
}

/// Clips a polygon to an OBB sub-rectangle `[u0..u1] x [v0..v1]` in `frame` coordinates.
fn clip_polygon_to_obb_rect(
    poly: &[[f32; 2]],
    frame: &OrientedFrame2D,
    u0: f32,
    u1: f32,
    v0: f32,
    v1: f32,
) -> Vec<[f32; 2]> {
    let mut cur = poly.to_vec();
    cur = clip_polygon_half_plane(&cur, frame.to_world(u0, v0), frame.axis_u);
    cur = clip_polygon_half_plane(&cur, frame.to_world(u1, v0), [-frame.axis_u[0], -frame.axis_u[1]]);
    cur = clip_polygon_half_plane(&cur, frame.to_world(u0, v0), frame.axis_v);
    cur = clip_polygon_half_plane(&cur, frame.to_world(u0, v1), [-frame.axis_v[0], -frame.axis_v[1]]);
    cur
}

#[allow(clippy::too_many_arguments)]
fn subdivide_grid(
    poly: &[[f32; 2]],
    mode: &str,
    rows: u32,
    cols: u32,
    target_w: f32,
    target_d: f32,
    jitter: f32,
    merge_chance: f32,
    rng: &mut impl Rng,
) -> Vec<(Vec<[f32; 2]>, Vec<String>)> {
    let frame = oriented_frame_2d(poly);
    let nu = if mode == "target_size" {
        (frame.width_u() / target_w.max(4.0)).round().clamp(1.0, 12.0) as usize
    } else {
        cols.clamp(1, 12) as usize
    };
    let nv = if mode == "target_size" {
        (frame.depth_v() / target_d.max(4.0)).round().clamp(1.0, 12.0) as usize
    } else {
        rows.clamp(1, 12) as usize
    };

    let mut us = Vec::with_capacity(nu + 1);
    for i in 0..=nu {
        let base = frame.min_u + (frame.width_u() * i as f32) / nu as f32;
        let j = if i > 0 && i < nu && jitter > 0.0 {
            rng.gen_range(-jitter..jitter) * (frame.width_u() / nu as f32)
        } else {
            0.0
        };
        us.push(base + j);
    }
    let mut vs = Vec::with_capacity(nv + 1);
    for j in 0..=nv {
        let base = frame.min_v + (frame.depth_v() * j as f32) / nv as f32;
        let jit = if j > 0 && j < nv && jitter > 0.0 {
            rng.gen_range(-jitter..jitter) * (frame.depth_v() / nv as f32)
        } else {
            0.0
        };
        vs.push(base + jit);
    }

    let mut visited = vec![vec![false; nv]; nu];
    let mut out = Vec::new();
    for iu in 0..nu {
        for iv in 0..nv {
            if visited[iu][iv] {
                continue;
            }
            visited[iu][iv] = true;
            let mut u_end = iu + 1;
            if merge_chance > 0.0
                && iu + 1 < nu
                && !visited[iu + 1][iv]
                && rng.gen_bool(merge_chance as f64)
            {
                visited[iu + 1][iv] = true;
                u_end = iu + 2;
            }
            let clipped = clip_polygon_to_obb_rect(poly, &frame, us[iu], us[u_end], vs[iv], vs[iv + 1]);
            if clipped.len() >= 3 {
                let is_perim = iu == 0 || u_end == nu || iv == 0 || iv + 1 == nv;
                let tag = if is_perim { "perimeter_lot" } else { "interior_lot" };
                out.push((clipped, vec!["grid".to_string(), tag.to_string()]));
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn subdivide_bsp(
    poly: &[[f32; 2]],
    min_width: f32,
    min_area: f32,
    max_depth: u32,
    ratio_min: f32,
    ratio_max: f32,
    prefer_longest: bool,
    rng: &mut impl Rng,
) -> Vec<(Vec<[f32; 2]>, Vec<String>)> {
    let mut out = Vec::new();
    let mut stack: Vec<(Vec<[f32; 2]>, u32)> = vec![(poly.to_vec(), 0)];

    while let Some((cur, depth)) = stack.pop() {
        let area = signed_area_xz(&cur);
        let frame = oriented_frame_2d(&cur);
        let w = frame.width_u();
        let d = frame.depth_v();

        let can_split_u = w >= min_width * 2.0;
        let can_split_v = d >= min_width * 2.0;
        if depth >= max_depth || area < min_area * 2.0 || (!can_split_u && !can_split_v) {
            out.push((cur, vec!["bsp".to_string(), "perimeter_lot".to_string()]));
            continue;
        }

        let split_u = if can_split_u && can_split_v {
            if prefer_longest {
                w >= d
            } else {
                rng.gen_bool(0.5)
            }
        } else {
            can_split_u
        };

        let t = rng.gen_range(ratio_min..=ratio_max);
        let (a, b) = if split_u {
            let cut_u = frame.min_u + w * t;
            let origin = frame.to_world(cut_u, frame.min_v);
            let p1 = clip_polygon_half_plane(&cur, origin, [-frame.axis_u[0], -frame.axis_u[1]]);
            let p2 = clip_polygon_half_plane(&cur, origin, frame.axis_u);
            (p1, p2)
        } else {
            let cut_v = frame.min_v + d * t;
            let origin = frame.to_world(frame.min_u, cut_v);
            let p1 = clip_polygon_half_plane(&cur, origin, [-frame.axis_v[0], -frame.axis_v[1]]);
            let p2 = clip_polygon_half_plane(&cur, origin, frame.axis_v);
            (p1, p2)
        };

        if a.len() >= 3 && b.len() >= 3 && signed_area_xz(&a) >= min_area && signed_area_xz(&b) >= min_area {
            stack.push((b, depth + 1));
            stack.push((a, depth + 1));
        } else {
            out.push((cur, vec!["bsp".to_string(), "perimeter_lot".to_string()]));
        }
    }
    out
}

fn subdivide_perimeter(
    poly: &[[f32; 2]],
    lot_w_min: f32,
    lot_w_max: f32,
    lot_depth: f32,
    emit_courtyard: bool,
    courtyard_inset: f32,
    rng: &mut impl Rng,
) -> Vec<(Vec<[f32; 2]>, Vec<String>)> {
    let frame = oriented_frame_2d(poly);
    let w = frame.width_u();
    let d = frame.depth_v();
    let eff_depth = lot_depth.min(w.min(d) * 0.38).max(5.0);

    let mut out = Vec::new();
    let u0 = frame.min_u;
    let u1 = frame.max_u;
    let v0 = frame.min_v;
    let v1 = frame.max_v;

    // Helper to slice a horizontal strip along U into random widths within [lot_w_min, lot_w_max].
    let mut slice_u_strip = |va: f32, vb: f32, ua: f32, ub: f32| {
        let mut cursor = ua;
        while cursor + 1.0 < ub {
            let rem = ub - cursor;
            let step = if rem <= lot_w_max {
                rem
            } else {
                rng.gen_range(lot_w_min..=lot_w_max).min(rem - lot_w_min * 0.5).max(lot_w_min * 0.5)
            };
            let next_u = (cursor + step).min(ub);
            let clipped = clip_polygon_to_obb_rect(poly, &frame, cursor, next_u, va, vb);
            if clipped.len() >= 3 {
                out.push((clipped, vec!["perimeter".to_string(), "perimeter_lot".to_string()]));
            }
            cursor = next_u;
        }
    };

    // Front (-v) and Back (+v) perimeter strips.
    slice_u_strip(v0, v0 + eff_depth, u0, u1);
    slice_u_strip(v1 - eff_depth, v1, u0, u1);

    // Left (-u) and Right (+u) middle strips between front & back bands.
    let v_mid0 = v0 + eff_depth;
    let v_mid1 = v1 - eff_depth;
    if v_mid1 - v_mid0 > 6.0 {
        for &(ua, ub) in &[(u0, u0 + eff_depth), (u1 - eff_depth, u1)] {
            let mut cursor = v_mid0;
            while cursor + 1.0 < v_mid1 {
                let rem = v_mid1 - cursor;
                let step = if rem <= lot_w_max {
                    rem
                } else {
                    rng.gen_range(lot_w_min..=lot_w_max).min(rem - lot_w_min * 0.5).max(lot_w_min * 0.5)
                };
                let next_v = (cursor + step).min(v_mid1);
                let clipped = clip_polygon_to_obb_rect(poly, &frame, ua, ub, cursor, next_v);
                if clipped.len() >= 3 {
                    out.push((clipped, vec!["perimeter".to_string(), "perimeter_lot".to_string()]));
                }
                cursor = next_v;
            }
        }
    }

    // Optional central courtyard parcel.
    if emit_courtyard && (u1 - u0) > eff_depth * 2.2 && (v1 - v0) > eff_depth * 2.2 {
        let inset = eff_depth + courtyard_inset;
        let court = clip_polygon_to_obb_rect(poly, &frame, u0 + inset, u1 - inset, v0 + inset, v1 - inset);
        if court.len() >= 3 {
            out.push((court, vec!["perimeter".to_string(), "courtyard".to_string()]));
        }
    }

    out
}

fn subdivide_voronoi(
    poly: &[[f32; 2]],
    cell_count: u32,
    lloyd_passes: u32,
    rng: &mut impl Rng,
) -> Vec<(Vec<[f32; 2]>, Vec<String>)> {
    let frame = oriented_frame_2d(poly);
    let target = cell_count.clamp(2, 32) as usize;
    let mut seeds: Vec<[f32; 2]> = Vec::with_capacity(target);

    for _ in 0..(target * 25) {
        if seeds.len() >= target {
            break;
        }
        let u = rng.gen_range(frame.min_u..frame.max_u);
        let v = rng.gen_range(frame.min_v..frame.max_v);
        let p = frame.to_world(u, v);
        if point_in_polygon_2d(p, poly) {
            seeds.push(p);
        }
    }
    if seeds.len() < 2 {
        return vec![(poly.to_vec(), vec!["voronoi".to_string()])];
    }

    let build_cells = |pts: &[[f32; 2]]| -> Vec<Vec<[f32; 2]>> {
        let mut cells = Vec::with_capacity(pts.len());
        for (i, &si) in pts.iter().enumerate() {
            let mut cell = poly.to_vec();
            for (j, &sj) in pts.iter().enumerate() {
                if i == j || cell.len() < 3 {
                    continue;
                }
                // Half-plane of points closer to `si` than `sj`.
                let mid = [0.5 * (si[0] + sj[0]), 0.5 * (si[1] + sj[1])];
                let normal = [si[0] - sj[0], si[1] - sj[1]];
                cell = clip_polygon_half_plane(&cell, mid, normal);
            }
            cells.push(cell);
        }
        cells
    };

    let mut cells = build_cells(&seeds);
    for _ in 0..lloyd_passes.min(5) {
        for (i, cell) in cells.iter().enumerate() {
            if cell.len() >= 3 {
                seeds[i] = polygon_centroid_2d(cell);
            }
        }
        cells = build_cells(&seeds);
    }

    cells
        .into_iter()
        .filter(|c| c.len() >= 3)
        .map(|c| (c, vec!["voronoi".to_string(), "interior_lot".to_string()]))
        .collect()
}
