use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema version supported by this crate for asset catalogs.
pub const ASSET_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

/// Lightweight catalog of host-native assets (Blender Assets, Unity Prefabs,
/// Daz Props, Poser Runtime items) supplied to generators without transferring
/// raw geometry into the DA core.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssetCatalog {
    #[serde(default = "default_catalog_version")]
    pub schema_version: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub assets: Vec<AssetCatalogEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

fn default_catalog_version() -> String {
    ASSET_CATALOG_SCHEMA_VERSION.to_string()
}

impl Default for AssetCatalog {
    fn default() -> Self {
        Self {
            schema_version: default_catalog_version(),
            host: String::new(),
            assets: Vec::new(),
            tags: Vec::new(),
        }
    }
}

/// Metadata descriptor for a single host asset in canonical meters (RH, Y-Up).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssetCatalogEntry {
    /// Host-resolvable URI (e.g., `daz://Props/Furniture/Chair01.duf`, `unity://Prefabs/Chair.prefab`).
    pub uri: String,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Minimum corner of the asset's bounding box in canonical meters.
    pub bounds_min: [f32; 3],
    /// Maximum corner of the asset's bounding box in canonical meters.
    pub bounds_max: [f32; 3],
    /// Local pivot offset in canonical meters.
    #[serde(default)]
    pub pivot: [f32; 3],
    /// Optional forward direction in canonical space (defaults to -Z).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_axis: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, serde_json::Value>,
}

impl AssetCatalogEntry {
    /// Returns the canonical `[width_x, height_y, depth_z]` extents in meters.
    pub fn extents(&self) -> [f32; 3] {
        [
            (self.bounds_max[0] - self.bounds_min[0]).max(0.0),
            (self.bounds_max[1] - self.bounds_min[1]).max(0.0),
            (self.bounds_max[2] - self.bounds_min[2]).max(0.0),
        ]
    }
}
