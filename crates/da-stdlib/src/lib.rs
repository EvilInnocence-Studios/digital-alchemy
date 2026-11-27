//! Shared DA Standard Library (`da-stdlib`):
//! deterministic hierarchical RNG, platform-independent noise, parametric
//! quad-friendly geometry builders, spatial queries, Poisson-disk scattering,
//! room layout solvers, botanical branching, and asset catalog query helpers.

pub mod botany;
pub mod catalog;
pub mod geometry;
pub mod layout;
pub mod noise;
pub mod polygon2d;
pub mod rng;
pub mod scatter;
pub mod spatial;

pub use botany::{TreeBuildOutput, TreeSpecies, build_tree_prototype};
pub use catalog::query_catalog;
pub use geometry::{box_mesh, compute_vertex_normals, extrude_polygon_2d, grid_mesh, merge_meshes};
pub use layout::{PlacedItem, solve_room_layout, subdivide_floor_rooms};
pub use noise::{fbm_2d, perlin_2d, ridged_fbm_2d, worley_2d};
pub use polygon2d::{
    OrientedFrame2D, chamfer_polygon_2d, ensure_ccw_xz, inset_polygon_2d, loft_polygon_ring,
    oriented_frame_2d, polygon_bounds_2d, polygon_centroid_2d, rect_polygon_2d,
    scale_rotate_polygon_2d, signed_area_xz, triangulate_polygon_2d,
};
pub use rng::SeedStream;
pub use scatter::poisson_disk_2d;
pub use spatial::{Aabb2, point_in_polygon_2d};
