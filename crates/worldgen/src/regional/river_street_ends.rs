//! Dry terminal walks at ordinary grid streets interrupted by existing water.

use std::sync::Arc;

use super::{
    RIVER_STREET_END_REGION_GENERATOR_VERSION, RegionalWorld, block_cache::BlockCache,
    uses_regional_corridor,
};
use crate::{
    CHUNK_SIZE, ChunkCoord, Point,
    district::{District, Ground},
    region::{RegionSample, Settlement},
};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const MAX_LEG: i32 = 224;
const MAX_TAIL: usize = 26;
const MILLIMETRES: i64 = 1_000;

pub(super) type RiverStreetEndCache = BlockCache<Arc<[RiverStreetEnd]>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiverStreetEndTile {
    Road,
    Walk,
    Bank,
}

/// One dry-side fit on an existing street arm. The two radii share the
/// tangent, with their semicircles facing the channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RiverStreetEnd {
    pub junction: Point,
    pub tangent: Point,
    pub forward: [i32; 2],
    pub road_radius_mm: u16,
    pub walk_radius_mm: u16,
    /// Last cross-section with the complete road and both sidewalks dry.
    pub last_dry: Point,
    /// Centre of the first wholly wet cross-section, outside this fit.
    pub tail_end: Point,
    // One bit per dry tile centre in the original street and sidewalk strip.
    dry_rows: [u16; MAX_TAIL],
}

impl RiverStreetEnd {
    /// The changed or retained cross-section from the tangent through the
    /// dry remnants of the old street. Original water has no terminal tile.
    pub fn tile_at(&self, point: Point) -> Option<RiverStreetEndTile> {
        let [x, y] = [
            i64::from(point.x) - i64::from(self.tangent.x),
            i64::from(point.y) - i64::from(self.tangent.y),
        ];
        let [dx, dy] = self.forward.map(i64::from);
        let along = x * dx + y * dy;
        let across = x * dy - y * dx;
        let half = i64::from(self.walk_radius_mm) / MILLIMETRES;
        if along < 0
            || across.abs() > half
            || self.dry_rows.get(along as usize)? & (1 << (across + half)) == 0
        {
            return None;
        }
        let distance = (along * along + across * across) * MILLIMETRES.pow(2);
        if distance <= i64::from(self.road_radius_mm).pow(2) {
            Some(RiverStreetEndTile::Road)
        } else if distance <= i64::from(self.walk_radius_mm).pow(2) {
            Some(RiverStreetEndTile::Walk)
        } else {
            Some(RiverStreetEndTile::Bank)
        }
    }

    /// An enclosing rectangle with exclusive upper limits.
    pub fn bounds(&self) -> (Point, Point) {
        strip_bounds(
            self.tangent,
            offset(self.tail_end, self.forward, -1, 0),
            self.forward,
            i32::from(self.walk_radius_mm) / MILLIMETRES as i32,
        )
    }
}

impl RegionalWorld {
    pub(super) fn river_street_end_in_district_at(
        &self,
        anchor: Settlement,
        point: Point,
    ) -> Option<RiverStreetEnd> {
        if self.version < RIVER_STREET_END_REGION_GENERATOR_VERSION
            || !self.atlas.is_riparian_reserve(point)
        {
            return None;
        }
        let district = self.district(anchor);
        let block = district.block_at(point);
        if district.ground(block, point) == Ground::Yard {
            return None;
        }
        [[0, 0], [0, 1], [1, 0], [1, 1]]
            .into_iter()
            .filter_map(|[x, y]| {
                self.river_street_ends_on(
                    anchor,
                    district,
                    Point::new(block.key.x + x, block.key.y + y),
                )
            })
            .find_map(|ends| {
                ends.iter()
                    .copied()
                    .find(|end| end.tile_at(point).is_some())
            })
    }

