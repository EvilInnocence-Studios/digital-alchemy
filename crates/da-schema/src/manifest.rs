use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

use crate::graph::ParamValue;

/// Current schema version for `generator.manifest.json`.
pub const MANIFEST_SCHEMA_VERSION: &str = "1.0.0";

/// Self-describing manifest declaring a generator plugin's identity, ports,
/// capabilities, runtime backend, and parameter schema (used to auto-generate host UIs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GeneratorManifest {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub json_schema: Option<String>,
    #[serde(default = "default_manifest_version")]
    pub schema_version: String,
    pub id: String,
    pub version: String,
    pub name: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub runtime: RuntimeSpec,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<InputPortSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<OutputPortSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParamSpec>,
}

fn default_manifest_version() -> String {
    MANIFEST_SCHEMA_VERSION.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RuntimeSpec {
    pub kind: RuntimeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

impl Default for RuntimeSpec {
    fn default() -> Self {
        Self {
            kind: RuntimeKind::Builtin,
            entry: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeKind {
    Builtin,
    NativeDynamic,
    WasmComponent,
}

/// Strongly-typed port data kinds exchanged across DAG edges.
///
/// Serializes as canonical strings such as `"SceneIR"`, `"Heightfield"`,
/// `"Capability:IFacadeStyle"`, or `"Custom:application/x-mytype"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PortType {
    Any,
    Bool,
    Int,
    Float,
    String,
    Vec2,
    Vec3,
    ColorRgba,
    SceneIr,
    Heightfield,
    Polygon2D,
    CurveSet,
    MaskSet,
    PointCloud,
    Graph,
    TagList,
    SubdivisionAlgorithm,
    AssetCatalog,
    FloorplanGraph,
    MaterialMap,
    Capability(String),
    Custom(String),
}

impl PortType {
    pub fn as_canonical_str(&self) -> String {
        match self {
            Self::Any => "Any".to_string(),
            Self::Bool => "Bool".to_string(),
            Self::Int => "Int".to_string(),
            Self::Float => "Float".to_string(),
            Self::String => "String".to_string(),
            Self::Vec2 => "Vec2".to_string(),
            Self::Vec3 => "Vec3".to_string(),
            Self::ColorRgba => "ColorRgba".to_string(),
            Self::SceneIr => "SceneIR".to_string(),
            Self::Heightfield => "Heightfield".to_string(),
            Self::Polygon2D => "Polygon2D".to_string(),
            Self::CurveSet => "CurveSet".to_string(),
            Self::MaskSet => "MaskSet".to_string(),
            Self::PointCloud => "PointCloud".to_string(),
            Self::Graph => "Graph".to_string(),
            Self::TagList => "TagList".to_string(),
            Self::SubdivisionAlgorithm => "SubdivisionAlgorithm".to_string(),
            Self::AssetCatalog => "AssetCatalog".to_string(),
            Self::FloorplanGraph => "FloorplanGraph".to_string(),
            Self::MaterialMap => "MaterialMap".to_string(),
            Self::Capability(name) => format!("Capability:{name}"),
            Self::Custom(mime) => format!("Custom:{mime}"),
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "Any" => Ok(Self::Any),
            "Bool" => Ok(Self::Bool),
            "Int" => Ok(Self::Int),
            "Float" => Ok(Self::Float),
            "String" => Ok(Self::String),
            "Vec2" => Ok(Self::Vec2),
            "Vec3" => Ok(Self::Vec3),
            "ColorRgba" => Ok(Self::ColorRgba),
            "SceneIR" => Ok(Self::SceneIr),
            "Heightfield" => Ok(Self::Heightfield),
            "Polygon2D" => Ok(Self::Polygon2D),
            "CurveSet" => Ok(Self::CurveSet),
            "MaskSet" => Ok(Self::MaskSet),
            "PointCloud" => Ok(Self::PointCloud),
            "Graph" => Ok(Self::Graph),
            "TagList" => Ok(Self::TagList),
            "SubdivisionAlgorithm" => Ok(Self::SubdivisionAlgorithm),
            "AssetCatalog" => Ok(Self::AssetCatalog),
            "FloorplanGraph" => Ok(Self::FloorplanGraph),
            "MaterialMap" => Ok(Self::MaterialMap),
            _ if s.starts_with("Capability:") => {
                let name = &s["Capability:".len()..];
                if name.is_empty() {
                    Err("Capability port type requires a non-empty name".to_string())
                } else {
                    Ok(Self::Capability(name.to_string()))
                }
            }
            _ if s.starts_with("Custom:") => {
                let mime = &s["Custom:".len()..];
                if mime.is_empty() {
                    Err("Custom port type requires a non-empty identifier".to_string())
                } else {
                    Ok(Self::Custom(mime.to_string()))
                }
            }
            other => Err(format!("Unknown port type '{other}'")),
        }
    }

    /// Returns `true` when an output of type `self` can connect into an input of type `target`.
    pub fn is_compatible_with(&self, target: &PortType) -> bool {
        self == target
            || *self == PortType::Any
            || *target == PortType::Any
            || (*self == PortType::Int && *target == PortType::Float)
    }
}

impl fmt::Display for PortType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_canonical_str())
    }
}

impl Serialize for PortType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_canonical_str())
    }
}

impl<'de> Deserialize<'de> for PortType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        PortType::parse(&s).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for PortType {
    fn schema_name() -> String {
        "PortType".to_string()
    }

