//! Floorplan room subdivision and constraint-based interior furniture placement solver.

use da_ir::{PortalDef, PortalKind, RoomDef};
use rand::Rng;
use rand_chacha::ChaCha8Rng;

use crate::spatial::Aabb2;

/// A placed furniture or prop item resolved by the constraint solver in canonical meters.
#[derive(Debug, Clone)]
pub struct PlacedItem {
    pub item_id: String,
    pub category: String,
    pub tags: Vec<String>,
    pub position: [f32; 3],
    pub yaw: f32,
    pub extents: [f32; 3],
    pub surface_top_y: Option<f32>,
}

/// Deterministically subdivides a rectangular building floor into semantic rooms with door portals.
pub fn subdivide_floor_rooms(
    floor_index: u32,
    origin_y: f32,
    ceiling_height: f32,
    inner_width: f32,
    inner_depth: f32,
    rng: &mut ChaCha8Rng,
) -> Vec<RoomDef> {
    let hw = (inner_width * 0.5).max(1.5);
    let hd = (inner_depth * 0.5).max(1.5);

    // Small footprints remain a single studio room.
    if inner_width < 6.0 || inner_depth < 5.5 {
        return vec![RoomDef {
            id: format!("f{floor_index}_studio"),
            floor_index,
            room_type: if floor_index == 0 {
                "living".to_string()
            } else {
                "bedroom".to_string()
            },
            origin_y,
            ceiling_height,
            bounds_min_xz: [-hw, -hd],
            bounds_max_xz: [hw, hd],
            portals: vec![PortalDef {
                position: [0.0, origin_y, hd],
                normal_xz: [0.0, -1.0],
                width: 1.2,
                height: 2.15,
                kind: PortalKind::Door,
            }],
        }];
    }

    // Split along X and optionally along Z for 2-3 rooms per floor.
    let split_x = rng.gen_range(-0.12..0.12) * inner_width;
    let mut rooms = Vec::new();

    if floor_index == 0 {
        // Ground floor: Living room (+X or -X) + Kitchen/Dining.
        rooms.push(RoomDef {
            id: format!("f{floor_index}_living"),
            floor_index,
            room_type: "living".to_string(),
            origin_y,
            ceiling_height,
            bounds_min_xz: [-hw, -hd],
            bounds_max_xz: [split_x - 0.1, hd],
            portals: vec![
                PortalDef {
                    position: [(-hw + split_x) * 0.5, origin_y, hd],
                    normal_xz: [0.0, -1.0],
                    width: 1.2,
                    height: 2.15,
                    kind: PortalKind::Door,
                },
                PortalDef {
                    position: [split_x - 0.1, origin_y, 0.0],
                    normal_xz: [-1.0, 0.0],
                    width: 1.1,
                    height: 2.1,
                    kind: PortalKind::Archway,
                },
            ],
        });
        rooms.push(RoomDef {
            id: format!("f{floor_index}_kitchen"),
            floor_index,
            room_type: "kitchen".to_string(),
            origin_y,
            ceiling_height,
            bounds_min_xz: [split_x + 0.1, -hd],
            bounds_max_xz: [hw, hd],
            portals: vec![PortalDef {
                position: [split_x + 0.1, origin_y, 0.0],
                normal_xz: [1.0, 0.0],
                width: 1.1,
                height: 2.1,
                kind: PortalKind::Archway,
            }],
        });
    } else {
        // Upper floors: Bedroom + Office/Study.
        rooms.push(RoomDef {
            id: format!("f{floor_index}_bedroom"),
            floor_index,
            room_type: "bedroom".to_string(),
            origin_y,
            ceiling_height,
            bounds_min_xz: [-hw, -hd],
            bounds_max_xz: [split_x - 0.1, hd],
            portals: vec![PortalDef {
                position: [split_x - 0.1, origin_y, 0.0],
                normal_xz: [-1.0, 0.0],
                width: 1.0,
                height: 2.1,
                kind: PortalKind::Door,
            }],
        });
        rooms.push(RoomDef {
            id: format!("f{floor_index}_office"),
            floor_index,
            room_type: "office".to_string(),
            origin_y,
            ceiling_height,
            bounds_min_xz: [split_x + 0.1, -hd],
            bounds_max_xz: [hw, hd],
            portals: vec![PortalDef {
                position: [split_x + 0.1, origin_y, 0.0],
                normal_xz: [1.0, 0.0],
                width: 1.0,
                height: 2.1,
                kind: PortalKind::Door,
            }],
        });
    }

    rooms
}

