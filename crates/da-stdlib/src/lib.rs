//! Shared DA Standard Library (`da-stdlib`):
//! deterministic hierarchical RNG, platform-independent noise, parametric
//! quad-friendly geometry builders, spatial queries, Poisson-disk scattering,
//! room layout solvers, botanical branching, and asset catalog query helpers.

pub mod botany;
pub mod catalog;
pub mod geometry;
pub mod layout;
pub mod noise;
pub mod rng;
pub mod scatter;
pub mod spatial;

pub use botany::{TreeBuildOutput, TreeSpecies, build_tree_prototype};
pub use catalog::query_catalog;
pub use geometry::{box_mesh, compute_vertex_normals, extrude_polygon_2d, grid_mesh, merge_meshes};
pub use layout::{PlacedItem, solve_room_layout, subdivide_floor_rooms};
pub use noise::{fbm_2d, perlin_2d, ridged_fbm_2d, worley_2d};
pub use rng::SeedStream;
pub use scatter::poisson_disk_2d;
pub use spatial::{Aabb2, point_in_polygon_2d};
