//! Polymorphic Tagging (`Tagger`, `Tag Extractor`, `Tag Filter`, `Select by Tag`)
//! and Flow Control (`Random Chooser`, `Index Switch`) utility nodes.

use std::collections::BTreeMap;
use std::sync::Arc;

use da_core::{CoreError, ExecutionContext, Generator, PortData, PortMap};
use da_schema::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamValue, PortCardinality, PortType,
    RuntimeSpec,
};
use rand::Rng;

use crate::params::{
    get_i64, get_str, param_enum, param_int, param_str, parse_csv_tags, parse_csv_weights,
};

fn matches_tags(item_tags: &[String], query_tags: &[String], match_mode: &str) -> bool {
    if query_tags.is_empty() {
        return true;
    }
    if match_mode == "all" {
        query_tags.iter().all(|q| item_tags.iter().any(|t| t == q))
    } else {
        query_tags.iter().any(|q| item_tags.iter().any(|t| t == q))
    }
}

/// Attaches, replaces, or removes semantic tags on any object or array of objects.
pub struct TaggerGenerator;

impl Generator for TaggerGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.tagger".to_string(),
            version: "0.1.0".to_string(),
            name: "Tagger".to_string(),
            category: "Utilities/Tagging".to_string(),
            description: Some(
                "Adds, replaces, or removes specified tags on any input object or array of objects."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![
                InputPortSpec {
                    name: "items".to_string(),
                    port_type: PortType::Any,
                    required: true,
                    cardinality: PortCardinality::Many,
                    description: Some("One or more objects of any type to tag".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "tags_in".to_string(),
                    port_type: PortType::TagList,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Optional upstream TagList; overrides inline tags when connected".to_string()),
                    default_param: None,
                    fallback_params: vec!["tags".to_string()],
                },
            ],
            outputs: vec![OutputPortSpec {
                name: "items".to_string(),
                port_type: PortType::Any,
                description: Some("Tagged object(s) preserving their original type".to_string()),
            }],
            parameters: vec![
                param_str("tags", "Tags (comma-separated)", "tagged", "Tagging"),
                param_enum("mode", "Mode", "append", &["append", "replace", "remove"], "Tagging", None),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let mode = get_str(params, "mode", "append");
        let target_tags: Vec<String> = if let Some(wired) = inputs.get_tag_list("tags_in") {
            (**wired).clone()
        } else {
            parse_csv_tags(get_str(params, "tags", ""))
        };

        let mut out = PortMap::new();
        for item in inputs.get_all("items") {
            let next_tags = match mode {
                "replace" => target_tags.clone(),
                "remove" => item
                    .tags()
                    .iter()
                    .filter(|t| !target_tags.iter().any(|rm| rm == *t))
                    .cloned()
                    .collect(),
                _ => {
                    let mut merged: Vec<String> = item.tags().to_vec();
                    for t in &target_tags {
                        if !merged.iter().any(|existing| existing == t) {
                            merged.push(t.clone());
                        }
                    }
                    merged
                }
            };
            out.push("items", item.with_tags(next_tags));
        }
        Ok(out)
    }
}

/// Extracts the list of tags (`TagList`) from any input object.
pub struct TagExtractorGenerator;

impl Generator for TagExtractorGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.tag_extractor".to_string(),
            version: "0.1.0".to_string(),
            name: "Tag Extractor".to_string(),
            category: "Utilities/Tagging".to_string(),
            description: Some(
                "Reads and returns the tag list attached to any input object.".to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "item".to_string(),
                port_type: PortType::Any,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("Input object (or objects) whose tags will be extracted".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![OutputPortSpec {
                name: "tags".to_string(),
                port_type: PortType::TagList,
                description: Some("Deduplicated list of extracted tags".to_string()),
            }],
            parameters: vec![],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        _params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let mut extracted = Vec::new();
        for item in inputs.get_all("item") {
            for t in item.tags() {
                if !extracted.iter().any(|existing| existing == t) {
                    extracted.push(t.clone());
                }
            }
        }
        let mut out = PortMap::new();
        out.insert_single("tags", PortData::TagList(Arc::new(extracted)));
        Ok(out)
    }
}

/// Filters an array of objects of any type into `matched` and `unmatched` streams by static tag rules.
pub struct TagFilterGenerator;

impl Generator for TagFilterGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.tag_filter".to_string(),
            version: "0.1.0".to_string(),
            name: "Tag Filter".to_string(),
            category: "Utilities/Tagging".to_string(),
            description: Some(
                "Polymorphically filters an array of any object type into matched and unmatched outputs by tag."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "items".to_string(),
                port_type: PortType::Any,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("Array of objects of any type to filter".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![
                OutputPortSpec {
                    name: "matched".to_string(),
                    port_type: PortType::Any,
                    description: Some("Objects satisfying the tag predicate".to_string()),
                },
                OutputPortSpec {
                    name: "unmatched".to_string(),
                    port_type: PortType::Any,
                    description: Some("Objects rejected by the tag predicate".to_string()),
                },
            ],
            parameters: vec![
                param_str("include_tags", "Include Tags (CSV)", "", "Filter"),
                param_str("exclude_tags", "Exclude Tags (CSV)", "", "Filter").as_advanced(),
                param_enum("match_mode", "Include Match Mode", "any", &["any", "all"], "Filter", None),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let include = parse_csv_tags(get_str(params, "include_tags", ""));
        let exclude = parse_csv_tags(get_str(params, "exclude_tags", ""));
        let match_mode = get_str(params, "match_mode", "any");

        let mut out = PortMap::new();
        for item in inputs.get_all("items") {
            let item_tags = item.tags();
            let passes_include = matches_tags(item_tags, &include, match_mode);
            let fails_exclude = !exclude.is_empty()
                && exclude.iter().any(|ex| item_tags.iter().any(|t| t == ex));
            if passes_include && !fails_exclude {
                out.push("matched", item.clone());
            } else {
                out.push("unmatched", item.clone());
            }
        }
        Ok(out)
    }
}

/// Dynamic tag-driven selector accepting an array of any object type plus an input `TagList`.
/// Supports independent `tag_match` (`any` | `all`) and `select_mode` (`all` | `any`) axes.
pub struct SelectByTagGenerator;

impl Generator for SelectByTagGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.select_by_tag".to_string(),
            version: "0.1.0".to_string(),
            name: "Select by Tag".to_string(),
            category: "Utilities/Tagging".to_string(),
            description: Some(
                "Selects any or all objects from an array that contain any or all tags from an input TagList."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![
                InputPortSpec {
                    name: "items".to_string(),
                    port_type: PortType::Any,
                    required: true,
                    cardinality: PortCardinality::Many,
                    description: Some("Array of candidate objects of any type".to_string()),
                    default_param: None,
                    fallback_params: vec![],
                },
                InputPortSpec {
                    name: "tags".to_string(),
                    port_type: PortType::TagList,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: Some("Dynamic TagList (e.g. from Tag Extractor); overrides fallback_tags when connected".to_string()),
                    default_param: None,
                    fallback_params: vec!["fallback_tags".to_string()],
                },
            ],
            outputs: vec![
                OutputPortSpec {
                    name: "selected".to_string(),
                    port_type: PortType::Any,
                    description: Some("Selected matching object(s)".to_string()),
                },
                OutputPortSpec {
                    name: "unmatched".to_string(),
                    port_type: PortType::Any,
                    description: Some("Objects that did not match the tag query".to_string()),
                },
            ],
            parameters: vec![
                param_enum("tag_match", "Object Contains", "any", &["any", "all"], "Selection", None),
                param_enum("select_mode", "Return Matches", "all", &["all", "any"], "Selection", None),
                param_str("fallback_tags", "Fallback Tags (CSV)", "", "Selection"),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let tag_match = get_str(params, "tag_match", "any");
        let select_mode = get_str(params, "select_mode", "all");
        let query_tags: Vec<String> = if let Some(tl) = inputs.get_tag_list("tags") {
            (**tl).clone()
        } else {
            parse_csv_tags(get_str(params, "fallback_tags", ""))
        };

        let mut matched = Vec::new();
        let mut unmatched = Vec::new();
        for item in inputs.get_all("items") {
            if matches_tags(item.tags(), &query_tags, tag_match) {
                matched.push(item.clone());
            } else {
                unmatched.push(item.clone());
            }
        }

        let mut out = PortMap::new();
        if select_mode == "any" && !matched.is_empty() {
            let mut rng = ctx.seed.derive_str("select_any").into_rng();
            let pick = rng.gen_range(0..matched.len());
            out.push("selected", matched[pick].clone());
        } else {
            for m in matched {
                out.push("selected", m);
            }
        }
        for u in unmatched {
            out.push("unmatched", u);
        }
        Ok(out)
    }
}

/// Deterministically chooses one option from multiple connected inputs (optionally weighted).
pub struct RandomChooserGenerator;

impl Generator for RandomChooserGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.chooser".to_string(),
            version: "0.1.0".to_string(),
            name: "Random Chooser".to_string(),
            category: "Utilities/Flow".to_string(),
            description: Some(
                "Takes multiple options of any type and returns one deterministically from the seed."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "options".to_string(),
                port_type: PortType::Any,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("Multiple candidate branches/objects to choose from".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![OutputPortSpec {
                name: "selected".to_string(),
                port_type: PortType::Any,
                description: Some("Randomly selected option".to_string()),
            }],
            parameters: vec![param_str(
                "weights",
                "Weights (optional CSV, e.g. 1, 2, 1)",
                "",
                "Chooser",
            )],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let options = inputs.get_all("options");
        let mut out = PortMap::new();
        if options.is_empty() {
            return Ok(out);
        }

        let mut rng = ctx.seed.derive_str("chooser").into_rng();
        let weights = parse_csv_weights(get_str(params, "weights", ""));
        let chosen_idx = if !weights.is_empty() {
            let eff: Vec<f32> = (0..options.len())
                .map(|i| weights.get(i).copied().unwrap_or(1.0))
                .collect();
            let total: f32 = eff.iter().sum();
            if total > 0.0 {
                let mut r = rng.gen_range(0.0..total);
                let mut idx = eff.len() - 1;
                for (i, &w) in eff.iter().enumerate() {
                    if r < w {
                        idx = i;
                        break;
                    }
                    r -= w;
                }
                idx
            } else {
                rng.gen_range(0..options.len())
            }
        } else {
            rng.gen_range(0..options.len())
        };

        out.insert_single("selected", options[chosen_idx].clone());
        Ok(out)
    }
}

/// Deterministically selects one connected option by integer index.
pub struct IndexSwitchGenerator;

impl Generator for IndexSwitchGenerator {
    fn manifest(&self) -> GeneratorManifest {
        GeneratorManifest {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            id: "com.da.util.switch".to_string(),
            version: "0.1.0".to_string(),
            name: "Index Switch".to_string(),
            category: "Utilities/Flow".to_string(),
            description: Some(
                "Selects a single input branch deterministically by index (great for A/B comparisons)."
                    .to_string(),
            ),
            runtime: RuntimeSpec::default(),
            capabilities: vec![],
            inputs: vec![InputPortSpec {
                name: "options".to_string(),
                port_type: PortType::Any,
                required: true,
                cardinality: PortCardinality::Many,
                description: Some("Ordered candidate inputs".to_string()),
                default_param: None,
                fallback_params: vec![],
            }],
            outputs: vec![OutputPortSpec {
                name: "selected".to_string(),
                port_type: PortType::Any,
                description: Some("Option at the chosen index".to_string()),
            }],
            parameters: vec![
                param_int("index", "Selected Index", 0, 0, 64, "Switch", None),
                param_enum("wrap_mode", "Out-of-Range Mode", "clamp", &["clamp", "modulo"], "Switch", None)
                    .as_advanced(),
            ],
        }
    }

    fn generate(
        &self,
        inputs: &PortMap,
        params: &BTreeMap<String, ParamValue>,
        _ctx: &ExecutionContext,
    ) -> Result<PortMap, CoreError> {
        let options = inputs.get_all("options");
        let mut out = PortMap::new();
        if options.is_empty() {
            return Ok(out);
        }
        let raw_idx = get_i64(params, "index", 0).max(0) as usize;
        let wrap = get_str(params, "wrap_mode", "clamp");
        let idx = if wrap == "modulo" {
            raw_idx % options.len()
        } else {
            raw_idx.min(options.len() - 1)
        };
        out.insert_single("selected", options[idx].clone());
        Ok(out)
    }
}