struct ItemTemplate {
    category: &'static str,
    tags: &'static [&'static str],
    extents: [f32; 3],
    wall_hug: bool,
    has_top_surface: bool,
}

fn templates_for_room(room_type: &str) -> &'static [ItemTemplate] {
    match room_type {
        "bedroom" => &[
            ItemTemplate {
                category: "bed",
                tags: &["furniture", "bed", "bedroom"],
                extents: [1.8, 0.65, 2.1],
                wall_hug: true,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "wardrobe",
                tags: &["furniture", "storage", "bedroom"],
                extents: [1.3, 2.0, 0.6],
                wall_hug: true,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "nightstand",
                tags: &["furniture", "table", "bedroom"],
                extents: [0.55, 0.55, 0.5],
                wall_hug: true,
                has_top_surface: true,
            },
            ItemTemplate {
                category: "chair",
                tags: &["furniture", "chair"],
                extents: [0.65, 0.85, 0.65],
                wall_hug: false,
                has_top_surface: false,
            },
        ],
        "kitchen" => &[
            ItemTemplate {
                category: "counter",
                tags: &["furniture", "counter", "kitchen"],
                extents: [2.2, 0.9, 0.65],
                wall_hug: true,
                has_top_surface: true,
            },
            ItemTemplate {
                category: "dining_table",
                tags: &["furniture", "table", "dining"],
                extents: [1.6, 0.78, 0.95],
                wall_hug: false,
                has_top_surface: true,
            },
            ItemTemplate {
                category: "chair",
                tags: &["furniture", "chair", "dining"],
                extents: [0.5, 0.88, 0.5],
                wall_hug: false,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "cabinet",
                tags: &["furniture", "storage", "kitchen"],
                extents: [1.1, 1.85, 0.55],
                wall_hug: true,
                has_top_surface: false,
            },
        ],
        "office" => &[
            ItemTemplate {
                category: "desk",
                tags: &["furniture", "desk", "office"],
                extents: [1.5, 0.76, 0.75],
                wall_hug: true,
                has_top_surface: true,
            },
            ItemTemplate {
                category: "bookshelf",
                tags: &["furniture", "storage", "office"],
                extents: [1.2, 1.95, 0.4],
                wall_hug: true,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "chair",
                tags: &["furniture", "chair", "office"],
                extents: [0.62, 0.95, 0.62],
                wall_hug: false,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "side_table",
                tags: &["furniture", "table"],
                extents: [0.65, 0.6, 0.65],
                wall_hug: true,
                has_top_surface: true,
            },
        ],
        _ => &[
            // Living room default.
            ItemTemplate {
                category: "sofa",
                tags: &["furniture", "sofa", "living"],
                extents: [2.1, 0.85, 0.92],
                wall_hug: true,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "coffee_table",
                tags: &["furniture", "table", "living"],
                extents: [1.2, 0.45, 0.68],
                wall_hug: false,
                has_top_surface: true,
            },
            ItemTemplate {
                category: "bookshelf",
                tags: &["furniture", "storage", "living"],
                extents: [1.2, 1.9, 0.42],
                wall_hug: true,
                has_top_surface: false,
            },
            ItemTemplate {
                category: "armchair",
                tags: &["furniture", "chair", "living"],
                extents: [0.85, 0.88, 0.85],
                wall_hug: false,
                has_top_surface: false,
            },
        ],
    }
}

