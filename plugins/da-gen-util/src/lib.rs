//! First-party Utility & Compositional Strategy Nodes (`com.da.util.*` & `com.da.algo.subdivide.*`).
//!
//! Implements Phase U1 of Digital Alchemy's Utility Nodes Plan:
//! - Polymorphic Tagging: `Tagger`, `Tag Extractor`, `Tag Filter`, `Select by Tag`
//! - Flow Control: `Random Chooser`, `Index Switch`
//! - Scene & Terrain Composition: `Scene Merge`, `Scene Transform / Snap`, `Terrain Flatten / Grade Pad`
//! - 2D Polygons, Edge Graphs & Generalized Subdivision: `Polygon Primitive`, `Polygon Buffer / Offset`,
//!   `Polygon Subdivider`, plus pluggable `SubdivisionAlgorithm` strategy nodes (`Grid`, `Recursive BSP`,
//!   `Perimeter Block`, and `Voronoi Cells`).

pub mod params;
pub mod polygon_ops;
pub mod scene_ops;
pub mod skyscraper_styles;
pub mod tagging;
pub mod values;

use std::sync::Arc;

use da_core::Generator;

pub use polygon_ops::{
    PolygonOffsetGenerator, PolygonShapeGenerator, PolygonSubdivideGenerator,
    SubdivideBspAlgoGenerator, SubdivideGridAlgoGenerator, SubdividePerimeterAlgoGenerator,
    SubdivideVoronoiAlgoGenerator,
};
pub use scene_ops::{SceneMergeGenerator, SceneTransformGenerator, TerrainFlattenGenerator};
pub use skyscraper_styles::skyscraper_style_generators;
pub use tagging::{
    IndexSwitchGenerator, RandomChooserGenerator, SelectByTagGenerator, TagExtractorGenerator,
    TagFilterGenerator, TaggerGenerator,
};
pub use values::{
    BoolValueGenerator, FloatValueGenerator, IntValueGenerator, StringValueGenerator,
    TagListValueGenerator,
};