    fn json_schema(_gen: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        use schemars::schema::{InstanceType, Schema, SchemaObject, StringValidation};
        let mut obj = SchemaObject {
            instance_type: Some(InstanceType::String.into()),
            ..Default::default()
        };
        obj.string = Some(Box::new(StringValidation {
            pattern: Some(
                "^(Any|Bool|Int|Float|String|Vec2|Vec3|ColorRgba|SceneIR|Heightfield|Polygon2D|CurveSet|MaskSet|PointCloud|Graph|TagList|SubdivisionAlgorithm|AssetCatalog|FloorplanGraph|MaterialMap|Capability:.+|Custom:.+)$"
                    .to_string(),
            ),
            ..Default::default()
        }));
        Schema::Object(obj)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PortCardinality {
    #[default]
    Single,
    Many,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InputPortSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub port_type: PortType,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub cardinality: PortCardinality,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional inline widget specification used to set a default value directly on the node
    /// when this input port has no incoming wire (ComfyUI-style).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_param: Option<ParamSpec>,
    /// Optional list of parameter IDs on this node that serve as fallback defaults when this
    /// complex input port is unconnected, and are hidden once another node connects to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_params: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputPortSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub port_type: PortType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_true() -> bool {
    true
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    Bool,
    Int,
    Float,
    String,
    Enum,
    Vec2,
    Vec3,
    ColorRgba,
    Seed,
    MaterialRef,
    AssetQuery,
    CurveRamp,
}

impl ParamType {
    /// Maps a scalar/parameter type to its corresponding wireable `PortType`.
    pub fn to_port_type(self) -> PortType {
        match self {
            Self::Bool => PortType::Bool,
            Self::Int | Self::Seed => PortType::Int,
            Self::Float => PortType::Float,
            Self::String | Self::Enum | Self::MaterialRef => PortType::String,
            Self::Vec2 => PortType::Vec2,
            Self::Vec3 => PortType::Vec3,
            Self::ColorRgba => PortType::ColorRgba,
            Self::AssetQuery => PortType::TagList,
            Self::CurveRamp => PortType::Custom("curve_ramp".to_string()),
        }
    }
}

impl ParamSpec {
    /// Marks this parameter as an advanced input (hidden behind an Advanced toggle by default).
    pub fn as_advanced(mut self) -> Self {
        self.advanced = true;
        self
    }

    /// Synthesizes a ComfyUI-style wireable `InputPortSpec` backed by this parameter.
    pub fn to_input_port(&self) -> InputPortSpec {
        InputPortSpec {
            name: self.id.clone(),
            port_type: self.param_type.to_port_type(),
            required: false,
            cardinality: PortCardinality::Single,
            description: self.description.clone(),
            default_param: Some(self.clone()),
            fallback_params: Vec::new(),
        }
    }
}

impl GeneratorManifest {
    /// Resolves any wireable input port by name: checks explicit `inputs` first,
    /// then falls back to `parameters` (ComfyUI-style unified parameter inputs).
    pub fn resolve_input_port(&self, name: &str) -> Option<InputPortSpec> {
        if let Some(inp) = self.inputs.iter().find(|p| p.name == name) {
            return Some(inp.clone());
        }
        self.parameters
            .iter()
            .find(|p| p.id == name)
            .map(ParamSpec::to_input_port)
    }

    /// Resolves a parameter specification by ID from either `parameters` or an explicit
    /// input port's inline `default_param`.
    pub fn resolve_param_spec(&self, id: &str) -> Option<&ParamSpec> {
        if let Some(p) = self.parameters.iter().find(|p| p.id == id) {
            return Some(p);
        }
        self.inputs.iter().find_map(|inp| {
            inp.default_param
                .as_ref()
                .filter(|dp| dp.id == id || inp.name == id)
        })
    }
}

/// Declarative parameter definition used both for runtime validation and
/// automatic UI generation in Blender, Unity, Daz Studio, and Poser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ParamSpec {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub param_type: ParamType,
    pub default: ParamValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<VisibleWhen>,
    /// Marks this parameter as an advanced input hidden by default until expanded (or wired).
    #[serde(default, skip_serializing_if = "is_false")]
    pub advanced: bool,
}

/// Simple declarative visibility predicate for auto-generated host UIs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VisibleWhen {
    pub param: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<ParamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ne: Option<ParamValue>,
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub one_of: Option<Vec<ParamValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lt: Option<f64>,
}

impl VisibleWhen {
    /// Evaluates whether the owning parameter should be shown given resolved parameter values.
    pub fn evaluate(&self, resolved_params: &BTreeMap<String, ParamValue>) -> bool {
        let Some(val) = resolved_params.get(&self.param) else {
            return true;
        };
        if let Some(expected) = &self.eq
            && val != expected
        {
            return false;
        }
        if let Some(unexpected) = &self.ne
            && val == unexpected
        {
            return false;
        }
        if let Some(list) = &self.one_of
            && !list.contains(val)
        {
            return false;
        }
        if let Some(threshold) = self.gt
            && !val.as_f64().is_some_and(|n| n > threshold)
        {
            return false;
        }
        if let Some(threshold) = self.lt
            && !val.as_f64().is_some_and(|n| n < threshold)
        {
            return false;
        }
        true
    }
}
