//! Deterministic Bridson 2D Poisson-disk sampling with predicate filtering.

use rand::Rng;
use rand_chacha::ChaCha8Rng;

/// Generates blue-noise 2D sample points inside `[bounds_min..bounds_max]` separated by at least
/// `min_dist`, filtered by `accept_fn` (e.g. exclusion polygons, elevation/slope constraints).
pub fn poisson_disk_2d<F>(
    bounds_min: [f32; 2],
    bounds_max: [f32; 2],
    min_dist: f32,
    max_points: usize,
    rng: &mut ChaCha8Rng,
    accept_fn: F,
) -> Vec<[f32; 2]>
where
    F: Fn([f32; 2]) -> bool,
{
    if max_points == 0 || min_dist <= 0.0 {
        return Vec::new();
    }
    let width = (bounds_max[0] - bounds_min[0]).max(0.0);
    let depth = (bounds_max[1] - bounds_min[1]).max(0.0);
    if width <= 1e-4 || depth <= 1e-4 {
        return Vec::new();
    }

    let cell_size = min_dist / std::f32::consts::SQRT_2;
    let grid_w = ((width / cell_size).ceil() as usize).max(1);
    let grid_h = ((depth / cell_size).ceil() as usize).max(1);
    let mut grid: Vec<Option<usize>> = vec![None; grid_w * grid_h];

    let mut points: Vec<[f32; 2]> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let min_dist_sq = min_dist * min_dist;

    let to_cell = |p: [f32; 2]| -> (usize, usize) {
        let gx = (((p[0] - bounds_min[0]) / cell_size) as isize).clamp(0, grid_w as isize - 1);
        let gz = (((p[1] - bounds_min[1]) / cell_size) as isize).clamp(0, grid_h as isize - 1);
        (gx as usize, gz as usize)
    };

    let fits = |p: [f32; 2], points: &[[f32; 2]], grid: &[Option<usize>]| -> bool {
        if p[0] < bounds_min[0]
            || p[0] > bounds_max[0]
            || p[1] < bounds_min[1]
            || p[1] > bounds_max[1]
        {
            return false;
        }
        let (gx, gz) = to_cell(p);
        let x0 = gx.saturating_sub(2);
        let x1 = (gx + 2).min(grid_w - 1);
        let z0 = gz.saturating_sub(2);
        let z1 = (gz + 2).min(grid_h - 1);
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                if let Some(idx) = grid[cz * grid_w + cx] {
                    let q = points[idx];
                    let dx = p[0] - q[0];
                    let dz = p[1] - q[1];
                    if dx * dx + dz * dz < min_dist_sq {
                        return false;
                    }
                }
            }
        }
        true
    };

    // Seed up to 24 dart throws to handle fragmented valid regions (e.g., islands around lakes).
    for _ in 0..24 {
        if points.len() >= max_points {
            break;
        }
        let seed_p = [
            rng.gen_range(bounds_min[0]..bounds_max[0]),
            rng.gen_range(bounds_min[1]..bounds_max[1]),
        ];
        if !accept_fn(seed_p) || !fits(seed_p, &points, &grid) {
            continue;
        }
        let idx = points.len();
        points.push(seed_p);
        active.push(idx);
        let (gx, gz) = to_cell(seed_p);
        grid[gz * grid_w + gx] = Some(idx);

        while !active.is_empty() && points.len() < max_points {
            let active_i = rng.gen_range(0..active.len());
            let base = points[active[active_i]];
            let mut found = false;

            for _ in 0..20 {
                let angle = rng.gen_range(0.0..std::f32::consts::TAU);
                let radius = rng.gen_range(min_dist..(2.0 * min_dist));
                let cand = [base[0] + angle.cos() * radius, base[1] + angle.sin() * radius];
                if accept_fn(cand) && fits(cand, &points, &grid) {
                    let new_idx = points.len();
                    points.push(cand);
                    active.push(new_idx);
                    let (cx, cz) = to_cell(cand);
                    grid[cz * grid_w + cx] = Some(new_idx);
                    found = true;
                    break;
                }
            }
            if !found {
                active.swap_remove(active_i);
            }
        }
    }

    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SeedStream;

    #[test]
    fn poisson_disk_enforces_minimum_spacing() {
        let mut rng = SeedStream::from_u64(7).into_rng();
        let pts = poisson_disk_2d([0.0, 0.0], [40.0, 40.0], 4.0, 40, &mut rng, |_| true);
        assert!(pts.len() >= 15);
        for i in 0..pts.len() {
            for j in (i + 1)..pts.len() {
                let dx = pts[i][0] - pts[j][0];
                let dz = pts[i][1] - pts[j][1];
                assert!(dx * dx + dz * dz >= 15.99);
            }
        }
    }
}