/// Places furniture inside `room` respecting walls, non-overlap AABBs, and portal clearance zones.
pub fn solve_room_layout(
    room: &RoomDef,
    density: f32,
    rng: &mut ChaCha8Rng,
) -> Vec<PlacedItem> {
    let room_box = Aabb2 {
        min: room.bounds_min_xz,
        max: room.bounds_max_xz,
    }
    .inset(0.15);

    if room_box.max[0] - room_box.min[0] < 1.2 || room_box.max[1] - room_box.min[1] < 1.2 {
        return Vec::new();
    }

    // Reserve 1.1m clearance zones in front of every door/archway portal.
    let mut occupied: Vec<Aabb2> = room
        .portals
        .iter()
        .map(|p| {
            let cx = p.position[0] + p.normal_xz[0] * 0.65;
            let cz = p.position[2] + p.normal_xz[1] * 0.65;
            Aabb2::from_center_extents([cx, cz], [0.75, 0.75])
        })
        .collect();

    let templates = templates_for_room(&room.room_type);
    let target_count = ((templates.len() as f32) * density.clamp(0.25, 1.5))
        .round()
        .max(1.0) as usize;

    let mut placed = Vec::new();
    for idx in 0..target_count {
        let tmpl = &templates[idx % templates.len()];
        let margin = 0.12f32;

        for _attempt in 0..24 {
            // Choose wall alignment (0: -Z, 1: +Z, 2: -X, 3: +X) or free interior placement.
            let wall_side = rng.gen_range(0..4);
            let (yaw, hx, hz) = match wall_side {
                0 => (0.0f32, tmpl.extents[0] * 0.5, tmpl.extents[2] * 0.5),
                1 => (std::f32::consts::PI, tmpl.extents[0] * 0.5, tmpl.extents[2] * 0.5),
                2 => (std::f32::consts::FRAC_PI_2, tmpl.extents[2] * 0.5, tmpl.extents[0] * 0.5),
                _ => (-std::f32::consts::FRAC_PI_2, tmpl.extents[2] * 0.5, tmpl.extents[0] * 0.5),
            };

            let x_lo = room_box.min[0] + hx;
            let x_hi = room_box.max[0] - hx;
            let z_lo = room_box.min[1] + hz;
            let z_hi = room_box.max[1] - hz;
            if x_lo >= x_hi || z_lo >= z_hi {
                continue;
            }

            let (cx, cz) = if tmpl.wall_hug {
                match wall_side {
                    0 => (rng.gen_range(x_lo..x_hi), z_lo),
                    1 => (rng.gen_range(x_lo..x_hi), z_hi),
                    2 => (x_lo, rng.gen_range(z_lo..z_hi)),
                    _ => (x_hi, rng.gen_range(z_lo..z_hi)),
                }
            } else {
                let inset_x0 = (x_lo + 0.45).min((x_lo + x_hi) * 0.5);
                let inset_x1 = (x_hi - 0.45).max((x_lo + x_hi) * 0.5);
                let inset_z0 = (z_lo + 0.45).min((z_lo + z_hi) * 0.5);
                let inset_z1 = (z_hi - 0.45).max((z_lo + z_hi) * 0.5);
                let cx = if inset_x0 < inset_x1 {
                    rng.gen_range(inset_x0..inset_x1)
                } else {
                    0.5 * (x_lo + x_hi)
                };
                let cz = if inset_z0 < inset_z1 {
                    rng.gen_range(inset_z0..inset_z1)
                } else {
                    0.5 * (z_lo + z_hi)
                };
                (cx, cz)
            };

            let cand = Aabb2::from_center_extents([cx, cz], [hx + margin, hz + margin]);
            if !occupied.iter().any(|o| o.intersects(&cand)) {
                occupied.push(cand);
                placed.push(PlacedItem {
                    item_id: format!("{}_{}_{}", room.id, tmpl.category, idx),
                    category: tmpl.category.to_string(),
                    tags: tmpl.tags.iter().map(|s| (*s).to_string()).collect(),
                    position: [cx, room.origin_y, cz],
                    yaw,
                    extents: tmpl.extents,
                    surface_top_y: tmpl.has_top_surface.then_some(room.origin_y + tmpl.extents[1]),
                });
                break;
            }
        }
    }

    placed
}
