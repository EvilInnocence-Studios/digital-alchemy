//! Deterministic, platform-independent 2D noise primitives.

#[inline]
fn hash_coords_2d(ix: i32, iy: i32, seed: u64) -> u64 {
    let mut h = seed ^ ((ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    h ^= (iy as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn grad_dot_2d(hash: u64, dx: f64, dy: f64) -> f64 {
    // 8 canonical unit-ish gradient directions.
    match hash & 7 {
        0 => dx + dy,
        1 => -dx + dy,
        2 => dx - dy,
        3 => -dx - dy,
        4 => dx,
        5 => -dx,
        6 => dy,
        _ => -dy,
    }
}

/// Deterministic 2D Perlin gradient noise in approximately `[-1.0, 1.0]`.
pub fn perlin_2d(x: f64, y: f64, seed: u64) -> f64 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let dx = x - x0 as f64;
    let dy = y - y0 as f64;
    let u = fade(dx);
    let v = fade(dy);

    let n00 = grad_dot_2d(hash_coords_2d(x0, y0, seed), dx, dy);
    let n10 = grad_dot_2d(hash_coords_2d(x0 + 1, y0, seed), dx - 1.0, dy);
    let n01 = grad_dot_2d(hash_coords_2d(x0, y0 + 1, seed), dx, dy - 1.0);
    let n11 = grad_dot_2d(hash_coords_2d(x0 + 1, y0 + 1, seed), dx - 1.0, dy - 1.0);

    let nx0 = lerp(n00, n10, u);
    let nx1 = lerp(n01, n11, u);
    lerp(nx0, nx1, v)
}

/// Multi-octave Fractional Brownian Motion (FBM) normalized to roughly `[-1.0, 1.0]`.
pub fn fbm_2d(x: f64, y: f64, seed: u64, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;

    for oct in 0..octaves.max(1) {
        let oct_seed = seed.wrapping_add((oct as u64).wrapping_mul(0x517C_C1B7_2722_0A95));
        sum += perlin_2d(x * freq, y * freq, oct_seed) * amp;
        norm += amp;
        amp *= gain;
        freq *= lacunarity;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Ridged multifractal 2D noise in `[0.0, 1.0]` suited for mountain ridges.
pub fn ridged_fbm_2d(x: f64, y: f64, seed: u64, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;

    for oct in 0..octaves.max(1) {
        let oct_seed = seed.wrapping_add((oct as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let n = 1.0 - perlin_2d(x * freq, y * freq, oct_seed).abs().clamp(0.0, 1.0);
        sum += (n * n) * amp;
        norm += amp;
        amp *= gain;
        freq *= lacunarity;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// 2D Worley (cellular) Euclidean distance to nearest feature point in `[0.0, ~1.414]`.
pub fn worley_2d(x: f64, y: f64, seed: u64) -> f64 {
    let cx = x.floor() as i32;
    let cy = y.floor() as i32;
    let mut min_dist_sq = f64::INFINITY;

    for oy in -1..=1 {
        for ox in -1..=1 {
            let gx = cx + ox;
            let gy = cy + oy;
            let h = hash_coords_2d(gx, gy, seed);
            let jx = ((h & 0xFFFF) as f64) / 65535.0;
            let jy = (((h >> 16) & 0xFFFF) as f64) / 65535.0;
            let px = gx as f64 + jx;
            let py = gy as f64 + jy;
            let dx = px - x;
            let dy = py - y;
            let d2 = dx * dx + dy * dy;
            if d2 < min_dist_sq {
                min_dist_sq = d2;
            }
        }
    }
    min_dist_sq.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let a = fbm_2d(1.25, -3.75, 42, 4, 2.0, 0.5);
        let b = fbm_2d(1.25, -3.75, 42, 4, 2.0, 0.5);
        assert_eq!(a, b);
        assert!((-1.5..=1.5).contains(&a));

        let r = ridged_fbm_2d(0.5, 0.5, 99, 4, 2.0, 0.5);
        assert!((0.0..=1.0).contains(&r));

        let w = worley_2d(2.3, 4.1, 7);
        assert!((0.0..=1.5).contains(&w));
    }
}
