//! Declarative schemas and validation for DA graphs, generator manifests,
//! parameters, and host asset catalogs.

pub mod catalog;
pub mod graph;
pub mod manifest;
pub mod validate;

pub use catalog::{AssetCatalog, AssetCatalogEntry};
pub use graph::{
    AssetQueryValue, CurveKey, EdgeSource, EdgeUiState, ExposedParameter, GraphDocument, GraphEdge,
    GraphNode, GraphOutput, HostBindingInput, HostBindings, NodeGroup, NodePortRef, NodeUiState,
    ParamValue,
};
pub use manifest::{
    GeneratorManifest, InputPortSpec, OutputPortSpec, ParamSpec, ParamType, PortCardinality,
    PortType, RuntimeKind, RuntimeSpec, VisibleWhen,
};
pub use validate::{Severity, ValidationDiagnostic, validate_graph};

/// Generate the v1 JSON Schema for `*.dagraph.json` documents.
pub fn graph_json_schema() -> schemars::schema::RootSchema {
    schemars::schema_for!(GraphDocument)
}

/// Generate the v1 JSON Schema for `generator.manifest.json` documents.
pub fn manifest_json_schema() -> schemars::schema::RootSchema {
    schemars::schema_for!(GeneratorManifest)
}

/// Generate the v1 JSON Schema for host `AssetCatalog` documents.
pub fn asset_catalog_json_schema() -> schemars::schema::RootSchema {
    schemars::schema_for!(AssetCatalog)
}
