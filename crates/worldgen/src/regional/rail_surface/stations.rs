//! Fit the boarding strip between the surveyed town edge and the grid.
//! Keep enough straight track for a full carriage, two landings and switches.
use super::{Point, RailStation, alignment::*};
use crate::regional::{RegionalWorld, RoadTier};

#[derive(Clone, Copy, Debug)]
pub struct StationAccess {
    pub station: RailStation,
    /// Centre of the door-side landing. The other platform remains available.
    pub boarding: Point,
    pub street: Point,
}

impl RailStation {
    pub const fn vertical(self) -> bool {
        self.platform_max.y - self.platform_min.y > self.platform_max.x - self.platform_min.x
    }

    pub fn tangent(self) -> [f64; 2] {
        if self.vertical() { [0., 1.] } else { [1., 0.] }
    }

    pub fn local(self, p: Point) -> [i32; 2] {
        let (x, z) = (p.x - self.id.x, p.y - self.id.y);
        if self.vertical() { [z, -x] } else { [x, z] }
    }

    pub const fn at(self, along: i32, lateral: i32) -> Point {
        if self.vertical() {
            Point::new(self.id.x - lateral, self.id.y + along)
        } else {
            Point::new(self.id.x + along, self.id.y + lateral)
        }
    }

    pub fn contains(self, p: Point, pad: i32) -> bool {
        p.x >= self.platform_min.x.saturating_sub(pad)
            && p.x < self.platform_max.x.saturating_add(pad)
            && p.y >= self.platform_min.y.saturating_sub(pad)
            && p.y < self.platform_max.y.saturating_add(pad)
    }

    pub fn boarding_distance(self, p: Point) -> u32 {
        let [s, u] = self.local(p);
        let edge = u.unsigned_abs();
        s.unsigned_abs()
            .saturating_sub(6)
            .saturating_add(edge.abs_diff(edge.clamp(2, 4)))
    }

    pub fn boarding_strip(self, p: Point) -> bool {
        self.contains(p, 0) && self.boarding_distance(p) == 0
    }
}

struct Road {
    from: Xz,
    to: Xz,
    half: f64,
}

impl Road {
    fn distance(&self, p: Xz) -> f64 {
        length(delta(closest(p, self.from, self.to), p)) - self.half
    }
}

