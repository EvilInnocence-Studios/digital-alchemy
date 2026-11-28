//! Universal Intermediate Representation (Scene IR) for the DA framework.
//!
//! All coordinates in `SceneIr` are strictly canonical:
//! - Right-Handed, Y-Up (`+X` right, `+Y` up, `-Z` forward)
//! - Units in **meters** (`1.0 == 1m`)
//! - Counter-Clockwise (CCW) front-face winding
//! - UV origin at bottom-left `(0.0, 0.0)`

pub mod convert;
pub mod export_duf;
pub mod export_gltf;
pub mod export_obj;
pub mod export_usd;

use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use convert::{BasisConverter, TargetHost, TriangulatedMesh, triangulate_mesh};
pub use export_duf::export_duf;
pub use export_gltf::export_glb;
pub use export_obj::export_obj;
pub use export_usd::export_usda;

pub const SCENE_IR_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum IrError {
    #[error("Invalid index {index} for {kind} (len {len})")]
    InvalidIndex {
        kind: &'static str,
        index: usize,
        len: usize,
    },
    #[error("Mesh '{mesh_id}' has inconsistent polygon data: {reason}")]
    InvalidMesh { mesh_id: String, reason: String },
    #[error("Export error: {0}")]
    Export(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Axis-aligned bounding box in canonical meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb3 {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb3 {
    pub const EMPTY: Self = Self {
        min: [f32::INFINITY; 3],
        max: [f32::NEG_INFINITY; 3],
    };

    pub fn new(min: [f32; 3], max: [f32; 3]) -> Self {
        Self { min, max }
    }

    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1] || self.min[2] > self.max[2]
    }

    pub fn expand_point(&mut self, p: [f32; 3]) {
        for i in 0..3 {
            if p[i] < self.min[i] {
                self.min[i] = p[i];
            }
            if p[i] > self.max[i] {
                self.max[i] = p[i];
            }
        }
    }

    pub fn expand_aabb(&mut self, other: &Aabb3) {
        if other.is_empty() {
            return;
        }
        self.expand_point(other.min);
        self.expand_point(other.max);
    }

    pub fn extents(&self) -> [f32; 3] {
        if self.is_empty() {
            [0.0; 3]
        } else {
            [
                self.max[0] - self.min[0],
                self.max[1] - self.min[1],
                self.max[2] - self.min[2],
            ]
        }
    }
}

impl Default for Aabb3 {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Local TRS transform in canonical RH Y-Up meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translation: [f32; 3],
    /// Unit quaternion `[x, y, z, w]`.
    pub rotation_xyzw: [f32; 4],
    pub scale: [f32; 3],
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: [0.0, 0.0, 0.0],
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };

    pub fn from_translation(t: [f32; 3]) -> Self {
        Self {
            translation: t,
            ..Self::IDENTITY
        }
    }

    pub fn to_mat4(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            Vec3::from_array(self.scale),
            Quat::from_array(self.rotation_xyzw).normalize(),
            Vec3::from_array(self.translation),
        )
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SocketDef {
    pub name: String,
    pub transform: Transform,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubdHint {
    #[default]
    None,
    CatmullClark {
        level: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeCrease {
    pub v0: u32,
    pub v1: u32,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UvSet {
    pub name: String,
    /// Per-vertex UV coordinates (length == `positions.len()`).
    pub coords: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorChannel {
    pub name: String,
    /// Per-vertex RGBA linear color `[r, g, b, a]` in `0.0..=1.0`.
    pub colors: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinBinding {
    pub skeleton_index: u32,
    /// Up to 4 influencing joint indices per vertex.
    pub joint_indices: Vec<[u16; 4]>,
    /// Up to 4 normalized joint weights per vertex.
    pub joint_weights: Vec<[f32; 4]>,
}

/// Structure-of-Arrays polygon mesh preserving quads & ngons for DCC/SubD hosts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshData {
    pub id: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 4]>,
    pub uv_sets: Vec<UvSet>,
    pub vertex_colors: Vec<ColorChannel>,
    /// Number of corners per polygon face (3 = tri, 4 = quad, N = ngon).
    pub face_vertex_counts: Vec<u32>,
    /// Flattened corner indices referencing `positions` (length == sum of `face_vertex_counts`).
    pub face_vertex_indices: Vec<u32>,
    /// Per-face index into `SceneIr::materials` (empty => default material 0).
    pub face_material_indices: Vec<u32>,
    pub edge_creases: Vec<EdgeCrease>,
    pub subd_hint: SubdHint,
    pub skin_binding: Option<SkinBinding>,
}

impl MeshData {
    pub fn aabb(&self) -> Aabb3 {
        let mut bb = Aabb3::EMPTY;
        for &p in &self.positions {
            bb.expand_point(p);
        }
        bb
    }

    pub fn validate(&self) -> Result<(), IrError> {
        let expected_corners: usize = self.face_vertex_counts.iter().map(|&c| c as usize).sum();
        if expected_corners != self.face_vertex_indices.len() {
            return Err(IrError::InvalidMesh {
                mesh_id: self.id.clone(),
                reason: format!(
                    "sum(face_vertex_counts)={expected_corners} != face_vertex_indices.len()={}",
                    self.face_vertex_indices.len()
                ),
            });
        }
        let v_len = self.positions.len();
        for &idx in &self.face_vertex_indices {
            if (idx as usize) >= v_len {
                return Err(IrError::InvalidMesh {
                    mesh_id: self.id.clone(),
                    reason: format!("vertex index {idx} out of range (positions={v_len})"),
                });
            }
        }
        if !self.normals.is_empty() && self.normals.len() != v_len {
            return Err(IrError::InvalidMesh {
                mesh_id: self.id.clone(),
                reason: format!(
                    "normals.len()={} != positions.len()={v_len}",
                    self.normals.len()
                ),
            });
        }
        if !self.face_material_indices.is_empty()
            && self.face_material_indices.len() != self.face_vertex_counts.len()
        {
            return Err(IrError::InvalidMesh {
                mesh_id: self.id.clone(),
                reason: format!(
                    "face_material_indices.len()={} != face count {}",
                    self.face_material_indices.len(),
                    self.face_vertex_counts.len()
                ),
            });
        }
        Ok(())
    }
}

/// 2D elevation grid with optional named splat/biome mask layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeightfieldData {
    pub id: String,
    pub width: u32,
    pub depth: u32,
    /// World-space horizontal extent `[size_x, size_z]` in meters.
    pub world_size_xz: [f32; 2],
    /// World-space minimum corner `[origin_x, origin_y, origin_z]` in meters.
    pub origin: [f32; 3],
    /// Row-major `width * depth` elevation samples in meters.
    pub heights: Vec<f32>,
    /// Named 0..1 mask layers (e.g., `"grass"`, `"rock"`, `"snow"`, `"road_exclusion"`).
    #[serde(default)]
    pub masks: BTreeMap<String, Vec<f32>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl HeightfieldData {
    /// Bilinearly samples height in canonical world space `(x, z)`.
    pub fn sample_height(&self, x: f32, z: f32) -> f32 {
        if self.width < 2 || self.depth < 2 || self.heights.is_empty() {
            return self.origin[1];
        }
        let u = ((x - self.origin[0]) / self.world_size_xz[0]).clamp(0.0, 1.0);
        let v = ((z - self.origin[2]) / self.world_size_xz[1]).clamp(0.0, 1.0);
        let fx = u * (self.width - 1) as f32;
        let fz = v * (self.depth - 1) as f32;
        let x0 = (fx.floor() as u32).min(self.width - 2);
        let z0 = (fz.floor() as u32).min(self.depth - 2);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let idx = |cx: u32, cz: u32| (cz * self.width + cx) as usize;
        let h00 = self.heights[idx(x0, z0)];
        let h10 = self.heights[idx(x0 + 1, z0)];
        let h01 = self.heights[idx(x0, z0 + 1)];
        let h11 = self.heights[idx(x0 + 1, z0 + 1)];

        let hx0 = h00 + (h10 - h00) * tx;
        let hx1 = h01 + (h11 - h01) * tx;
        self.origin[1] + hx0 + (hx1 - hx0) * tz
    }

    pub fn aabb(&self) -> Aabb3 {
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &h in &self.heights {
            let y = self.origin[1] + h;
            if y < min_y {
                min_y = y;
            }
            if y > max_y {
                max_y = y;
            }
        }
        if !min_y.is_finite() {
            return Aabb3::EMPTY;
        }
        Aabb3::new(
            [self.origin[0], min_y, self.origin[2]],
            [
                self.origin[0] + self.world_size_xz[0],
                max_y,
                self.origin[2] + self.world_size_xz[1],
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurveData {
    pub closed: bool,
    pub points: Vec<[f32; 3]>,
    #[serde(default)]
    pub radii: Vec<f32>,
}

/// 2D polygon in canonical XZ meters with optional semantic tags.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Polygon2DData {
    pub points: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Polygon2DData {
    pub fn new(points: Vec<[f32; 2]>) -> Self {
        Self {
            points,
            tags: Vec::new(),
        }
    }

    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }
}

impl From<Vec<[f32; 2]>> for Polygon2DData {
    fn from(points: Vec<[f32; 2]>) -> Self {
        Self::new(points)
    }
}

impl std::ops::Deref for Polygon2DData {
    type Target = Vec<[f32; 2]>;

    fn deref(&self) -> &Self::Target {
        &self.points
    }
}

/// Pluggable polygon subdivision algorithm configuration passed over `SubdivisionAlgorithm` ports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubdivisionAlgorithmSpec {
    Grid {
        mode: String,
        rows: u32,
        cols: u32,
        target_width: f32,
        target_depth: f32,
        jitter: f32,
        merge_chance: f32,
    },
    Bsp {
        min_width: f32,
        min_area: f32,
        max_depth: u32,
        split_ratio_min: f32,
        split_ratio_max: f32,
        prefer_longest_axis: bool,
    },
    Perimeter {
        lot_width_min: f32,
        lot_width_max: f32,
        lot_depth: f32,
        emit_courtyard: bool,
        courtyard_inset: f32,
    },
    Voronoi {
        cell_count: u32,
        lloyd_relaxation: u32,
    },
}

impl Default for SubdivisionAlgorithmSpec {
    fn default() -> Self {
        Self::Bsp {
            min_width: 14.0,
            min_area: 260.0,
            max_depth: 4,
            split_ratio_min: 0.35,
            split_ratio_max: 0.65,
            prefer_longest_axis: true,
        }
    }
}

/// Strategy descriptor emitted by `com.da.algo.subdivide.*` nodes and consumed by `com.da.util.polygon_subdivide`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubdivisionAlgorithmData {
    pub spec: SubdivisionAlgorithmSpec,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CurveSetData {
    pub id: String,
    pub curves: Vec<CurveData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PointCloudData {
    pub id: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub scales: Vec<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

fn default_edge_weight() -> f32 {
    1.0
}

/// A vertex in a general-purpose spatial/topological graph (canonical RH Y-Up meters).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphVertex {
    pub position: [f32; 3],
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
}

/// An undirected or directed edge connecting two vertices in a `GraphData`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdgeData {
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub directed: bool,
    #[serde(default = "default_edge_weight")]
    pub weight: f32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
}

/// General-purpose spatial and topological graph exchanged between DAG nodes
/// (e.g., polygon subdivision edge graphs, street/road networks, river drainage trees,
/// or parcel/room adjacency graphs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphData {
    pub id: String,
    pub vertices: Vec<GraphVertex>,
    pub edges: Vec<GraphEdgeData>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl GraphData {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    pub fn add_vertex(&mut self, position: [f32; 3]) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(GraphVertex {
            position,
            tags: BTreeMap::new(),
        });
        idx
    }

    pub fn add_edge(&mut self, from: u32, to: u32, directed: bool) -> usize {
        let idx = self.edges.len();
        self.edges.push(GraphEdgeData {
            from,
            to,
            directed,
            weight: 1.0,
            tags: BTreeMap::new(),
        });
        idx
    }

    pub fn aabb(&self) -> Aabb3 {
        let mut bb = Aabb3::EMPTY;
        for v in &self.vertices {
            bb.expand_point(v.position);
        }
        bb
    }

    pub fn validate(&self) -> Result<(), IrError> {
        let len = self.vertices.len();
        for edge in &self.edges {
            if (edge.from as usize) >= len {
                return Err(IrError::InvalidIndex {
                    kind: "graph.edge.from",
                    index: edge.from as usize,
                    len,
                });
            }
            if (edge.to as usize) >= len {
                return Err(IrError::InvalidIndex {
                    kind: "graph.edge.to",
                    index: edge.to as usize,
                    len,
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstancePrototype {
    Mesh(u32),
    AssetRef(u32),
}

/// Bulk SoA instance transform batch for high-count foliage, architectural trim, and props.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceBatch {
    pub id: String,
    pub prototype: InstancePrototype,
    pub translations: Vec<[f32; 3]>,
    pub rotations_xyzw: Vec<[f32; 4]>,
    pub scales: Vec<[f32; 3]>,
    #[serde(default)]
    pub per_instance_seed: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_instance_tint: Option<Vec<[f32; 4]>>,
}

impl InstanceBatch {
    pub fn len(&self) -> usize {
        self.translations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.translations.is_empty()
    }

    pub fn push_transform(&mut self, t: Transform, seed: u32) {
        self.translations.push(t.translation);
        self.rotations_xyzw.push(t.rotation_xyzw);
        self.scales.push(t.scale);
        self.per_instance_seed.push(seed);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDef {
    pub name: String,
    pub parent: Option<u32>,
    pub bind_transform: Transform,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkeletonData {
    pub id: String,
    pub joints: Vec<JointDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortalKind {
    Door,
    Window,
    Archway,
}

/// Architectural opening along a room wall in world-relative floorplan space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortalDef {
    pub position: [f32; 3],
    pub normal_xz: [f32; 2],
    pub width: f32,
    pub height: f32,
    pub kind: PortalKind,
}

/// Semantic interior room volume emitted by a Building/Floorplan generator and consumed by a Room generator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomDef {
    pub id: String,
    pub floor_index: u32,
    pub room_type: String,
    pub origin_y: f32,
    pub ceiling_height: f32,
    pub bounds_min_xz: [f32; 2],
    pub bounds_max_xz: [f32; 2],
    #[serde(default)]
    pub portals: Vec<PortalDef>,
}

/// Structured interior floorplan graph passed from Building generators to Room/Interior generators.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FloorplanGraphData {
    pub id: String,
    pub world_origin: [f32; 3],
    pub rooms: Vec<RoomDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Symbolic reference to a host-native asset with canonical bounds and optional proxy mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetRefData {
    pub uri: String,
    #[serde(default)]
    pub query_tags: Vec<String>,
    pub expected_bounds: Aabb3,
    pub fallback_mesh: Option<u32>,
}

/// Canonical OpenPBR / glTF PBR material definition with a semantic slot name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialDef {
    /// Semantic slot identifier (e.g., `"brick_wall"`, `"oak_bark"`). Host bridges check for
    /// an existing material with this name before creating a new shader.
    pub slot_name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
}

impl Default for MaterialDef {
    fn default() -> Self {
        Self {
            slot_name: "default_material".to_string(),
            base_color: [0.8, 0.8, 0.8, 1.0],
            metallic: 0.0,
            roughness: 0.7,
            emissive: [0.0, 0.0, 0.0],
            double_sided: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodePayload {
    None,
    Mesh(u32),
    Heightfield(u32),
    CurveSet(u32),
    PointCloud(u32),
    InstanceBatch(u32),
    AssetRef(u32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneNode {
    pub id: String,
    pub parent: Option<u32>,
    pub name: String,
    pub transform: Transform,
    pub payload: NodePayload,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sockets: Vec<SocketDef>,
}

/// Complete hierarchical Scene IR document exchanged between generators and host bridges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneIr {
    pub version: u32,
    pub content_hash: [u8; 32],
    pub bounds: Aabb3,
    pub nodes: Vec<SceneNode>,
    pub meshes: Vec<MeshData>,
    pub heightfields: Vec<HeightfieldData>,
    pub curves: Vec<CurveSetData>,
    pub point_clouds: Vec<PointCloudData>,
    pub instance_batches: Vec<InstanceBatch>,
    pub skeletons: Vec<SkeletonData>,
    pub asset_refs: Vec<AssetRefData>,
    pub materials: Vec<MaterialDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Default for SceneIr {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneIr {
    pub fn new() -> Self {
        Self {
            version: SCENE_IR_VERSION,
            content_hash: [0u8; 32],
            bounds: Aabb3::EMPTY,
            nodes: Vec::new(),
            meshes: Vec::new(),
            heightfields: Vec::new(),
            curves: Vec::new(),
            point_clouds: Vec::new(),
            instance_batches: Vec::new(),
            skeletons: Vec::new(),
            asset_refs: Vec::new(),
            materials: Vec::new(),
            tags: Vec::new(),
        }
    }

    pub fn add_material(&mut self, mat: MaterialDef) -> u32 {
        if let Some(pos) = self
            .materials
            .iter()
            .position(|m| m.slot_name == mat.slot_name && m == &mat)
        {
            return pos as u32;
        }
        let idx = self.materials.len() as u32;
        self.materials.push(mat);
        idx
    }

    pub fn add_mesh(&mut self, mesh: MeshData) -> u32 {
        let idx = self.meshes.len() as u32;
        self.meshes.push(mesh);
        idx
    }

    pub fn add_node(&mut self, node: SceneNode) -> u32 {
        let idx = self.nodes.len() as u32;
        self.nodes.push(node);
        idx
    }

    /// Merges another `SceneIr` into `self`, remapping all internal store indices.
    /// If `layer_name` is provided, root nodes of `other` are parented under a new layer group node.
    pub fn merge(&mut self, other: &SceneIr, layer_name: Option<&str>) {
        let node_base = self.nodes.len() as u32;
        let mesh_base = self.meshes.len() as u32;
        let hf_base = self.heightfields.len() as u32;
        let curve_base = self.curves.len() as u32;
        let pc_base = self.point_clouds.len() as u32;
        let inst_base = self.instance_batches.len() as u32;
        let skel_base = self.skeletons.len() as u32;
        let asset_base = self.asset_refs.len() as u32;

        // Remap materials (deduplicating exact matches).
        let mat_remap: Vec<u32> = other
            .materials
            .iter()
            .map(|m| self.add_material(m.clone()))
            .collect();

        // Remap skeletons.
        self.skeletons.extend(other.skeletons.iter().cloned());

        // Remap meshes.
        for mesh in &other.meshes {
            let mut m = mesh.clone();
            for mat_idx in &mut m.face_material_indices {
                if let Some(&mapped) = mat_remap.get(*mat_idx as usize) {
                    *mat_idx = mapped;
                }
            }
            if let Some(skin) = &mut m.skin_binding {
                skin.skeleton_index += skel_base;
            }
            self.meshes.push(m);
        }

        // Remap heightfields, curves, point clouds.
        self.heightfields.extend(other.heightfields.iter().cloned());
        self.curves.extend(other.curves.iter().cloned());
        self.point_clouds.extend(other.point_clouds.iter().cloned());

        // Remap asset refs.
        for a in &other.asset_refs {
            let mut cloned = a.clone();
            if let Some(fb) = &mut cloned.fallback_mesh {
                *fb += mesh_base;
            }
            self.asset_refs.push(cloned);
        }

        // Remap instance batches.
        for batch in &other.instance_batches {
            let mut b = batch.clone();
            b.prototype = match b.prototype {
                InstancePrototype::Mesh(idx) => InstancePrototype::Mesh(idx + mesh_base),
                InstancePrototype::AssetRef(idx) => InstancePrototype::AssetRef(idx + asset_base),
            };
            self.instance_batches.push(b);
        }

        // Optional layer root node.
        let (layer_root, actual_node_base) = if let Some(layer) = layer_name {
            let root_idx = self.add_node(SceneNode {
                id: format!("layer_{layer}_{node_base}"),
                parent: None,
                name: layer.to_string(),
                transform: Transform::IDENTITY,
                payload: NodePayload::None,
                tags: BTreeMap::from([("da_layer".to_string(), layer.to_string())]),
                sockets: Vec::new(),
            });
            (Some(root_idx), root_idx + 1)
        } else {
            (None, node_base)
        };

        // Remap scene nodes.
        for node in &other.nodes {
            let mut n = node.clone();
            n.parent = match n.parent {
                Some(p) => Some(p + actual_node_base),
                None => layer_root,
            };
            n.payload = match n.payload {
                NodePayload::None => NodePayload::None,
                NodePayload::Mesh(i) => NodePayload::Mesh(i + mesh_base),
                NodePayload::Heightfield(i) => NodePayload::Heightfield(i + hf_base),
                NodePayload::CurveSet(i) => NodePayload::CurveSet(i + curve_base),
                NodePayload::PointCloud(i) => NodePayload::PointCloud(i + pc_base),
                NodePayload::InstanceBatch(i) => NodePayload::InstanceBatch(i + inst_base),
                NodePayload::AssetRef(i) => NodePayload::AssetRef(i + asset_base),
            };
            self.nodes.push(n);
        }
    }

    /// Computes world matrices for every node (assuming parents appear before or cleanly in a DAG).
    pub fn world_matrices(&self) -> Vec<Mat4> {
        let mut mats = vec![None::<Mat4>; self.nodes.len()];
        for i in 0..self.nodes.len() {
            compute_world_mat(i, &self.nodes, &mut mats, 0);
        }
        mats.into_iter().map(|m| m.unwrap_or(Mat4::IDENTITY)).collect()
    }

    /// Recomputes world-space bounds and the deterministic BLAKE3 `content_hash`.
    pub fn finalize(&mut self) {
        self.bounds = self.compute_bounds();
        self.content_hash = self.compute_content_hash();
    }

    pub fn compute_bounds(&self) -> Aabb3 {
        let world_mats = self.world_matrices();
        let mut total = Aabb3::EMPTY;
        for (idx, node) in self.nodes.iter().enumerate() {
            let world = world_mats[idx];
            match node.payload {
                NodePayload::Mesh(mi) => {
                    if let Some(mesh) = self.meshes.get(mi as usize) {
                        for &p in &mesh.positions {
                            let wp = world.transform_point3(Vec3::from_array(p));
                            total.expand_point(wp.to_array());
                        }
                    }
                }
                NodePayload::Heightfield(hi) => {
                    if let Some(hf) = self.heightfields.get(hi as usize) {
                        let bb = hf.aabb();
                        if !bb.is_empty() {
                            expand_transformed_aabb(&mut total, &bb, world);
                        }
                    }
                }
                NodePayload::InstanceBatch(bi) => {
                    if let Some(batch) = self.instance_batches.get(bi as usize) {
                        let proto_bb = match batch.prototype {
                            InstancePrototype::Mesh(mi) => self
                                .meshes
                                .get(mi as usize)
                                .map(MeshData::aabb)
                                .unwrap_or(Aabb3::EMPTY),
                            InstancePrototype::AssetRef(ai) => self
                                .asset_refs
                                .get(ai as usize)
                                .map(|a| a.expected_bounds)
                                .unwrap_or(Aabb3::EMPTY),
                        };
                        if !proto_bb.is_empty() {
                            for i in 0..batch.len() {
                                let inst_t = Transform {
                                    translation: batch.translations[i],
                                    rotation_xyzw: batch.rotations_xyzw[i],
                                    scale: batch.scales[i],
                                };
                                let m = world * inst_t.to_mat4();
                                expand_transformed_aabb(&mut total, &proto_bb, m);
                            }
                        }
                    }
                }
                NodePayload::AssetRef(ai) => {
                    if let Some(a) = self.asset_refs.get(ai as usize)
                        && !a.expected_bounds.is_empty()
                    {
                        expand_transformed_aabb(&mut total, &a.expected_bounds, world);
                    }
                }
                _ => {}
            }
        }
        total
    }

    pub fn compute_content_hash(&self) -> [u8; 32] {
        let mut clone = self.clone();
        clone.content_hash = [0u8; 32];
        let bytes = serde_json::to_vec(&clone).unwrap_or_default();
        *blake3::hash(&bytes).as_bytes()
    }

    pub fn content_hash_hex(&self) -> String {
        blake3::Hash::from_bytes(self.content_hash).to_hex().to_string()
    }

    pub fn validate(&self) -> Result<(), IrError> {
        for mesh in &self.meshes {
            mesh.validate()?;
        }
        for node in &self.nodes {
            if let Some(p) = node.parent
                && (p as usize) >= self.nodes.len()
            {
                return Err(IrError::InvalidIndex {
                    kind: "node.parent",
                    index: p as usize,
                    len: self.nodes.len(),
                });
            }
            match node.payload {
                NodePayload::Mesh(i) if (i as usize) >= self.meshes.len() => {
                    return Err(IrError::InvalidIndex {
                        kind: "mesh",
                        index: i as usize,
                        len: self.meshes.len(),
                    });
                }
                NodePayload::InstanceBatch(i) if (i as usize) >= self.instance_batches.len() => {
                    return Err(IrError::InvalidIndex {
                        kind: "instance_batch",
                        index: i as usize,
                        len: self.instance_batches.len(),
                    });
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn compute_world_mat(idx: usize, nodes: &[SceneNode], cache: &mut [Option<Mat4>], depth: usize) -> Mat4 {
    if let Some(m) = cache[idx] {
        return m;
    }
    let local = nodes[idx].transform.to_mat4();
    let world = if depth < nodes.len()
        && let Some(parent) = nodes[idx].parent
        && (parent as usize) < nodes.len()
    {
        compute_world_mat(parent as usize, nodes, cache, depth + 1) * local
    } else {
        local
    };
    cache[idx] = Some(world);
    world
}

fn expand_transformed_aabb(dst: &mut Aabb3, bb: &Aabb3, m: Mat4) {
    for &x in &[bb.min[0], bb.max[0]] {
        for &y in &[bb.min[1], bb.max[1]] {
            for &z in &[bb.min[2], bb.max[2]] {
                let p = m.transform_point3(Vec3::new(x, y, z));
                dst.expand_point(p.to_array());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_data_validates_bounds_and_invalid_edges() {
        let mut g = GraphData::new("subdivision_edges");
        let v0 = g.add_vertex([0.0, 0.0, 0.0]);
        let v1 = g.add_vertex([10.0, 2.0, 4.0]);
        let e = g.add_edge(v0, v1, false);
        g.edges[e].tags.insert("role".to_string(), "interior".to_string());

        g.validate().unwrap();
        let bb = g.aabb();
        assert_eq!(bb.min, [0.0, 0.0, 0.0]);
        assert_eq!(bb.max, [10.0, 2.0, 4.0]);

        g.add_edge(v0, 99, true);
        assert!(g.validate().is_err());
    }
}
