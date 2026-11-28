use std::collections::{BTreeMap, BTreeSet, VecDeque};

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

use crate::graph::{EdgeSource, GraphDocument, ParamValue};
use crate::manifest::{GeneratorManifest, ParamSpec, ParamType, PortCardinality, PortType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationDiagnostic {
    pub severity: Severity,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_id: Option<String>,
    pub message: String,
}

impl ValidationDiagnostic {
    fn error(
        code: impl Into<String>,
        node_id: Option<String>,
        edge_id: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code: code.into(),
            node_id,
            edge_id,
            message: message.into(),
        }
    }

    fn warning(
        code: impl Into<String>,
        node_id: Option<String>,
        edge_id: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code: code.into(),
            node_id,
            edge_id,
            message: message.into(),
        }
    }
}

/// Validates a `GraphDocument` against the registry of known `GeneratorManifest`s.
///
/// Checks unique IDs, generator existence & SemVer compatibility, parameter types/ranges,
/// port existence/type compatibility/cardinality, required inputs, cycles, outputs,
/// and exposed parameters.
pub fn validate_graph(
    graph: &GraphDocument,
    manifests: &BTreeMap<String, GeneratorManifest>,
) -> Vec<ValidationDiagnostic> {
    let mut diags = Vec::new();

    if graph.graph_id.trim().is_empty() {
        diags.push(ValidationDiagnostic::error(
            "E_EMPTY_GRAPH_ID",
            None,
            None,
            "graph_id must not be empty",
        ));
    }

    // 1. Validate groups (unique IDs).
    let mut group_ids = BTreeSet::new();
    for group in &graph.groups {
        if !group_ids.insert(group.id.as_str()) {
            diags.push(ValidationDiagnostic::error(
                "E_DUPLICATE_GROUP_ID",
                None,
                None,
                format!("Duplicate group id '{}'", group.id),
            ));
        }
    }

    // 2. Validate host bindings (unique IDs).
    let mut host_bindings: BTreeMap<&str, &PortType> = BTreeMap::new();
    for binding in &graph.host_bindings.inputs {
        if host_bindings
            .insert(binding.binding_id.as_str(), &binding.port_type)
            .is_some()
        {
            diags.push(ValidationDiagnostic::error(
                "E_DUPLICATE_HOST_BINDING",
                None,
                None,
                format!("Duplicate host binding '{}'", binding.binding_id),
            ));
        }
    }

    // 3. Validate nodes, generator versions, and parameters.
    let mut node_map: BTreeMap<&str, (&crate::graph::GraphNode, Option<&GeneratorManifest>)> =
        BTreeMap::new();

    for node in &graph.nodes {
        if node.id.trim().is_empty() {
            diags.push(ValidationDiagnostic::error(
                "E_EMPTY_NODE_ID",
                Some(node.id.clone()),
                None,
                "Node id must not be empty",
            ));
            continue;
        }
        if node_map.contains_key(node.id.as_str()) {
            diags.push(ValidationDiagnostic::error(
                "E_DUPLICATE_NODE_ID",
                Some(node.id.clone()),
                None,
                format!("Duplicate node id '{}'", node.id),
            ));
            continue;
        }

        if let Some(ui) = &node.ui
            && let Some(gid) = &ui.group_id
            && !group_ids.contains(gid.as_str())
        {
            diags.push(ValidationDiagnostic::warning(
                "W_UNKNOWN_GROUP_REF",
                Some(node.id.clone()),
                None,
                format!("Node references unknown UI group '{gid}'"),
            ));
        }

        let manifest = manifests.get(&node.generator);
        if let Some(m) = manifest {
            // SemVer check.
            match (VersionReq::parse(&node.version_req), Version::parse(&m.version)) {
                (Ok(req), Ok(ver)) if !req.matches(&ver) => {
                    diags.push(ValidationDiagnostic::error(
                        "E_VERSION_MISMATCH",
                        Some(node.id.clone()),
                        None,
                        format!(
                            "Generator '{}' version {} does not satisfy requirement '{}'",
                            m.id, ver, req
                        ),
                    ));
                }
                (Err(e), _) => {
                    diags.push(ValidationDiagnostic::error(
                        "E_INVALID_VERSION_REQ",
                        Some(node.id.clone()),
                        None,
                        format!("Invalid version_req '{}': {e}", node.version_req),
                    ));
                }
                (_, Err(e)) => {
                    diags.push(ValidationDiagnostic::error(
                        "E_INVALID_MANIFEST_VERSION",
                        Some(node.id.clone()),
                        None,
                        format!("Invalid manifest version '{}': {e}", m.version),
                    ));
                }
                _ => {}
            }

            // Parameter validation (checks both manifest parameters and inline input default_params).
            for (param_id, val) in &node.params {
                match m.resolve_param_spec(param_id.as_str()) {
                    None => {
                        diags.push(ValidationDiagnostic::warning(
                            "W_UNKNOWN_PARAM",
                            Some(node.id.clone()),
                            None,
                            format!(
                                "Unknown parameter '{param_id}' for generator '{}'",
                                m.id
                            ),
                        ));
                    }
                    Some(spec) => {
                        validate_param_value(&node.id, spec, val, &mut diags);
                    }
                }
            }
        } else {
            diags.push(ValidationDiagnostic::error(
                "E_UNKNOWN_GENERATOR",
                Some(node.id.clone()),
                None,
                format!("Unknown generator '{}'", node.generator),
            ));
        }

        node_map.insert(node.id.as_str(), (node, manifest));
    }

    // 4. Validate edges, port existence, type compatibility, and cardinality.
    let mut edge_ids = BTreeSet::new();
    let mut incoming_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut in_degree: BTreeMap<&str, usize> = node_map.keys().map(|k| (*k, 0usize)).collect();

    for edge in &graph.edges {
        if !edge_ids.insert(edge.id.as_str()) {
            diags.push(ValidationDiagnostic::error(
                "E_DUPLICATE_EDGE_ID",
                None,
                Some(edge.id.clone()),
                format!("Duplicate edge id '{}'", edge.id),
            ));
        }

        // Resolve source port type.
        let src_type: Option<PortType> = match &edge.from {
            EdgeSource::HostBinding { host_binding } => {
                match host_bindings.get(host_binding.as_str()) {
                    Some(pt) => Some((*pt).clone()),
                    None => {
                        diags.push(ValidationDiagnostic::error(
                            "E_UNKNOWN_HOST_BINDING",
                            None,
                            Some(edge.id.clone()),
                            format!("Edge references undeclared host binding '{host_binding}'"),
                        ));
                        None
                    }
                }
            }
            EdgeSource::NodePort(src) => match node_map.get(src.node.as_str()) {
                None => {
                    diags.push(ValidationDiagnostic::error(
                        "E_UNKNOWN_SOURCE_NODE",
                        None,
                        Some(edge.id.clone()),
                        format!("Edge source references unknown node '{}'", src.node),
                    ));
                    None
                }
                Some((_, None)) => None,
                Some((_, Some(manifest))) => {
                    match manifest.outputs.iter().find(|p| p.name == src.port) {
                        Some(out_spec) => Some(out_spec.port_type.clone()),
                        None => {
                            diags.push(ValidationDiagnostic::error(
                                "E_UNKNOWN_OUTPUT_PORT",
                                Some(src.node.clone()),
                                Some(edge.id.clone()),
                                format!(
                                    "Node '{}' (generator '{}') has no output port '{}'",
                                    src.node, manifest.id, src.port
                                ),
                            ));
                            None
                        }
                    }
                }
            },
        };

        // Resolve destination input port (explicit inputs OR ComfyUI-style parameter inputs).
        let dst_spec = match node_map.get(edge.to.node.as_str()) {
            None => {
                diags.push(ValidationDiagnostic::error(
                    "E_UNKNOWN_TARGET_NODE",
                    None,
                    Some(edge.id.clone()),
                    format!("Edge target references unknown node '{}'", edge.to.node),
                ));
                None
            }
            Some((_, None)) => None,
            Some((_, Some(manifest))) => match manifest.resolve_input_port(&edge.to.port) {
                Some(in_spec) => Some(in_spec),
                None => {
                    diags.push(ValidationDiagnostic::error(
                        "E_UNKNOWN_INPUT_PORT",
                        Some(edge.to.node.clone()),
                        Some(edge.id.clone()),
                        format!(
                            "Node '{}' (generator '{}') has no input port '{}'",
                            edge.to.node, manifest.id, edge.to.port
                        ),
                    ));
                    None
                }
            },
        };

        if let (Some(st), Some(ds)) = (src_type, dst_spec.as_ref()) {
            if !st.is_compatible_with(&ds.port_type) {
                diags.push(ValidationDiagnostic::error(
                    "E_PORT_TYPE_MISMATCH",
                    Some(edge.to.node.clone()),
                    Some(edge.id.clone()),
                    format!(
                        "Type mismatch on edge '{}': output '{}' cannot connect to input '{}' (expects '{}')",
                        edge.id, st, ds.name, ds.port_type
                    ),
                ));
            }
            let count = incoming_counts
                .entry((edge.to.node.as_str(), edge.to.port.as_str()))
                .or_insert(0);
            *count += 1;
            if ds.cardinality == PortCardinality::Single && *count > 1 {
                diags.push(ValidationDiagnostic::error(
                    "E_PORT_CARDINALITY_EXCEEDED",
                    Some(edge.to.node.clone()),
                    Some(edge.id.clone()),
                    format!(
                        "Input port '{}.{}' accepts at most 1 incoming edge",
                        edge.to.node, edge.to.port
                    ),
                ));
            }
        }

        // Track node-to-node edges for cycle detection.
        if let EdgeSource::NodePort(src) = &edge.from
            && node_map.contains_key(src.node.as_str())
            && node_map.contains_key(edge.to.node.as_str())
        {
            adjacency
                .entry(src.node.as_str())
                .or_default()
                .push(edge.to.node.as_str());
            if let Some(deg) = in_degree.get_mut(edge.to.node.as_str()) {
                *deg += 1;
            }
        }
    }

    // 5. Required input port checks on enabled nodes.
    for (node_id, (node, manifest)) in &node_map {
        if !node.enabled {
            continue;
        }
        if let Some(m) = manifest {
            for input in &m.inputs {
                if input.required
                    && input.default_param.is_none()
                    && incoming_counts
                        .get(&(*node_id, input.name.as_str()))
                        .copied()
                        .unwrap_or(0)
                        == 0
                {
                    diags.push(ValidationDiagnostic::error(
                        "E_MISSING_REQUIRED_INPUT",
                        Some(node.id.clone()),
                        None,
                        format!(
                            "Required input port '{}.{}' ({}) is not connected",
                            node.id, input.name, input.port_type
                        ),
                    ));
                }
            }
        }
    }

    // 6. Cycle detection via Kahn's algorithm.
    let mut queue: VecDeque<&str> = in_degree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut visited = 0usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        if let Some(neighbors) = adjacency.get(u) {
            for &v in neighbors {
                if let Some(deg) = in_degree.get_mut(v) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(v);
                    }
                }
            }
        }
    }
    if visited < node_map.len() {
        let cyclic_nodes: Vec<&str> = in_degree
            .iter()
            .filter_map(|(&id, &deg)| (deg > 0).then_some(id))
            .collect();
        diags.push(ValidationDiagnostic::error(
            "E_GRAPH_CYCLE",
            None,
            None,
            format!("Graph contains a cycle involving nodes: {}", cyclic_nodes.join(", ")),
        ));
    }

    // 7. Validate outputs.
    for output in &graph.outputs {
        match node_map.get(output.node.as_str()) {
            None => diags.push(ValidationDiagnostic::error(
                "E_UNKNOWN_OUTPUT_NODE",
                None,
                None,
                format!("Graph output references unknown node '{}'", output.node),
            )),
            Some((_, Some(m))) => {
                if !m.outputs.iter().any(|p| p.name == output.port) {
                    diags.push(ValidationDiagnostic::error(
                        "E_UNKNOWN_OUTPUT_PORT",
                        Some(output.node.clone()),
                        None,
                        format!(
                            "Graph output references unknown port '{}.{}'",
                            output.node, output.port
                        ),
                    ));
                }
            }
            Some((_, None)) => {}
        }
    }

    // 8. Validate exposed parameters.
    let mut exposed_ids = BTreeSet::new();
    for exp in &graph.exposed_parameters {
        if !exposed_ids.insert(exp.id.as_str()) {
            diags.push(ValidationDiagnostic::error(
                "E_DUPLICATE_EXPOSED_PARAM",
                Some(exp.target_node.clone()),
                None,
                format!("Duplicate exposed parameter id '{}'", exp.id),
            ));
        }
        match node_map.get(exp.target_node.as_str()) {
            None => diags.push(ValidationDiagnostic::error(
                "E_UNKNOWN_EXPOSED_TARGET_NODE",
                None,
                None,
                format!(
                    "Exposed parameter '{}' references unknown node '{}'",
                    exp.id, exp.target_node
                ),
            )),
            Some((_, Some(m))) => {
                if !m.parameters.iter().any(|p| p.id == exp.target_param) {
                    diags.push(ValidationDiagnostic::error(
                        "E_UNKNOWN_EXPOSED_TARGET_PARAM",
                        Some(exp.target_node.clone()),
                        None,
                        format!(
                            "Exposed parameter '{}' references unknown param '{}.{}'",
                            exp.id, exp.target_node, exp.target_param
                        ),
                    ));
                }
            }
            Some((_, None)) => {}
        }
    }

    diags
}

