//! 2D spatial primitives for footprint containment, exclusion zones, and clearance checks.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb2 {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl Aabb2 {
    pub fn from_center_extents(center: [f32; 2], half_extents: [f32; 2]) -> Self {
        Self {
            min: [center[0] - half_extents[0], center[1] - half_extents[1]],
            max: [center[0] + half_extents[0], center[1] + half_extents[1]],
        }
    }

    pub fn intersects(&self, other: &Aabb2) -> bool {
        self.min[0] < other.max[0]
            && self.max[0] > other.min[0]
            && self.min[1] < other.max[1]
            && self.max[1] > other.min[1]
    }

    pub fn contains_aabb(&self, inner: &Aabb2) -> bool {
        inner.min[0] >= self.min[0]
            && inner.max[0] <= self.max[0]
            && inner.min[1] >= self.min[1]
            && inner.max[1] <= self.max[1]
    }

    pub fn inset(&self, margin: f32) -> Self {
        Self {
            min: [self.min[0] + margin, self.min[1] + margin],
            max: [self.max[0] - margin, self.max[1] - margin],
        }
    }
}

/// Ray-casting point-in-polygon test in 2D (`[x, z]`).
pub fn point_in_polygon_2d(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let pi = poly[i];
        let pj = poly[j];
        let crosses_y = (pi[1] > p[1]) != (pj[1] > p[1]);
        if crosses_y {
            let x_intersect = (pj[0] - pi[0]) * (p[1] - pi[1]) / (pj[1] - pi[1]) + pi[0];
            if p[0] < x_intersect {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_containment_and_aabb_overlap() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(point_in_polygon_2d([5.0, 5.0], &sq));
        assert!(!point_in_polygon_2d([12.0, 5.0], &sq));

        let a = Aabb2::from_center_extents([0.0, 0.0], [1.0, 1.0]);
        let b = Aabb2::from_center_extents([1.5, 0.0], [1.0, 1.0]);
        let c = Aabb2::from_center_extents([3.0, 0.0], [1.0, 1.0]);
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));
    }
}
