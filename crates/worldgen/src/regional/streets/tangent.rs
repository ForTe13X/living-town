use super::{ChunkCoord, Point, RegionalWorld};

/// Closest compatible road section to a vehicle. A direction hint resolves
/// junctions and selects the sign along the centerline.
struct TangentQuery {
    at: [f64; 2],
    hint: [f64; 2],
    best: Option<(f64, [f64; 2])>,
}

const REACH: i32 = 12;

impl TangentQuery {
    fn visit(&mut self, a: [f64; 2], b: [f64; 2]) {
        let [wx, wz] = self.at;
        let limit = f64::from(REACH);
        if wx < a[0].min(b[0]) - limit
            || wx > a[0].max(b[0]) + limit
            || wz < a[1].min(b[1]) - limit
            || wz > a[1].max(b[1]) + limit
        {
            return;
        }
        let (vx, vz) = (b[0] - a[0], b[1] - a[1]);
        let len2 = vx * vx + vz * vz;
        if len2 < 1e-4 {
            return;
        }
        let d2 = super::point_to_seg_dist_sq_2d(wx, wz, a[0], a[1], b[0], b[1]);
        if d2 > limit * limit || self.best.is_some_and(|(prev, _)| prev <= d2) {
            return;
        }
        let inv = len2.sqrt().recip();
        let dot = (vx * self.hint[0] + vz * self.hint[1]) * inv;
        if dot.abs() >= 0.25 {
            self.best = Some((d2, [vx * inv * dot.signum(), vz * inv * dot.signum()]));
        }
    }

    fn visit_grid(&mut self, a: Point, b: Point) {
        self.visit(
            [f64::from(a.x), f64::from(a.y)],
            [f64::from(b.x), f64::from(b.y)],
        );
    }
}

impl RegionalWorld {
    /// Curved street directions are authoritative inside towns. Outside,
    /// sample the stitched geometry that carries the road surface.
    pub fn road_tangent_at(&self, pos: Point, hint: [f64; 2]) -> Option<[f64; 2]> {
        let len = hint[0].hypot(hint[1]);
        if !len.is_finite() || len < 1e-6 {
            return None;
        }
        if let Some(deck) = self.fitted_deck_at(pos) {
            let [tx, tz] = deck.tangent;
            let sign = if tx * hint[0] + tz * hint[1] < 0. {
                -1.
            } else {
                1.
            };
            return Some([tx * sign, tz * sign]);
        }
        let mut query = TangentQuery {
            at: [f64::from(pos.x), f64::from(pos.y)],
            hint: hint.map(|v| v / len),
            best: None,
        };
        if self.features().non_grid_towns {
            let cc = pos.chunk();
            for gateway in self.town_gateways_in_chunk(cc) {
                for seg in gateway.points.windows(2) {
                    query.visit(seg[0], seg[1]);
                }
            }
            for dz in -1..=1 {
                for dx in -1..=1 {
                    for edge in self
                        .non_grid_road_edges_iter_in_chunk(ChunkCoord::new(cc.x + dx, cc.y + dz))
                    {
                        for seg in edge.points.windows(2) {
                            query.visit(seg[0], seg[1]);
                        }
                    }
                }
            }
        }
        if query.best.is_none() {
            if let Some(roads) = &self.stitched {
                roads.visit_near(pos, REACH, |a, b| query.visit_grid(a, b));
            } else {
                for road in self.atlas().roads() {
                    for seg in road.points.windows(2) {
                        query.visit_grid(seg[0], seg[1]);
                    }
                }
            }
        }
        query.best.map(|(_, unit)| unit)
    }
}
