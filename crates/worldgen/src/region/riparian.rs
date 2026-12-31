//! Metre-scale bank reserves projected from the existing indexed waters.

use super::{
    REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, RiverSegment,
    bins_between, in_corridor,
};
use crate::{Point, Terrain, landscape::noise};

const RIVER_BANK_WIDTH: i32 = 24;
const SILT_WIDTH: i32 = 6;
const WOODLAND_START: i32 = 12;
// Round outward from Lake::bank_at's maximum 58 m for the broad phase.
const LAKE_BANK_ENVELOPE: i32 = 64;
const GROVES: u64 = 0xead0_58ed_e4c7_6932;

impl RegionAtlas {
    /// The existing water and its signed riparian reserve. A river retains
    /// 24 metres past its channel edge. Lakes use their surveyed bank width.
    pub fn is_riparian_reserve(&self, point: Point) -> bool {
        Self::contains(point)
            && (self
                .lakes
                .iter()
                .any(|lake| lake.contains(point) || lake.bank_at(point))
                || self
                    .riparian_reaches(point)
                    .any(|river| in_corridor(point, river.from, river.to, reserve_radius(river))))
    }

    /// The natural ground of the reserve, excluding all standing and flowing
    /// water. Composed roads and occupied land are resolved by the caller.
    pub(crate) fn riparian_ground(&self, point: Point) -> Option<Terrain> {
        if !Self::contains(point) || self.is_lake(point) || self.is_inland_water(point) {
            return None;
        }
        let mut nearest = self
            .lakes
            .iter()
            .filter(|lake| lake.bank_at(point))
            .map(|lake| Band::at_distance(lake.shore_distance(point)))
            .chain(
                self.inland_body_bank_at(point)
                    .map(|body| Band::at_distance(body.shore_distance(point))),
            )
            .min();
        for river in self.riparian_reaches(point) {
            let Some(next) = Bank::on_river(point, river) else {
                continue;
            };
            let Bank::Land(band) = next else {
                return None;
            };
            nearest = Some(nearest.map_or(band, |previous| previous.min(band)));
        }
        match nearest? {
            Band::Silt => Some(Terrain::Sand),
            Band::Upland
                if noise(self.seed, GROVES, point, 83)
                    + noise(self.seed, super::MOISTURE, point, super::MOISTURE_SCALE) / 3
                    >= 180 =>
            {
                Some(Terrain::Forest)
            }
            _ => Some(Terrain::Grass),
        }
    }

    /// Cheap conservative intersection with a half-open signed rectangle.
    pub(crate) fn riparian_reserve_near(&self, min: Point, max: Point) -> bool {
        let min = Point::new(min.x.max(REGION_MIN_X), min.y.max(REGION_MIN_Y));
        let max = Point::new(
            max.x.min(REGION_MIN_X + REGION_WIDTH),
            max.y.min(REGION_MIN_Y + REGION_HEIGHT),
        );
        if min.x >= max.x || min.y >= max.y {
            return false;
        }
        let last = Point::new(max.x - 1, max.y - 1);
        // Lake water extends eastward, so the east limit and row span suffice.
        let span = (last.y - min.y + 1) / 2;
        let lake_probe = Point::new(last.x + LAKE_BANK_ENVELOPE - span, min.y + span);
        self.lakes
            .iter()
            .any(|lake| lake.reaches_catchment(lake_probe, span))
            || bins_between(min, last, 0).any(|id| {
                self.bins[id]
                    .rivers
                    .iter()
                    .any(|&index| river_near(self.rivers[index], min, last))
            })
    }