    /// Exact terminal records serving the chunk or its one-metre mesh halo.
    pub fn river_street_ends_in_chunk(&self, coord: ChunkCoord) -> Vec<RiverStreetEnd> {
        if self.version < RIVER_STREET_END_REGION_GENERATOR_VERSION {
            return Vec::new();
        }
        let origin = coord.origin();
        let min = Point::new(origin.x.saturating_sub(1), origin.y.saturating_sub(1));
        let max = Point::new(
            origin.x.saturating_add(CHUNK_SIZE + 1),
            origin.y.saturating_add(CHUNK_SIZE + 1),
        );
        if !self.atlas.riparian_reserve_near(min, max) {
            return Vec::new();
        }
        let mut result = Vec::new();
        for anchor in self
            .atlas
            .settlements_in_rect(min, Point::new(max.x - 1, max.y - 1))
        {
            let district = self.district(anchor);
            let lo = district.block_at(min).key;
            let hi = district.block_at(Point::new(max.x - 1, max.y - 1)).key;
            for y in lo.y..=hi.y + 1 {
                for x in lo.x..=hi.x + 1 {
                    if let Some(ends) =
                        self.river_street_ends_on(anchor, district, Point::new(x, y))
                    {
                        result.extend(ends.iter().copied().filter(|end| {
                            let (lo, hi) = end.bounds();
                            lo.x < max.x && lo.y < max.y && hi.x > min.x && hi.y > min.y
                        }));
                    }
                }
            }
        }
        result.sort_unstable_by_key(|end| (end.junction, end.forward));
        result.dedup();
        result
    }

    fn river_street_ends_on(
        &self,
        anchor: Settlement,
        district: District,
        key: Point,
    ) -> Option<Arc<[RiverStreetEnd]>> {
        let joint = district.block(key).rect.min;
        self.river_street_ends.fit((anchor.id, joint), || {
            let sample_at = |point| {
                let sample = self.atlas.sample(point)?;
                if sample.water {
                    (!self.owns_crossing_lane(point, sample)
                        && self
                            .projected_site_tile(point, sample.elevation_m)
                            .is_none())
                    .then_some(true)
                } else {
                    (sample.settlement == Some(anchor)).then_some(false)
                }
            };
            let road = district.sidewalk_offset();
            let junction_is_dry = (-road + 1..road).all(|y| {
                (-road + 1..road)
                    .all(|x| sample_at(Point::new(joint.x + x, joint.y + y)) == Some(false))
            });
            if !junction_is_dry {
                return None;
            }
            let mut ends = Vec::new();
            for forward in CARDINAL {
                let neighbor = district.block(offset(key, forward, 1, 0)).rect.min;
                let length = super::distance(joint, neighbor) as i32;
                let (min, max) = strip_bounds(joint, neighbor, forward, road + 1);
                if !self.atlas.riparian_reserve_near(min, max) {
                    continue;
                }
                let Some(end) = fit_end(joint, forward, length, road, sample_at) else {
                    continue;
                };
                if self.dry_end_clear(district, end)
                    && self.junction_has_access(anchor, district, key, joint, forward)
                {
                    ends.push(end);
                }
            }
            (!ends.is_empty()).then(|| Arc::from(ends))
        })
    }

    fn owns_crossing_lane(&self, point: Point, sample: RegionSample) -> bool {
        point == self.relay
            || uses_regional_corridor(self.stitched.as_ref(), point, sample)
            || self
                .county_joins
                .as_ref()
                .is_some_and(|joins| joins.covers(point))
            || sample.settlement.is_none() && self.atlas.county_road(point)
    }

    fn junction_has_access(
        &self,
        anchor: Settlement,
        district: District,
        key: Point,
        joint: Point,
        terminal: [i32; 2],
    ) -> bool {
        let mut open_other_arms = 0;
        let mut reaches_junction = false;
        let half = district.sidewalk_offset();
        for forward in CARDINAL.into_iter().filter(|&forward| forward != terminal) {
            let continuation = district.block(offset(key, forward, 1, 0)).rect.min;
            let length = super::distance(joint, continuation) as i32;
            if length > MAX_LEG {
                continue;
            }
            let neck = half + 3;
            let dry = |point| {
                self.atlas.sample(point).is_some_and(|sample| {
                    !sample.water
                        && sample.settlement == Some(anchor)
                        && self
                            .projected_site_tile(point, sample.elevation_m)
                            .is_none_or(|tile| {
                                tile.terrain == crate::Terrain::Road && tile.feature.is_none()
                            })
                })
            };
            if !(1..=neck).all(|along| {
                (-half + 1..half).all(|across| dry(offset(joint, forward, along, across)))
            }) {
                continue;
            }
            open_other_arms += 1;
            reaches_junction |=
                (neck + 1..=length).all(|along| dry(offset(joint, forward, along, 0)));
        }
        // The branch and two other dry arms meet here. At least one arm
        // continues to a separate junction on this bank.
        open_other_arms >= 2 && reaches_junction
    }