/// Returns all Phase U1 utility, value, subdivision algorithm, and skyscraper style generators ready to register on `PluginRegistry`.
pub fn utility_generators() -> Vec<Arc<dyn Generator>> {
    let mut gens: Vec<Arc<dyn Generator>> = vec![
        // Tagging
        Arc::new(TaggerGenerator),
        Arc::new(TagExtractorGenerator),
        Arc::new(TagFilterGenerator),
        Arc::new(SelectByTagGenerator),
        Arc::new(TagListValueGenerator),
        // Primitive Value Inputs
        Arc::new(IntValueGenerator),
        Arc::new(FloatValueGenerator),
        Arc::new(StringValueGenerator),
        Arc::new(BoolValueGenerator),
        // Flow Control
        Arc::new(RandomChooserGenerator),
        Arc::new(IndexSwitchGenerator),
        // Scene & Terrain
        Arc::new(SceneMergeGenerator),
        Arc::new(SceneTransformGenerator),
        Arc::new(TerrainFlattenGenerator),
        // Polygon & Generalized Subdivider
        Arc::new(PolygonShapeGenerator),
        Arc::new(PolygonOffsetGenerator),
        Arc::new(PolygonSubdivideGenerator),
        // Pluggable Subdivision Algorithms
        Arc::new(SubdivideGridAlgoGenerator),
        Arc::new(SubdivideBspAlgoGenerator),
        Arc::new(SubdividePerimeterAlgoGenerator),
        Arc::new(SubdivideVoronoiAlgoGenerator),
    ];
    gens.extend(skyscraper_style_generators());
    gens
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use da_core::{CancelToken, ExecutionContext, PortData, PortMap};
    use da_ir::{HeightfieldData, Polygon2DData, SceneIr};
    use da_schema::ParamValue;
    use da_stdlib::{SeedStream, rect_polygon_2d};

    fn test_ctx(name: &str, seed: u64) -> ExecutionContext {
        ExecutionContext {
            node_id: name.to_string(),
            seed: SeedStream::from_u64(seed),
            lod: 0,
            cancel: CancelToken::new(),
            progress: None,
        }
    }

    #[test]
    fn tagging_suite_tags_extracts_filters_and_selects_polymorphically() {
        let p_summit = PortData::Polygon2D(Arc::new(
            Polygon2DData::new(rect_polygon_2d([0.0, 0.0], 20.0, 20.0)),
        ));
        let p_harbor = PortData::Polygon2D(Arc::new(
            Polygon2DData::new(rect_polygon_2d([40.0, 0.0], 20.0, 20.0)),
        ));

        // 1. Tagger attaches tags cleanly.
        let mut t_in1 = PortMap::new();
        t_in1.insert_single("items", p_summit);
        let tagged1 = TaggerGenerator
            .generate(
                &t_in1,
                &BTreeMap::from([("tags".to_string(), ParamValue::String("summit, flat".to_string()))]),
                &test_ctx("tag1", 1),
            )
            .unwrap();
        let summit_item = tagged1.get_single("items").unwrap().clone();
        assert_eq!(summit_item.tags(), &["summit", "flat"]);

        let mut t_in2 = PortMap::new();
        t_in2.insert_single("items", p_harbor);
        let tagged2 = TaggerGenerator
            .generate(
                &t_in2,
                &BTreeMap::from([("tags".to_string(), ParamValue::String("harbor, flat".to_string()))]),
                &test_ctx("tag2", 2),
            )
            .unwrap();
        let harbor_item = tagged2.get_single("items").unwrap().clone();

        // 2. Tag Extractor returns TagList.
        let mut ex_in = PortMap::new();
        ex_in.insert_single("item", summit_item.clone());
        let extracted = TagExtractorGenerator
            .generate(&ex_in, &BTreeMap::new(), &test_ctx("ext", 3))
            .unwrap();
        let tag_list = extracted.get_tag_list("tags").unwrap();
        assert_eq!(tag_list.as_slice(), &["summit", "flat"]);

        // 3. Tag Filter splits array into matched and unmatched.
        let mut f_in = PortMap::new();
        f_in.push("items", summit_item.clone());
        f_in.push("items", harbor_item.clone());
        let filtered = TagFilterGenerator
            .generate(
                &f_in,
                &BTreeMap::from([
                    ("include_tags".to_string(), ParamValue::String("summit".to_string())),
                    ("match_mode".to_string(), ParamValue::String("any".to_string())),
                ]),
                &test_ctx("flt", 4),
            )
            .unwrap();
        assert_eq!(filtered.get_all("matched").len(), 1);
        assert_eq!(filtered.get_all("unmatched").len(), 1);

        // 4. Select by Tag (tag_match = all, select_mode = any) picks exact summit match.
        let mut s_in = PortMap::new();
        s_in.push("items", summit_item);
        s_in.push("items", harbor_item);
        s_in.insert_single("tags", PortData::TagList(tag_list.clone()));
        let selected = SelectByTagGenerator
            .generate(
                &s_in,
                &BTreeMap::from([
                    ("tag_match".to_string(), ParamValue::String("all".to_string())),
                    ("select_mode".to_string(), ParamValue::String("any".to_string())),
                ]),
                &test_ctx("sel", 5),
            )
            .unwrap();
        assert_eq!(selected.get_all("selected").len(), 1);
        assert_eq!(selected.get_all("selected")[0].tags(), &["summit", "flat"]);
        assert_eq!(selected.get_all("unmatched").len(), 1);
    }

    #[test]
    fn random_chooser_and_index_switch_work_across_seeds() {
        let mut inp = PortMap::new();
        for i in 0..4 {
            let mut s = SceneIr::new();
            s.tags = vec![format!("opt_{i}")];
            inp.push("options", PortData::SceneIr(Arc::new(s)));
        }

        let sw = IndexSwitchGenerator
            .generate(
                &inp,
                &BTreeMap::from([("index".to_string(), ParamValue::Int(2))]),
                &test_ctx("sw", 1),
            )
            .unwrap();
        assert_eq!(sw.get_single("selected").unwrap().tags(), &["opt_2"]);

        let mut seen = std::collections::BTreeSet::new();
        for seed in 1..=20u64 {
            let ch = RandomChooserGenerator
                .generate(&inp, &BTreeMap::new(), &test_ctx("ch", seed))
                .unwrap();
            seen.insert(ch.get_single("selected").unwrap().tags()[0].clone());
        }
        assert!(seen.len() >= 3, "Expected Random Chooser to vary across seeds, got {seen:?}");
    }

    #[test]
    fn polygon_offset_and_subdivider_support_all_four_algorithms_and_emit_edge_graphs() {
        let block = PolygonShapeGenerator
            .generate(
                &PortMap::new(),
                &BTreeMap::from([
                    ("width".to_string(), ParamValue::Float(120.0)),
                    ("depth".to_string(), ParamValue::Float(96.0)),
                ]),
                &test_ctx("shape", 10),
            )
            .unwrap();
        let parent_poly = block.get_single("polygon").unwrap().clone();

        // Polygon Buffer / Offset emits both buffered polygon and edge_graph.
        let mut off_in = PortMap::new();
        off_in.insert_single("polygon", parent_poly.clone());
        let offset = PolygonOffsetGenerator
            .generate(
                &off_in,
                &BTreeMap::from([("offset_distance".to_string(), ParamValue::Float(4.0))]),
                &test_ctx("offset", 11),
            )
            .unwrap();
        let off_graph = offset.get_graph("edge_graph").unwrap();
        off_graph.validate().unwrap();
        assert_eq!(off_graph.edges.len(), 4);

        // Test all 4 pluggable SubdivisionAlgorithm nodes wired into Polygon Subdivider!
        let algo_nodes: Vec<(&str, Arc<dyn Generator>)> = vec![
            ("grid", Arc::new(SubdivideGridAlgoGenerator)),
            ("bsp", Arc::new(SubdivideBspAlgoGenerator)),
            ("perimeter", Arc::new(SubdividePerimeterAlgoGenerator)),
            ("voronoi", Arc::new(SubdivideVoronoiAlgoGenerator)),
        ];
        for (name, algo_gen) in algo_nodes {
            let algo_out = algo_gen
                .generate(&PortMap::new(), &BTreeMap::new(), &test_ctx(name, 20))
                .unwrap();
            let mut sub_in = PortMap::new();
            sub_in.insert_single("polygon", parent_poly.clone());
            sub_in.insert_single("algorithm", algo_out.get_single("algorithm").unwrap().clone());

            let res = PolygonSubdivideGenerator
                .generate(&sub_in, &BTreeMap::new(), &test_ctx(&format!("sub_{name}"), 30))
                .unwrap();
            let lots = res.get_polygons("lots");
            assert!(lots.len() >= 2, "Expected >=2 lots for algorithm {name}, got {}", lots.len());
            assert!(res.get_polygon("lot_0").is_some());
            let eg = res.get_graph("edge_graph").unwrap();
            eg.validate().unwrap();
            assert!(
                eg.edges.len() > 4,
                "Expected welded perimeter + interior edges for {name}, got {}",
                eg.edges.len()
            );
        }
    }

    #[test]
    fn terrain_flatten_grades_flat_pad_into_sloped_heightfield() {
        let mut heights = Vec::with_capacity(17 * 17);
        for iz in 0..17 {
            for ix in 0..17 {
                heights.push((ix as f32 + iz as f32) * 0.5);
            }
        }
        let hf = Arc::new(HeightfieldData {
            id: "slope".to_string(),
            width: 17,
            depth: 17,
            world_size_xz: [64.0, 64.0],
            origin: [0.0, 0.0, 0.0],
            heights,
            masks: BTreeMap::new(),
            tags: Vec::new(),
        });
        let pad = Arc::new(Polygon2DData::new(rect_polygon_2d([32.0, 32.0], 16.0, 16.0)));

        let mut inp = PortMap::new();
        inp.insert_single("terrain", PortData::Heightfield(hf));
        inp.insert_single("footprints", PortData::Polygon2D(pad));

        let res = TerrainFlattenGenerator
            .generate(
                &inp,
                &BTreeMap::from([
                    ("elevation_mode".to_string(), ParamValue::String("fixed".to_string())),
                    ("elevation_offset".to_string(), ParamValue::Float(10.0)),
                ]),
                &test_ctx("flat", 99),
            )
            .unwrap();
        let graded = res.get_heightfield("heightfield").unwrap();
        assert!((graded.sample_height(32.0, 32.0) - 10.0).abs() < 1e-3);
        assert!((graded.sample_height(28.0, 36.0) - 10.0).abs() < 1e-3);
    }

    #[test]
    fn comfyui_wired_param_overrides_default_and_unconnected_input_synthesizes_default() {
        use da_core::{CancelToken, DaEngine};
        use da_schema::{EdgeSource, GraphDocument, GraphEdge, GraphNode, NodePortRef};

        let mut engine = DaEngine::with_builtins();
        for g in utility_generators() {
            engine.registry_mut().register(g);
        }

        // Wire IntValue(120) -> PolygonPrimitive.width (Int -> Float widening!),
        // and leave PolygonSubdivider.algorithm unconnected with inline default "grid".
        let graph = GraphDocument {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            graph_id: "comfy_inputs_test".to_string(),
            name: "ComfyUI Inputs Test".to_string(),
            description: None,
            seed: 42,
            exposed_parameters: vec![],
            host_bindings: Default::default(),
            nodes: vec![
                GraphNode {
                    id: "w_val".to_string(),
                    generator: "com.da.util.value_int".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::from([("value".to_string(), ParamValue::Int(120))]),
                    ui: None,
                },
                GraphNode {
                    id: "poly".to_string(),
                    generator: "com.da.util.polygon_shape".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::from([
                        ("width".to_string(), ParamValue::Float(20.0)),
                        ("depth".to_string(), ParamValue::Float(80.0)),
                    ]),
                    ui: None,
                },
                GraphNode {
                    id: "sub".to_string(),
                    generator: "com.da.util.polygon_subdivide".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::from([(
                        "algorithm".to_string(),
                        ParamValue::String("grid".to_string()),
                    )]),
                    ui: None,
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".to_string(),
                    from: EdgeSource::NodePort(NodePortRef {
                        node: "w_val".to_string(),
                        port: "value".to_string(),
                    }),
                    to: NodePortRef {
                        node: "poly".to_string(),
                        port: "width".to_string(),
                    },
                    ui: None,
                },
                GraphEdge {
                    id: "e2".to_string(),
                    from: EdgeSource::NodePort(NodePortRef {
                        node: "poly".to_string(),
                        port: "polygon".to_string(),
                    }),
                    to: NodePortRef {
                        node: "sub".to_string(),
                        port: "polygon".to_string(),
                    },
                    ui: None,
                },
            ],
            outputs: vec![],
            groups: vec![],
            metadata: BTreeMap::new(),
        };

        let diags = engine.validate(&graph);
        assert!(diags.is_empty(), "Unexpected validation diagnostics: {diags:?}");

        let out = engine
            .execute_graph(&graph, &BTreeMap::new(), 0, CancelToken::new(), None)
            .unwrap();
        let poly = out.node_outputs["poly"].get_polygon("polygon").unwrap();
        let min_x = poly.points.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let max_x = poly.points.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            ((max_x - min_x) - 120.0).abs() < 1e-2,
            "Expected wired width=120 to override default 20, got span {}",
            max_x - min_x
        );

        let lots = out.node_outputs["sub"].get_polygons("lots");
        assert_eq!(lots.len(), 4, "Default inline 'grid' (2x2) should emit 4 lots");
        assert!(lots[0].tags.iter().any(|t| t == "grid"));
    }

    #[test]
    fn skyscraper_style_nodes_emit_valid_custom_payloads_for_chooser() {
        let style_gens = skyscraper_style_generators();
        assert_eq!(style_gens.len(), 15, "Expected 6 profiles + 4 facades + 5 crowns");

        let mut chooser_in = PortMap::new();
        for g in &style_gens {
            let m = g.manifest();
            let out_port = &m.outputs[0].name;
            let res = g
                .generate(&PortMap::new(), &BTreeMap::new(), &test_ctx(&m.id, 1))
                .unwrap();
            let payload = res.get_single(out_port).unwrap();
            let PortData::Custom { mime, bytes, tags } = payload else {
                panic!("Expected Custom payload from {}", m.id);
            };
            assert!(mime.starts_with("da.skyscraper."));
            assert!(!tags.is_empty());
            let parsed: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            assert!(parsed.get("style").and_then(|v| v.as_str()).is_some());
            if out_port == "profile" {
                chooser_in.push("options", payload.clone());
            }
        }

        let mut seen = std::collections::BTreeSet::new();
        for s in 1..=20u64 {
            let picked = RandomChooserGenerator
                .generate(&chooser_in, &BTreeMap::new(), &test_ctx("prof_pick", s))
                .unwrap();
            if let Some(PortData::Custom { tags, .. }) = picked.get_single("selected") {
                seen.insert(tags.last().cloned().unwrap_or_default());
            }
        }
        assert!(seen.len() >= 3, "Expected chooser to pick multiple profile styles, got {seen:?}");
    }
}