    fn riparian_reaches(&self, point: Point) -> impl Iterator<Item = RiverSegment> + '_ {
        self.bin(point)
            .rivers
            .iter()
            .map(|&index| self.rivers[index])
            .filter(move |river| {
                let reach = reserve_radius(*river);
                (river.from.x.min(river.to.x) - reach..=river.from.x.max(river.to.x) + reach)
                    .contains(&point.x)
                    && (river.from.y.min(river.to.y) - reach..=river.from.y.max(river.to.y) + reach)
                        .contains(&point.y)
            })
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Band {
    Silt,
    Meadow,
    Upland,
}

impl Band {
    fn at_distance(distance: i32) -> Self {
        match distance {
            ..=SILT_WIDTH => Self::Silt,
            WOODLAND_START.. => Self::Upland,
            _ => Self::Meadow,
        }
    }
}

enum Bank {
    Water,
    Land(Band),
}

impl Bank {
    fn on_river(point: Point, river: RiverSegment) -> Option<Self> {
        let edge = river.half_width_metres();
        let reaches = |margin| in_corridor(point, river.from, river.to, edge + margin);
        if !reaches(RIVER_BANK_WIDTH) {
            None
        } else if reaches(SILT_WIDTH) {
            Some(if reaches(0) {
                Self::Water
            } else {
                Self::Land(Band::Silt)
            })
        } else if reaches(WOODLAND_START - 1) {
            Some(Self::Land(Band::Meadow))
        } else {
            Some(Self::Land(Band::Upland))
        }
    }
}

fn reserve_radius(river: RiverSegment) -> i32 {
    river.half_width_metres() + RIVER_BANK_WIDTH
}

fn river_near(river: RiverSegment, min: Point, last: Point) -> bool {
    let radius = reserve_radius(river);
    let min = Point::new(min.x - radius, min.y - radius);
    let last = Point::new(last.x + radius, last.y + radius);
    let [from, to] = [river.from, river.to];
    if from.x.max(to.x) < min.x
        || from.x.min(to.x) > last.x
        || from.y.max(to.y) < min.y
        || from.y.min(to.y) > last.y
    {
        return false;
    }
    // A square expansion encloses the round reserve. After the axis bounds,
    // test the segment's normal against the rectangle's projection interval.
    let dx = i64::from(to.x - from.x);
    let dy = i64::from(to.y - from.y);
    let center =
        dx * i64::from(min.y + last.y - 2 * from.y) - dy * i64::from(min.x + last.x - 2 * from.x);
    let support = dx.abs() * i64::from(last.y - min.y) + dy.abs() * i64::from(last.x - min.x);
    center.abs() <= support
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::{Bin, INDEX_COLUMNS, INDEX_ROWS, Lake, hydrology};

    fn atlas(rivers: &[RiverSegment], lakes: Vec<Lake>) -> RegionAtlas {
        let mut atlas = RegionAtlas {
            seed: 42,
            mode: if lakes.is_empty() {
                crate::region::AtlasMode::Classic
            } else {
                crate::region::AtlasMode::Lakes
            },
            settlements: Vec::new(),
            road_links: Vec::new(),
            road_segments: Vec::new(),
            rivers: rivers.to_vec(),
            river_reaches_v2: Vec::new(),
            lakes,
            inland_bodies: Vec::new(),
            lake_drainage: None,
            hydrology_v2: None,
            bins: (0..INDEX_COLUMNS * INDEX_ROWS)
                .map(|_| Bin::default())
                .collect(),
            county_index: crate::region::county::CountySegmentIndex::from_segments(Vec::new()),
            climate: Default::default(),
        };
        for (index, river) in rivers.iter().enumerate() {
            let extent = river.half_width_metres() + hydrology::FLOOD_MARGIN;
            for bin in bins_between(river.from, river.to, extent) {
                atlas.bins[bin].rivers.push(index);
            }
        }
        atlas
    }

    #[test]
    fn signed_river_bank_admits_texture_bands_within_the_narrow_reserve() {
        let river = RiverSegment {
            from: Point::new(-60_000, -60_400),
            to: Point::new(-60_000, -59_600),
            width_m: 11,
        };
        let atlas = atlas(&[river], Vec::new());
        let mut open = 0;
        let mut forest = 0;
        for y in -60_290..-59_710 {
            for sign in [-1, 1] {
                let at = |distance| Point::new(-60_000 + sign * distance, y);
                for distance in [0, 6] {
                    assert!(atlas.is_riparian_reserve(at(distance)));
                    assert_eq!(atlas.riparian_ground(at(distance)), None);
                }
                for distance in [7, 12] {
                    assert_eq!(atlas.riparian_ground(at(distance)), Some(Terrain::Sand));
                }
                assert_eq!(atlas.riparian_ground(at(13)), Some(Terrain::Grass));
                assert!(atlas.is_riparian_reserve(at(30)));
                match atlas.riparian_ground(at(30)) {
                    Some(Terrain::Grass) => open += 1,
                    Some(Terrain::Forest) => forest += 1,
                    other => panic!("unexpected outer bank at {:?}: {other:?}", at(30)),
                }
                assert!(!atlas.is_riparian_reserve(at(31)));
                assert_eq!(atlas.riparian_ground(at(31)), None);
            }
        }
        assert!(open > 90 && forest > 90);
        assert!(atlas.is_riparian_reserve(Point::new(-60_000, -60_430)));
        assert!(!atlas.is_riparian_reserve(Point::new(-60_000, -60_431)));
    }

    #[test]
    fn broad_phase_covers_diagonal_contacts_across_signed_bins() {
        let diagonal = RiverSegment {
            from: Point::new(-60_050, -60_150),
            to: Point::new(-59_950, -59_850),
            width_m: 10,
        };
        let atlas = atlas(&[diagonal], Vec::new());
        let mut covered = 0;
        let mut in_bank = 0;
        for y in -60_184..-59_815 {
            for x in -60_084..-59_915 {
                let point = Point::new(x, y);
                if atlas.is_riparian_reserve(point) {
                    assert!(atlas.riparian_reserve_near(point, Point::new(x + 1, y + 1)));
                    let chunk = point.chunk().origin();
                    assert!(atlas.riparian_reserve_near(
                        chunk,
                        Point::new(chunk.x + crate::CHUNK_SIZE, chunk.y + crate::CHUNK_SIZE),
                    ));
                    covered += 1;
                    in_bank += usize::from(atlas.riparian_ground(point).is_some());
                }
            }
        }
        assert!(covered > 10_000 && in_bank > 6_000);
        // This point overlaps the diagonal reach's x/y bounds but misses its bank.
        assert!(
            !atlas
                .riparian_reserve_near(Point::new(-60_040, -59_850), Point::new(-60_039, -59_849),)
        );
        let lo = Point::new(i32::MIN, i32::MIN);
        let hi = Point::new(i32::MAX, i32::MAX);
        assert!(atlas.riparian_reserve_near(lo, hi));
        assert!(!atlas.riparian_reserve_near(hi, lo));
        assert!(!atlas.riparian_reserve_near(lo, Point::new(REGION_MIN_X, REGION_MIN_Y)));
        assert!(!atlas.is_riparian_reserve(hi));
    }

    #[test]
    fn lake_reserve_tracks_the_actual_bank_and_keeps_water_natural_ground_empty() {
        let lake = Lake::eastern(731);
        let mut probes = 0;
        let atlas = atlas(&[], vec![lake]);
        let lake = &atlas.lakes[0];
        for shore in lake.shore_sites() {
            for y in shore.water.y - 6..=shore.water.y + 6 {
                let line = lake.shoreline_x(y).unwrap();
                for x in line - 72..=line + 3 {
                    let point = Point::new(x, y);
                    let water = lake.contains(point);
                    let bank = lake.bank_at(point);
                    assert_eq!(atlas.is_riparian_reserve(point), water || bank);
                    assert_eq!(atlas.riparian_ground(point).is_some(), bank && !water);
                    if water || bank {
                        assert!(atlas.riparian_reserve_near(point, Point::new(x + 1, y + 1)));
                        probes += 1;
                    }
                }
            }
        }
        assert!(probes > 800);
    }
}
