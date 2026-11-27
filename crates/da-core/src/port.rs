use std::collections::BTreeMap;
use std::sync::Arc;

use da_ir::{CurveSetData, FloorplanGraphData, HeightfieldData, PointCloudData, SceneIr};
use da_plugin_sdk::WirePortData;
use da_schema::{AssetCatalog, PortType};

/// Typed runtime payload exchanged between DAG node ports.
#[derive(Debug, Clone)]
pub enum PortData {
    SceneIr(Arc<SceneIr>),
    Heightfield(Arc<HeightfieldData>),
    Polygon2D(Arc<Vec<[f32; 2]>>),
    CurveSet(Arc<CurveSetData>),
    PointCloud(Arc<PointCloudData>),
    AssetCatalog(Arc<AssetCatalog>),
    FloorplanGraph(Arc<FloorplanGraphData>),
    Custom { mime: String, bytes: Arc<Vec<u8>> },
}

impl PortData {
    pub fn port_type(&self) -> PortType {
        match self {
            Self::SceneIr(_) => PortType::SceneIr,
            Self::Heightfield(_) => PortType::Heightfield,
            Self::Polygon2D(_) => PortType::Polygon2D,
            Self::CurveSet(_) => PortType::CurveSet,
            Self::PointCloud(_) => PortType::PointCloud,
            Self::AssetCatalog(_) => PortType::AssetCatalog,
            Self::FloorplanGraph(_) => PortType::FloorplanGraph,
            Self::Custom { mime, .. } => PortType::Custom(mime.clone()),
        }
    }

    pub fn to_wire(&self) -> WirePortData {
        match self {
            Self::SceneIr(v) => WirePortData::SceneIr((**v).clone()),
            Self::Heightfield(v) => WirePortData::Heightfield((**v).clone()),
            Self::Polygon2D(v) => WirePortData::Polygon2D((**v).clone()),
            Self::CurveSet(v) => WirePortData::CurveSet((**v).clone()),
            Self::PointCloud(v) => WirePortData::PointCloud((**v).clone()),
            Self::AssetCatalog(v) => WirePortData::AssetCatalog((**v).clone()),
            Self::FloorplanGraph(v) => WirePortData::FloorplanGraph((**v).clone()),
            Self::Custom { mime, bytes } => WirePortData::Custom {
                mime: mime.clone(),
                bytes: (**bytes).clone(),
            },
        }
    }

    pub fn from_wire(wire: WirePortData) -> Self {
        match wire {
            WirePortData::SceneIr(mut s) => {
                s.finalize();
                Self::SceneIr(Arc::new(s))
            }
            WirePortData::Heightfield(v) => Self::Heightfield(Arc::new(v)),
            WirePortData::Polygon2D(v) => Self::Polygon2D(Arc::new(v)),
            WirePortData::CurveSet(v) => Self::CurveSet(Arc::new(v)),
            WirePortData::PointCloud(v) => Self::PointCloud(Arc::new(v)),
            WirePortData::AssetCatalog(v) => Self::AssetCatalog(Arc::new(v)),
            WirePortData::FloorplanGraph(v) => Self::FloorplanGraph(Arc::new(v)),
            WirePortData::Custom { mime, bytes } => Self::Custom {
                mime,
                bytes: Arc::new(bytes),
            },
        }
    }

    /// Deterministic BLAKE3 content hash used to build upstream-aware cache keys.
    pub fn content_hash(&self) -> [u8; 32] {
        match self {
            Self::SceneIr(s) => {
                if s.content_hash != [0u8; 32] {
                    s.content_hash
                } else {
                    s.compute_content_hash()
                }
            }
            Self::Heightfield(hf) => hash_serializable("Heightfield", hf.as_ref()),
            Self::Polygon2D(poly) => hash_serializable("Polygon2D", poly.as_ref()),
            Self::CurveSet(cs) => hash_serializable("CurveSet", cs.as_ref()),
            Self::PointCloud(pc) => hash_serializable("PointCloud", pc.as_ref()),
            Self::AssetCatalog(cat) => hash_serializable("AssetCatalog", cat.as_ref()),
            Self::FloorplanGraph(fp) => hash_serializable("FloorplanGraph", fp.as_ref()),
            Self::Custom { mime, bytes } => {
                let mut h = blake3::Hasher::new();
                h.update(b"Custom:");
                h.update(mime.as_bytes());
                h.update(bytes.as_slice());
                *h.finalize().as_bytes()
            }
        }
    }
}

fn hash_serializable<T: serde::Serialize>(tag: &str, value: &T) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(tag.as_bytes());
    h.update(b":");
    if let Ok(bytes) = serde_json::to_vec(value) {
        h.update(&bytes);
    }
    *h.finalize().as_bytes()
}

/// Map of port names to zero, one, or many connected `PortData` payloads.
#[derive(Debug, Clone, Default)]
pub struct PortMap {
    ports: BTreeMap<String, Vec<PortData>>,
}

impl PortMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_single(&mut self, name: impl Into<String>, data: PortData) {
        self.ports.insert(name.into(), vec![data]);
    }

    pub fn push(&mut self, name: impl Into<String>, data: PortData) {
        self.ports.entry(name.into()).or_default().push(data);
    }

    pub fn get_all(&self, name: &str) -> &[PortData] {
        self.ports.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn get_single(&self, name: &str) -> Option<&PortData> {
        self.ports.get(name).and_then(|v| v.first())
    }

    pub fn get_scene(&self, name: &str) -> Option<&Arc<SceneIr>> {
        match self.get_single(name) {
            Some(PortData::SceneIr(s)) => Some(s),
            _ => None,
        }
    }

    pub fn get_heightfield(&self, name: &str) -> Option<&Arc<HeightfieldData>> {
        match self.get_single(name) {
            Some(PortData::Heightfield(hf)) => Some(hf),
            _ => None,
        }
    }

    pub fn get_catalog(&self, name: &str) -> Option<&Arc<AssetCatalog>> {
        match self.get_single(name) {
            Some(PortData::AssetCatalog(c)) => Some(c),
            _ => None,
        }
    }

    pub fn get_floorplan(&self, name: &str) -> Option<&Arc<FloorplanGraphData>> {
        match self.get_single(name) {
            Some(PortData::FloorplanGraph(fp)) => Some(fp),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<PortData>)> {
        self.ports.iter()
    }
}
