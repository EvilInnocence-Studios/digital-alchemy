use std::collections::BTreeMap;
use std::sync::Arc;

use da_ir::{
    CurveSetData, FloorplanGraphData, GraphData, HeightfieldData, PointCloudData, Polygon2DData,
    SceneIr, SubdivisionAlgorithmData,
};
use da_plugin_sdk::WirePortData;
use da_schema::{AssetCatalog, ParamValue, PortType};

/// Typed runtime payload exchanged between DAG node ports.
#[derive(Debug, Clone)]
pub enum PortData {
    SceneIr(Arc<SceneIr>),
    Heightfield(Arc<HeightfieldData>),
    Polygon2D(Arc<Polygon2DData>),
    CurveSet(Arc<CurveSetData>),
    PointCloud(Arc<PointCloudData>),
    Graph(Arc<GraphData>),
    TagList(Arc<Vec<String>>),
    SubdivisionAlgorithm(Arc<SubdivisionAlgorithmData>),
    AssetCatalog(Arc<AssetCatalog>),
    FloorplanGraph(Arc<FloorplanGraphData>),
    Param {
        value: ParamValue,
        tags: Vec<String>,
    },
    Custom {
        mime: String,
        bytes: Arc<Vec<u8>>,
        tags: Vec<String>,
    },
}

impl PortData {
    pub fn param(value: ParamValue) -> Self {
        Self::Param {
            value,
            tags: Vec::new(),
        }
    }

    pub fn port_type(&self) -> PortType {
        match self {
            Self::SceneIr(_) => PortType::SceneIr,
            Self::Heightfield(_) => PortType::Heightfield,
            Self::Polygon2D(_) => PortType::Polygon2D,
            Self::CurveSet(_) => PortType::CurveSet,
            Self::PointCloud(_) => PortType::PointCloud,
            Self::Graph(_) => PortType::Graph,
            Self::TagList(_) => PortType::TagList,
            Self::SubdivisionAlgorithm(_) => PortType::SubdivisionAlgorithm,
            Self::AssetCatalog(_) => PortType::AssetCatalog,
            Self::FloorplanGraph(_) => PortType::FloorplanGraph,
            Self::Param { value, .. } => match value {
                ParamValue::Bool(_) => PortType::Bool,
                ParamValue::Int(_) => PortType::Int,
                ParamValue::Float(_) => PortType::Float,
                ParamValue::String(_) => PortType::String,
                ParamValue::Vec2(_) => PortType::Vec2,
                ParamValue::Vec3(_) => PortType::Vec3,
                ParamValue::ColorRgba(_) => PortType::ColorRgba,
                ParamValue::AssetQuery(_) => PortType::TagList,
                ParamValue::CurveRamp(_) => PortType::Custom("curve_ramp".to_string()),
            },
            Self::Custom { mime, .. } => PortType::Custom(mime.clone()),
        }
    }

    /// Returns the universal optional tag list attached to this data object.
    pub fn tags(&self) -> &[String] {
        match self {
            Self::SceneIr(v) => &v.tags,
            Self::Heightfield(v) => &v.tags,
            Self::Polygon2D(v) => &v.tags,
            Self::CurveSet(v) => &v.tags,
            Self::PointCloud(v) => &v.tags,
            Self::Graph(v) => &v.tags,
            Self::TagList(v) => v.as_slice(),
            Self::SubdivisionAlgorithm(v) => &v.tags,
            Self::AssetCatalog(v) => &v.tags,
            Self::FloorplanGraph(v) => &v.tags,
            Self::Param { tags, .. } => tags.as_slice(),
            Self::Custom { tags, .. } => tags.as_slice(),
        }
    }

    /// Returns a copy of this data object with its universal `tags` list replaced.
    pub fn with_tags(&self, tags: Vec<String>) -> Self {
        match self {
            Self::SceneIr(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                cloned.content_hash = cloned.compute_content_hash();
                Self::SceneIr(Arc::new(cloned))
            }
            Self::Heightfield(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::Heightfield(Arc::new(cloned))
            }
            Self::Polygon2D(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::Polygon2D(Arc::new(cloned))
            }
            Self::CurveSet(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::CurveSet(Arc::new(cloned))
            }
            Self::PointCloud(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::PointCloud(Arc::new(cloned))
            }
            Self::Graph(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::Graph(Arc::new(cloned))
            }
            Self::TagList(_) => Self::TagList(Arc::new(tags)),
            Self::SubdivisionAlgorithm(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::SubdivisionAlgorithm(Arc::new(cloned))
            }
            Self::AssetCatalog(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::AssetCatalog(Arc::new(cloned))
            }
            Self::FloorplanGraph(v) => {
                let mut cloned = (**v).clone();
                cloned.tags = tags;
                Self::FloorplanGraph(Arc::new(cloned))
            }
            Self::Param { value, .. } => Self::Param {
                value: value.clone(),
                tags,
            },
            Self::Custom { mime, bytes, .. } => Self::Custom {
                mime: mime.clone(),
                bytes: bytes.clone(),
                tags,
            },
        }
    }