/// Candidates are aligned with one of the four cardinal street fronts.
/// A diagonal main line bends beyond the switch, outside the platform.
pub(super) fn site(world: &RegionalWorld, raw: RailStation) -> StationAccess {
    let Some(town) = world.non_grid_town_for(raw.settlement_id) else {
        return StationAccess {
            station: raw,
            boarding: raw.at(0, 3),
            street: raw.at(0, 5),
        };
    };
    let center = at(town.center);
    let radius = town.actual_graph_radius_m().ceil();
    let mut roads = Vec::new();
    let mut add_road = |p: Xz, q: Xz, half: f64| {
        let d = length(delta(closest(center, p, q), center));
        if d < radius + 220.
            && length(delta(p, center)).max(length(delta(q, center))) > radius - 120.
        {
            roads.push(Road {
                from: p,
                to: q,
                half,
            });
        }
    };
    for lane in world
        .town_gateways()
        .iter()
        .filter(|g| g.settlement == town.settlement_id)
    {
        for seg in lane.points.windows(2) {
            add_road(seg[0], seg[1], f64::from(lane.tier.half_width_m()));
        }
    }
    for road in &town.edges {
        if road.tier == RoadTier::Alley {
            continue;
        }
        for seg in road.points.windows(2) {
            add_road(seg[0], seg[1], f64::from(road.tier.half_width_m()));
        }
    }
    if let Some(s) = &world.stitched {
        for leg in s.all_legs() {
            add_road(at(leg.from), at(leg.to), f64::from(leg.half_width));
        }
    }
    let mut options = Vec::new();
    for normal in [[-1., 0.], [0., -1.], [0., 1.], [1., 0.]] {
        let vertical = normal[0] != 0.;
        let tangent = if vertical { [0., 1.] } else { [1., 0.] };
        for offset in (-108_i32..=108).step_by(12) {
            for extra in [10., 17., 24., 36., 48., 64., 84., 108.] {
                let id = grid(add(
                    add(center, normal, radius + extra),
                    tangent,
                    f64::from(offset),
                ));
                let (x, z) = if vertical { (4, 22) } else { (22, 4) };
                let station = RailStation {
                    id,
                    settlement_id: raw.settlement_id,
                    platform_min: Point::new(id.x - x, id.y - z),
                    platform_max: Point::new(id.x + x + 1, id.y + z + 1),
                };
                let nearby = roads
                    .iter()
                    .filter(|r| r.distance(at(id)) < 160.)
                    .collect::<Vec<_>>();
                let gap = nearby
                    .iter()
                    .map(|r| {
                        (-24..=24)
                            .step_by(4)
                            .map(|s| r.distance(at(station.at(s, 0))))
                            .fold(f64::INFINITY, f64::min)
                    })
                    .fold(f64::INFINITY, f64::min);
                // A through road needs to pass beyond a platform end.
                let conflict = if gap < 6.5 {
                    10000. + (6.5 - gap) * 60.
                } else {
                    0.
                };
                let advance = length(delta(at(raw.id), at(id))) * 0.028;
                for side in [-1, 1] {
                    let boarding = station.at(0, side * 3);
                    let p = at(boarding);
                    let frontage = nearby
                        .iter()
                        .filter_map(|r| {
                            let q = closest(p, r.from, r.to);
                            let [along, cross] = station.local(grid(q));
                            if cross * side < 4 && along.abs() < 25 {
                                return None;
                            }
                            let length = length(delta(q, p));
                            let end = add(q, unit(delta(p, q)), (r.half + 0.5).min(length));
                            Some((length - r.half, grid(end)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    let (walk, street) = frontage.unwrap_or((500., station.at(0, side * 6)));
                    let score = conflict + advance + walk + f64::from(offset.abs()) * 0.035;
                    options.push((
                        score,
                        StationAccess {
                            station,
                            boarding,
                            street,
                        },
                    ));
                }
            }
        }
    }
    options.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The sparse road graph does not include the retained blocks
    // beyond a town's surveyed streets. Fit the entire platform and
    // both stair landings against the actual lanes as well.
    let mut backup = None;
    let mut conflicts = usize::MAX;
    for &(_, access) in &options {
        let station = access.station;
        let clear = |p: Point| {
            !world.atlas().is_open_water(p)
                && !world.street_reserved_by_megaproject(f64::from(p.x), f64::from(p.y))
                && !world.point_blocked_by_non_grid_building(p, None)
                && world.airport_at(p).is_none()
        };
        let side = station.local(access.boarding)[1].signum();
        if station.local(access.street)[1] * side < 7 {
            continue;
        }
        let land = station.at(0, side * 7);
        let p = at(land);
        let v = delta(at(access.street), p);
        let n = length(v).ceil().max(1.) as i32;
        if !(0..=n).all(|i| clear(grid(add(p, v, f64::from(i) / f64::from(n))))) {
            continue;
        }
        let mut count = 0;
        let fits = (-24_i32..=24).all(|s| {
            let reach = if s.abs() <= 2 { 8 } else { 5 };
            (-reach..=reach).all(|u| {
                let q = station.at(s, u);
                if world.road_beneath_rail(q)
                    || world
                        .layer_registry
                        .before_rail(world, q, 0)
                        .is_some_and(|tile| {
                            matches!(tile.terrain, crate::Terrain::Road | crate::Terrain::Bridge)
                        })
                {
                    count += 1;
                }
                count < conflicts && clear(q)
            })
        });
        if !fits {
            continue;
        }
        if count == 0 {
            return access;
        }
        conflicts = count;
        backup = Some(access);
    }
    backup.unwrap_or(options[0].1)
}