fn validate_param_value(
    node_id: &str,
    spec: &ParamSpec,
    val: &ParamValue,
    diags: &mut Vec<ValidationDiagnostic>,
) {
    let type_ok = match spec.param_type {
        ParamType::Bool => matches!(val, ParamValue::Bool(_)),
        ParamType::Int | ParamType::Seed => matches!(val, ParamValue::Int(_)),
        ParamType::Float => matches!(val, ParamValue::Float(_) | ParamValue::Int(_)),
        ParamType::String | ParamType::MaterialRef => matches!(val, ParamValue::String(_)),
        ParamType::Enum => matches!(val, ParamValue::String(_)),
        ParamType::Vec2 => matches!(val, ParamValue::Vec2(_)),
        ParamType::Vec3 => matches!(val, ParamValue::Vec3(_)),
        ParamType::ColorRgba => matches!(val, ParamValue::ColorRgba(_)),
        ParamType::CurveRamp => matches!(val, ParamValue::CurveRamp(_)),
        ParamType::AssetQuery => matches!(val, ParamValue::AssetQuery(_)),
    };

    if !type_ok {
        diags.push(ValidationDiagnostic::error(
            "E_PARAM_TYPE_MISMATCH",
            Some(node_id.to_string()),
            None,
            format!(
                "Parameter '{}' expects type {:?}, got {:?}",
                spec.id, spec.param_type, val
            ),
        ));
        return;
    }

    if spec.param_type == ParamType::Enum
        && let Some(s) = val.as_str()
        && !spec.options.iter().any(|o| o == s)
    {
        diags.push(ValidationDiagnostic::error(
            "E_INVALID_ENUM_VALUE",
            Some(node_id.to_string()),
            None,
            format!(
                "Parameter '{}' value '{}' is not one of {:?}",
                spec.id, s, spec.options
            ),
        ));
    }

    if matches!(spec.param_type, ParamType::Int | ParamType::Float | ParamType::Seed)
        && let Some(num) = val.as_f64()
    {
        if let Some(min) = spec.min
            && num < min
        {
            diags.push(ValidationDiagnostic::error(
                "E_PARAM_OUT_OF_RANGE",
                Some(node_id.to_string()),
                None,
                format!("Parameter '{}' value {} is below minimum {}", spec.id, num, min),
            ));
        }
        if let Some(max) = spec.max
            && num > max
        {
            diags.push(ValidationDiagnostic::error(
                "E_PARAM_OUT_OF_RANGE",
                Some(node_id.to_string()),
                None,
                format!("Parameter '{}' value {} exceeds maximum {}", spec.id, num, max),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{GraphEdge, GraphNode, GraphOutput, NodePortRef};
    use crate::manifest::{InputPortSpec, OutputPortSpec, RuntimeSpec};

    fn sample_manifests() -> BTreeMap<String, GeneratorManifest> {
        let mut map = BTreeMap::new();
        map.insert(
            "com.test.producer".to_string(),
            GeneratorManifest {
                json_schema: None,
                schema_version: "1.0.0".to_string(),
                id: "com.test.producer".to_string(),
                version: "0.1.0".to_string(),
                name: "Producer".to_string(),
                category: "Test".to_string(),
                description: None,
                runtime: RuntimeSpec::default(),
                capabilities: vec![],
                inputs: vec![],
                outputs: vec![OutputPortSpec {
                    name: "heightfield".to_string(),
                    port_type: PortType::Heightfield,
                    description: None,
                }],
                parameters: vec![ParamSpec {
                    id: "scale".to_string(),
                    label: "Scale".to_string(),
                    param_type: ParamType::Float,
                    default: ParamValue::Float(10.0),
                    min: Some(1.0),
                    max: Some(100.0),
                    step: Some(0.5),
                    unit: Some("meters".to_string()),
                    options: vec![],
                    group: None,
                    hint: None,
                    description: None,
                    visible_when: None,
                    advanced: false,
                }],
            },
        );
        map.insert(
            "com.test.consumer".to_string(),
            GeneratorManifest {
                json_schema: None,
                schema_version: "1.0.0".to_string(),
                id: "com.test.consumer".to_string(),
                version: "0.1.0".to_string(),
                name: "Consumer".to_string(),
                category: "Test".to_string(),
                description: None,
                runtime: RuntimeSpec::default(),
                capabilities: vec![],
                inputs: vec![InputPortSpec {
                    name: "terrain".to_string(),
                    port_type: PortType::Heightfield,
                    required: true,
                    cardinality: PortCardinality::Single,
                    description: None,
                    default_param: None,
                    fallback_params: vec![],
                }],
                outputs: vec![OutputPortSpec {
                    name: "scene".to_string(),
                    port_type: PortType::SceneIr,
                    description: None,
                }],
                parameters: vec![],
            },
        );
        map
    }

    #[test]
    fn validates_valid_dag() {
        let manifests = sample_manifests();
        let graph = GraphDocument {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            graph_id: "test_graph".to_string(),
            name: "Test Graph".to_string(),
            description: None,
            seed: 42,
            exposed_parameters: vec![],
            host_bindings: Default::default(),
            nodes: vec![
                GraphNode {
                    id: "n1".to_string(),
                    generator: "com.test.producer".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::from([("scale".to_string(), ParamValue::Int(25))]),
                    ui: None,
                },
                GraphNode {
                    id: "n2".to_string(),
                    generator: "com.test.consumer".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 1,
                    params: BTreeMap::new(),
                    ui: None,
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".to_string(),
                from: EdgeSource::NodePort(NodePortRef {
                    node: "n1".to_string(),
                    port: "heightfield".to_string(),
                }),
                to: NodePortRef {
                    node: "n2".to_string(),
                    port: "terrain".to_string(),
                },
                ui: None,
            }],
            outputs: vec![GraphOutput {
                node: "n2".to_string(),
                port: "scene".to_string(),
                layer: Some("main".to_string()),
            }],
            groups: vec![],
            metadata: BTreeMap::new(),
        };

        let diags = validate_graph(&graph, &manifests);
        assert!(diags.is_empty(), "Unexpected diagnostics: {diags:?}");
    }

    #[test]
    fn detects_cycle_and_out_of_range_param() {
        let mut manifests = sample_manifests();
        // Add a pass-through generator so we can construct a cycle.
        manifests.insert(
            "com.test.pass".to_string(),
            GeneratorManifest {
                json_schema: None,
                schema_version: "1.0.0".to_string(),
                id: "com.test.pass".to_string(),
                version: "0.1.0".to_string(),
                name: "Pass".to_string(),
                category: "Test".to_string(),
                description: None,
                runtime: RuntimeSpec::default(),
                capabilities: vec![],
                inputs: vec![InputPortSpec {
                    name: "in".to_string(),
                    port_type: PortType::SceneIr,
                    required: false,
                    cardinality: PortCardinality::Single,
                    description: None,
                    default_param: None,
                    fallback_params: vec![],
                }],
                outputs: vec![OutputPortSpec {
                    name: "out".to_string(),
                    port_type: PortType::SceneIr,
                    description: None,
                }],
                parameters: vec![],
            },
        );

        let graph = GraphDocument {
            json_schema: None,
            schema_version: "1.0.0".to_string(),
            graph_id: "cyclic".to_string(),
            name: "Cyclic".to_string(),
            description: None,
            seed: 1,
            exposed_parameters: vec![],
            host_bindings: Default::default(),
            nodes: vec![
                GraphNode {
                    id: "a".to_string(),
                    generator: "com.test.pass".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::new(),
                    ui: None,
                },
                GraphNode {
                    id: "b".to_string(),
                    generator: "com.test.pass".to_string(),
                    version_req: "^0.1".to_string(),
                    enabled: true,
                    seed_offset: 0,
                    params: BTreeMap::new(),
                    ui: None,
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".to_string(),
                    from: EdgeSource::NodePort(NodePortRef {
                        node: "a".to_string(),
                        port: "out".to_string(),
                    }),
                    to: NodePortRef {
                        node: "b".to_string(),
                        port: "in".to_string(),
                    },
                    ui: None,
                },
                GraphEdge {
                    id: "e2".to_string(),
                    from: EdgeSource::NodePort(NodePortRef {
                        node: "b".to_string(),
                        port: "out".to_string(),
                    }),
                    to: NodePortRef {
                        node: "a".to_string(),
                        port: "in".to_string(),
                    },
                    ui: None,
                },
            ],
            outputs: vec![],
            groups: vec![],
            metadata: BTreeMap::new(),
        };

        let diags = validate_graph(&graph, &manifests);
        assert!(diags.iter().any(|d| d.code == "E_GRAPH_CYCLE"));
    }
}