    pub fn to_wire(&self) -> WirePortData {
        match self {
            Self::SceneIr(v) => WirePortData::SceneIr((**v).clone()),
            Self::Heightfield(v) => WirePortData::Heightfield((**v).clone()),
            Self::Polygon2D(v) => WirePortData::Polygon2D((**v).clone()),
            Self::CurveSet(v) => WirePortData::CurveSet((**v).clone()),
            Self::PointCloud(v) => WirePortData::PointCloud((**v).clone()),
            Self::Graph(v) => WirePortData::Graph((**v).clone()),
            Self::TagList(v) => WirePortData::TagList((**v).clone()),
            Self::SubdivisionAlgorithm(v) => WirePortData::SubdivisionAlgorithm((**v).clone()),
            Self::AssetCatalog(v) => WirePortData::AssetCatalog((**v).clone()),
            Self::FloorplanGraph(v) => WirePortData::FloorplanGraph((**v).clone()),
            Self::Param { value, tags } => WirePortData::Param {
                value: value.clone(),
                tags: tags.clone(),
            },
            Self::Custom { mime, bytes, tags } => WirePortData::Custom {
                mime: mime.clone(),
                bytes: (**bytes).clone(),
                tags: tags.clone(),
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
            WirePortData::Graph(v) => Self::Graph(Arc::new(v)),
            WirePortData::TagList(v) => Self::TagList(Arc::new(v)),
            WirePortData::SubdivisionAlgorithm(v) => Self::SubdivisionAlgorithm(Arc::new(v)),
            WirePortData::AssetCatalog(v) => Self::AssetCatalog(Arc::new(v)),
            WirePortData::FloorplanGraph(v) => Self::FloorplanGraph(Arc::new(v)),
            WirePortData::Param { value, tags } => Self::Param { value, tags },
            WirePortData::Custom { mime, bytes, tags } => Self::Custom {
                mime,
                bytes: Arc::new(bytes),
                tags,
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
            Self::Graph(g) => hash_serializable("Graph", g.as_ref()),
            Self::TagList(tl) => hash_serializable("TagList", tl.as_ref()),
            Self::SubdivisionAlgorithm(sa) => hash_serializable("SubdivisionAlgorithm", sa.as_ref()),
            Self::AssetCatalog(cat) => hash_serializable("AssetCatalog", cat.as_ref()),
            Self::FloorplanGraph(fp) => hash_serializable("FloorplanGraph", fp.as_ref()),
            Self::Param { value, tags } => hash_serializable("Param", &(value, tags)),
            Self::Custom { mime, bytes, tags } => {
                let mut h = blake3::Hasher::new();
                h.update(b"Custom:");
                h.update(mime.as_bytes());
                h.update(bytes.as_slice());
                for t in tags {
                    h.update(b"#");
                    h.update(t.as_bytes());
                }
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

    pub fn get_polygon(&self, name: &str) -> Option<&Arc<Polygon2DData>> {
        match self.get_single(name) {
            Some(PortData::Polygon2D(p)) => Some(p),
            _ => None,
        }
    }

    pub fn get_polygons(&self, name: &str) -> Vec<&Arc<Polygon2DData>> {
        self.get_all(name)
            .iter()
            .filter_map(|d| match d {
                PortData::Polygon2D(p) => Some(p),
                _ => None,
            })
            .collect()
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

    pub fn get_graph(&self, name: &str) -> Option<&Arc<GraphData>> {
        match self.get_single(name) {
            Some(PortData::Graph(g)) => Some(g),
            _ => None,
        }
    }

    pub fn get_tag_list(&self, name: &str) -> Option<&Arc<Vec<String>>> {
        match self.get_single(name) {
            Some(PortData::TagList(tl)) => Some(tl),
            _ => None,
        }
    }

    pub fn get_subdivision_algorithm(&self, name: &str) -> Option<&Arc<SubdivisionAlgorithmData>> {
        match self.get_single(name) {
            Some(PortData::SubdivisionAlgorithm(sa)) => Some(sa),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<PortData>)> {
        self.ports.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_port_roundtrips_wire_type_and_hash() {
        let mut g = GraphData::new("edge_graph");
        let a = g.add_vertex([0.0, 0.0, 0.0]);
        let b = g.add_vertex([12.0, 0.0, 0.0]);
        g.add_edge(a, b, false);

        let port = PortData::Graph(Arc::new(g.clone())).with_tags(vec!["perimeter".to_string()]);
        assert_eq!(port.port_type(), PortType::Graph);
        assert_eq!(port.tags(), &["perimeter".to_string()]);
        assert_eq!(PortType::parse("Graph").unwrap(), PortType::Graph);

        let wire = port.to_wire();
        let rt = PortData::from_wire(wire);
        assert_eq!(port.content_hash(), rt.content_hash());
        assert_eq!(rt.tags(), &["perimeter".to_string()]);

        let mut map = PortMap::new();
        map.insert_single("edge_graph", rt);
        assert_eq!(map.get_graph("edge_graph").unwrap().tags, vec!["perimeter"]);
    }
}
