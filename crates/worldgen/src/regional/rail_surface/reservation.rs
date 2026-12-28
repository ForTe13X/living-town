//! Whole-lot exclusions on the legacy procedural grid. A pin or a kept
//! site still wins. Do not carve a lane through one room of a live house.
use super::{alignment::*, plan::Railway};
use crate::{Point, regional::RegionalWorld};
use std::sync::Arc;

fn hits(a: Xz, b: Xz, lo: Xz, hi: Xz, pad: f64) -> bool {
    let (mut start, mut end) = (0_f64, 1_f64);
    for i in 0..2 {
        let d = b[i] - a[i];
        let (x, y) = (lo[i] - pad - a[i], hi[i] + pad - a[i]);
        if d.abs() < 1e-6 {
            if x > 0. || y < 0. {
                return false;
            }
        } else {
            start = start.max((x / d).min(y / d));
            end = end.min((x / d).max(y / d));
            if end < start {
                return false;
            }
        }
    }
    true
}

impl Railway {
    fn interferes(&self, id: Point, min: Point, max: Point) -> bool {
        let lo = at(min).map(|v| v - 0.5);
        let hi = at(max).map(|v| v - 0.5);
        self.segments_near(id)
            .any(|s| hits(at(s.from), at(s.to), lo, hi, 3.25))
            || self.accesses_near(id).any(|a| {
                let s = a.station;
                (min.x <= s.platform_max.x
                    && min.y <= s.platform_max.y
                    && max.x >= s.platform_min.x
                    && max.y >= s.platform_min.y)
                    || hits(at(a.boarding), at(a.street), lo, hi, 1.6)
            })
    }
}

impl RegionalWorld {
    pub(in crate::regional) fn rail_uses_legacy_lot(&self, id: Point) -> bool {
        let Some(rail) = &self.surface_rail.fitted else {
            return false;
        };
        if rail.segments_near(id).next().is_none() && rail.accesses_near(id).next().is_none() {
            return false;
        }
        *self.street_cache.rail_lots.get_or_init(id, || {
            // The entrance of a consolidated or rotated lot need not
            // be classified as a yard by the original street grid.
            if let Some(anchor) = self.atlas.sample(id).and_then(|s| s.settlement) {
                let district = self.district(anchor);
                let block = district.block_at(id);
                if let Some(lot) = self
                    .live_lots_for_block(district, block, anchor)
                    .iter()
                    .find(|l| l.door == id)
                {
                    let rect = lot.rect();
                    return Arc::new(rail.interferes(id, rect.min, rect.max));
                }
            }
            // Independent site layers and farmsteads do not have a
            // district lot. Ask for the original shell at its entrance
            // without re-entering the active-building projection.
            let mut sites = Vec::new();
            self.append_site_buildings(id.chunk(), &mut sites);
            let conflict = sites.iter().filter(|b| b.id == id).any(|plan| {
                let (mut lo, mut hi) = (id, id);
                for p in &plan.tiles {
                    lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
                    hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
                }
                rail.interferes(id, lo, Point::new(hi.x + 1, hi.y + 1))
            });
            Arc::new(conflict)
        })
    }
}

// Moving trains project beyond the outer rail on bends. Clear a full
// loading gauge plus the radius of the proposed object. Crossings admit
// traffic but still exclude standing vehicles and fixed objects.
const WAY_HALF_WIDTH: f64 = 2.65;

fn reaches(a: Xz, b: Xz, p: Xz, radius: f64) -> bool {
    let d = delta(closest(p, a, b), p);
    dot(d, d) < radius * radius
}

impl RegionalWorld {
    pub fn rail_reserves_point(&self, p: Point, radius: f64) -> bool {
        self.rail_space_reserved(at(p), radius)
    }

    /// Reserve the swept width of real tracks, stationary structures
    /// and the access walk. Radius is the horizontal reach of a small
    /// object such as a tree crown, awning or parking bay in metres.
    pub fn rail_space_reserved(&self, center: [f64; 2], radius: f64) -> bool {
        let Some(rail) = &self.surface_rail.fitted else {
            return false;
        };
        let cell = grid(center);
        rail.segments_near(cell)
            .any(|s| reaches(at(s.from), at(s.to), center, WAY_HALF_WIDTH + radius))
            || rail.accesses_near(cell).any(|a| a.reserves(center, radius))
    }
}