    fn dry_end_clear(&self, district: District, end: RiverStreetEnd) -> bool {
        let (lo, hi) = end.bounds();
        (lo.y..hi.y).all(|y| {
            (lo.x..hi.x).all(|x| {
                let p = Point::new(x, y);
                let Some(role) = end.tile_at(p) else {
                    return true;
                };
                if !self.atlas.is_riparian_reserve(p) {
                    return false;
                }
                let Some(sample) = self.atlas.sample(p) else {
                    return false;
                };
                let original = district.ground(district.block_at(p), p);
                if sample.water
                    || self.owns_crossing_lane(p, sample)
                    || self.projected_site_tile(p, sample.elevation_m).is_some()
                    || self.studio_at_envelope(p).is_some()
                    || self.urban_crossing_at(p).is_some()
                    || self.parking_pavement_at(p)
                    || self.bus.blockers.contains(&p)
                {
                    return false;
                }
                let unchanged = matches!(
                    (original, role),
                    (Ground::Street, RiverStreetEndTile::Road)
                        | (Ground::Sidewalk, RiverStreetEndTile::Walk)
                );
                if !unchanged && self.commercial_pavement(p, sample) {
                    return false;
                }
                match original {
                    Ground::Yard => false,
                    Ground::Street => true,
                    Ground::Sidewalk if role == RiverStreetEndTile::Walk => true,
                    Ground::Sidewalk => {
                        let old = self.compose(p, sample, None);
                        self.driveway_tile(p, sample, old).is_none()
                            && self.frontage_yard_at(p).is_none()
                    }
                }
            })
        })
    }
}

fn fit_end(
    junction: Point,
    forward: [i32; 2],
    length: i32,
    half_street: i32,
    water_at: impl Fn(Point) -> Option<bool>,
) -> Option<RiverStreetEnd> {
    if !(1..=MAX_LEG).contains(&length) || !(1..=6).contains(&half_street) {
        return None;
    }
    let wide = half_street + 1;
    let complete = (1u16 << (2 * wide + 1)) - 1;
    let mut rows = [0; MAX_LEG as usize];
    let mut last_dry = 0;
    let mut previous = complete;
    let mut tail_end = None;
    for along in 1..length - wide {
        let mut dry = 0;
        for across in -wide..=wide {
            let p = offset(junction, forward, along, across);
            if !water_at(p)? {
                dry |= 1 << (across + wide);
            }
        }
        if dry & !previous != 0 {
            // The same cross-section must enter one coherent water edge.
            return None;
        }
        if dry == 0 {
            tail_end = Some(along);
            break;
        }
        if dry == complete {
            last_dry = along;
        }
        rows[along as usize] = dry;
        previous = dry;
    }
    let tail_end = tail_end?;
    // One whole dry row remains beyond the farthest point of the walk.
    let tangent = last_dry - wide - 1;
    let length = (tail_end - tangent) as usize;
    if tangent < half_street || length > MAX_TAIL {
        return None;
    }
    let mut dry_rows = [0; MAX_TAIL];
    dry_rows[..length].copy_from_slice(&rows[tangent as usize..tail_end as usize]);
    Some(RiverStreetEnd {
        junction,
        tangent: offset(junction, forward, tangent, 0),
        forward,
        road_radius_mm: (half_street * 1_000 - 500) as u16,
        walk_radius_mm: (wide * 1_000 + 500) as u16,
        last_dry: offset(junction, forward, last_dry, 0),
        tail_end: offset(junction, forward, tail_end, 0),
        dry_rows,
    })
}

fn offset(point: Point, [dx, dy]: [i32; 2], along: i32, across: i32) -> Point {
    Point::new(
        point.x + dx * along + dy * across,
        point.y + dy * along - dx * across,
    )
}

