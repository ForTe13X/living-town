//! Thresholds are swept from the existing pair of cardinal steps. A ray
//! through a narrow, rotated lot can hit a return wall before the street
//! facade. A corner entrance may need openings on both faces.

use super::{NonGridBuilding, OUTER_WALL_MM, WALK_CLEARANCE_MM};

/// Horizontal interval on a wall, in building-local millimetres. Runs in
/// increasing Z on the two X faces and increasing X on the two Z faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aperture {
    pub lo: i32,
    pub hi: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TownEntrance {
    pub side: u8,
    pub openings: [Option<Aperture>; 4],
}

const TRIM: i32 = 80;
const RADIUS: i32 = WALK_CLEARANCE_MM + TRIM + 15;
const MIN_WIDTH: i32 = 1_280;

impl NonGridBuilding {
    pub fn entrance(&self) -> TownEntrance {
        let half = self.obb.half_extents.map(|x| (x * 1000.).round() as i32);
        let d = self.interior_point_mm(self.door_world);
        let a = self.interior_point_mm(self.approach_world);
        let v = [a[0] - d[0], a[1] - d[1]];
        let mut primary = self.front_side;
        let mut exit = f64::INFINITY;
        let mut openings = [None; 4];
        for (side, opening) in openings.iter_mut().enumerate() {
            let n = side / 2;
            let u = 1 - n;
            let sign = if side % 2 == 0 { 1 } else { -1 };
            let start = sign * d[n];
            let delta = sign * v[n];
            let outside = half[n];
            let inside = outside - OUTER_WALL_MM;
            let clip = |plane| f64::from(plane - start) / f64::from(delta);
            if delta > 0 && clip(outside) < exit {
                exit = clip(outside);
                primary = side as u8;
            }
            // Clip a swept square to this wall slab. Widen the interval
            // for casings, then absorb unusably small corner posts.
            let (t0, t1) = if delta == 0 {
                if start < inside - RADIUS || start > outside + RADIUS {
                    continue;
                }
                (-1., 1.)
            } else {
                let t = clip(inside - RADIUS);
                let s = clip(outside + RADIUS);
                (t.min(s).max(-1.), t.max(s).min(1.))
            };
            if t0 > t1 {
                continue;
            }
            let along = |t: f64| f64::from(d[u]) + t * f64::from(v[u]);
            let left = along(t0).min(along(t1)).floor() as i32 - RADIUS;
            let right = along(t0).max(along(t1)).ceil() as i32 + RADIUS;
            let end = half[u];
            if left >= end || right <= -end {
                continue;
            }
            let mut lo = left.max(-end);
            let mut hi = right.min(end);
            if lo < -end + OUTER_WALL_MM + TRIM {
                lo = -end;
            }
            if hi > end - OUTER_WALL_MM - TRIM {
                hi = end;
            }
            *opening = Some(Aperture { lo, hi });
        }
        let end = half[1 - usize::from(primary) / 2];
        let span = openings[usize::from(primary)].get_or_insert_with(|| {
            let u = 1 - usize::from(primary) / 2;
            let mid = d[u].clamp(-end, end);
            Aperture { lo: mid, hi: mid }
        });
        if span.hi - span.lo < MIN_WIDTH {
            let width = MIN_WIDTH.min(end * 2);
            span.lo = ((span.hi + span.lo - width) / 2).clamp(-end, end - width);
            span.hi = span.lo + width;
        }
        TownEntrance {
            side: primary,
            openings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PCG_V3_REGION_GENERATOR_VERSION as V3,
        regional::{ParcelUse, RegionalWorld},
    };

    #[test]
    fn real_steps_clear_return_walls_and_corner_posts_from_both_directions() {
        for seed in [42, 573114, 99173] {
            let world = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
            let (mut checked, mut returns, mut corners) = (0, 0, 0);
            for b in world
                .non_grid_towns()
                .iter()
                .flat_map(|t| t.buildings.iter())
                .filter(|b| b.use_kind != ParcelUse::PocketPark)
                .step_by(37)
            {
                let portal = b.entrance();
                let d = b.interior_point_mm(b.door_world);
                let a = b.interior_point_mm(b.approach_world);
                let half = b.obb.half_extents.map(|h| (h * 1000.).round() as i32);
                assert!(portal.openings[usize::from(portal.side)].is_some());
                returns += usize::from(portal.side != b.front_side);
                corners += usize::from(portal.openings.iter().flatten().count() > 1);
                checked += 1;
                // Independently sample both legs, including the whole actor
                // radius at and near the two jambs of any affected wall.
                for k in -16..=16 {
                    let q: [i32; 2] = std::array::from_fn(|i| d[i] + (a[i] - d[i]) * k / 16);
                    for side in 0..4 {
                        let i = side / 2;
                        let j = 1 - i;
                        let n = if side % 2 == 0 { q[i] } else { -q[i] };
                        if n < half[i] - OUTER_WALL_MM - WALK_CLEARANCE_MM
                            || n > half[i] + WALK_CLEARANCE_MM
                            || q[j].abs() >= half[j] + WALK_CLEARANCE_MM
                        {
                            continue;
                        }
                        let Some(gap) = portal.openings[side] else {
                            panic!("solid wall at {seed} {} {k} {side}", b.id)
                        };
                        assert!(gap.lo == -half[j] || gap.lo + TRIM <= q[j] - WALK_CLEARANCE_MM);
                        assert!(gap.hi == half[j] || gap.hi - TRIM >= q[j] + WALK_CLEARANCE_MM);
                    }
                }
            }
            eprintln!(
                "{seed}: {checked} entrances, {returns} through return walls, {corners} wrapping corners"
            );
            assert!(checked > 6_000 && returns > 100 && corners > 100);
        }
    }
}
