use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::manifest::PortType;

/// Current schema version for `*.dagraph.json` documents.
pub const GRAPH_SCHEMA_VERSION: &str = "1.0.0";

/// Top-level procedural generation graph document (`*.dagraph.json`).
///
/// Explicitly separates execution semantics (`nodes`, `edges`, `outputs`,
/// `exposed_parameters`, `host_bindings`) from visual node-editor layout state
/// (`ui`, `groups`) so the same file works cleanly in JSON today and inside a
/// visual node editor in the future.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GraphDocument {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub json_schema: Option<String>,
    #[serde(default = "default_graph_schema_version")]
    pub schema_version: String,
    pub graph_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exposed_parameters: Vec<ExposedParameter>,
    #[serde(default)]
    pub host_bindings: HostBindings,
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub outputs: Vec<GraphOutput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<NodeGroup>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, serde_json::Value>,
}

fn default_graph_schema_version() -> String {
    GRAPH_SCHEMA_VERSION.to_string()
}

/// Promotes an internal node parameter to the graph's top-level UI / preset surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExposedParameter {
    pub id: String,
    pub label: String,
    pub target_node: String,
    pub target_param: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// Declares inputs that a host application (Blender, Unity, Daz, Poser) can bind
/// into the graph (such as selected curves, footprints, or an AssetCatalog).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HostBindings {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<HostBindingInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HostBindingInput {
    pub binding_id: String,
    pub port_type: PortType,
    #[serde(default = "default_true")]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A single generator invocation inside the DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GraphNode {
    /// Stable string identifier unique within the graph.
    pub id: String,
    /// Generator plugin ID (e.g., `com.da.landscape.erosion`).
    pub generator: String,
    /// SemVer requirement string (e.g., `^0.1`).
    #[serde(default = "default_version_req")]
    pub version_req: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub seed_offset: u64,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
    /// Visual node-editor layout state (ignored by the execution engine).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<NodeUiState>,
}

fn default_version_req() -> String {
    "*".to_string()
}

fn default_true() -> bool {
    true
}

/// Visual layout metadata for a node in a future 2D node-graph editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeUiState {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Directed data connection between a node output (or host binding) and a node input port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GraphEdge {
    pub id: String,
    pub from: EdgeSource,
    pub to: NodePortRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<EdgeUiState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum EdgeSource {
    NodePort(NodePortRef),
    HostBinding { host_binding: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodePortRef {
    pub node: String,
    pub port: String,
}

/// Optional visual routing hints for an edge in a node editor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EdgeUiState {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reroute_points: Vec<[f64; 2]>,
}

/// Designates a node output port to include in the final assembled scene output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GraphOutput {
    pub node: String,
    pub port: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

/// Visual grouping frame / comment box for a future node editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeGroup {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A single keyframe on a 1D curve ramp parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CurveKey {
    pub t: f64,
    pub value: f64,
}

/// Structured asset query value for `asset_query` parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssetQueryValue {
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

/// Concrete parameter value stored in a graph node or preset.
///
/// Variant order matters for untagged JSON deserialization: integers parse as
/// `Int` before `Float`, and fixed arrays match by length (4 -> 3 -> 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    ColorRgba([f64; 4]),
    Vec3([f64; 3]),
    Vec2([f64; 2]),
    CurveRamp(Vec<CurveKey>),
    AssetQuery(AssetQueryValue),
}

impl ParamValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// Coerces both `Int` and `Float` values into `f64` for ergonomic JSON authoring.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_vec2(&self) -> Option<[f64; 2]> {
        match self {
            Self::Vec2(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_vec3(&self) -> Option<[f64; 3]> {
        match self {
            Self::Vec3(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_color_rgba(&self) -> Option<[f64; 4]> {
        match self {
            Self::ColorRgba(v) => Some(*v),
            _ => None,
        }
    }
}