fn strip_bounds(a: Point, b: Point, [dx, dy]: [i32; 2], wide: i32) -> (Point, Point) {
    let x = dy.abs() * wide;
    let y = dx.abs() * wide;
    (
        Point::new(a.x.min(b.x) - x, a.y.min(b.y) - y),
        Point::new(a.x.max(b.x) + x + 1, a.y.max(b.y) + y + 1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_curve_has_linked_walk_and_preserves_the_diagonal_water_cut() {
        let joint = Point::new(-223, -68);
        for forward in CARDINAL {
            let sample = |p: Point| {
                let [dx, dy] = forward;
                let x = p.x - joint.x;
                let y = p.y - joint.y;
                Some(x * dx + y * dy + x * dy - y * dx >= 18)
            };
            let end = fit_end(joint, forward, 70, 3, sample).unwrap();
            assert_eq!(end.tangent, offset(joint, forward, 8, 0));
            assert_eq!(end.last_dry, offset(joint, forward, 13, 0));
            assert_eq!(end.tail_end, offset(joint, forward, 22, 0));
            for side in [-1, 1] {
                assert_eq!(
                    end.tile_at(offset(end.tangent, forward, 0, side * 2)),
                    Some(RiverStreetEndTile::Road)
                );
                assert_eq!(
                    end.tile_at(offset(end.tangent, forward, 0, side * 4)),
                    Some(RiverStreetEndTile::Walk)
                );
                // The outer pavement wraps around the road tip.
                for (along, across) in [(1, 3), (2, 3), (3, 3), (3, 2), (3, 1), (3, 0)] {
                    assert_eq!(
                        end.tile_at(offset(end.tangent, forward, along, side * across)),
                        Some(RiverStreetEndTile::Walk)
                    );
                }
            }
            assert_eq!(end.tile_at(end.last_dry), Some(RiverStreetEndTile::Bank));
            assert_eq!(end.tile_at(end.tail_end), None);
            assert_eq!(end.tile_at(offset(joint, forward, 14, 4)), None);
            assert_eq!(
                end.tile_at(offset(joint, forward, 14, 3)),
                Some(RiverStreetEndTile::Bank)
            );
            assert_eq!(end.tile_at(offset(joint, forward, 50, 0)), None);
        }
    }

    #[test]
    fn incomplete_cut_protected_lane_and_wet_junction_are_rejected() {
        let joint = Point::new(80, -145);
        let forward = [1, 0];
        let partial = |p: Point| Some(p.x >= 100 && p.y < joint.y);
        assert!(fit_end(joint, forward, 70, 3, partial).is_none());
        let bridge = |p: Point| {
            if p.x >= 100 && p.y == joint.y {
                None
            } else {
                Some(p.x >= 100)
            }
        };
        assert!(fit_end(joint, forward, 70, 3, bridge).is_none());
        assert!(fit_end(joint, forward, 70, 3, |p| Some(p.x >= 86)).is_none());
    }

    #[test]
    fn half_street_bounds_prevent_shift_overflow_and_underflow() {
        let joint = Point::new(0, 0);
        let forward = [1, 0];
        let sample = |p: Point| Some(p.x >= 25);

        for invalid in [-1, 0, 7, 12] {
            assert!(
                fit_end(joint, forward, 70, invalid, sample).is_none(),
                "expected None for out-of-range half_street={invalid}"
            );
        }

        let narrow = fit_end(joint, forward, 70, 1, sample).expect("half_street=1 should fit");
        assert_eq!(narrow.road_radius_mm, 500);
        assert_eq!(narrow.walk_radius_mm, 2_500);
        assert_eq!(
            narrow.tile_at(narrow.tangent),
            Some(RiverStreetEndTile::Road)
        );
        assert_eq!(
            narrow.tile_at(offset(narrow.tangent, forward, 0, 2)),
            Some(RiverStreetEndTile::Walk)
        );

        let wide = fit_end(joint, forward, 70, 6, sample).expect("half_street=6 should fit");
        assert_eq!(wide.road_radius_mm, 5_500);
        assert_eq!(wide.walk_radius_mm, 7_500);
        assert_eq!(wide.tile_at(wide.tangent), Some(RiverStreetEndTile::Road));
        assert_eq!(
            wide.tile_at(offset(wide.tangent, forward, 0, 7)),
            Some(RiverStreetEndTile::Walk)
        );
    }
}
