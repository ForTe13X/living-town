//! Reassign existing belt housing within the same block and its original frontages.

use crate::{
    Point, Terrain,
    district::{Block, BuildingLot, District},
    region::Settlement,
    sample,
};

use super::{RegionalWorld, roads::append_route};

const RANK: u64 = 0xdcfe_5874_2192_cc35;
const ADMISSION: u64 = 0x18f6_5c04_2a9c_db73;
pub const HOUSING_MIX_ADMISSION_PERCENT: u64 = 18;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HousingMixKind {
    Single,
    Duplex,
    LargeApartment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HousingMixBuilding {
    pub door: Point,
    pub approach: Point,
    pub sidewalk: Point,
    pub before_units: u8,
    pub units: u8,
    pub kind: HousingMixKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HousingMixPair {
    pub settlement: u32,
    pub block: Point,
    pub min: Point,
    /// Exclusive upper corner of the pair's city block.
    pub max: Point,
    pub buildings: [HousingMixBuilding; 2],
    street_corners: [Point; 4],
}

impl HousingMixPair {
    /// The existing continuous public route from the first sidewalk to the second.
    pub fn street_route(self) -> Vec<Point> {
        street_tiles(self.street_corners)
    }
}

fn street_tiles(corners: [Point; 4]) -> Vec<Point> {
    let mut path = Vec::new();
    append_route(
        corners.windows(2).map(|p| (p[0], p[1])),
        &mut path,
        usize::MAX,
    );
    path
}

#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub description: HousingMixPair,
    lots: [BuildingLot; 2],
}

impl Fit {
    pub(super) fn apply(self, lot: BuildingLot) -> BuildingLot {
        self.lots
            .into_iter()
            .find(|fitted| fitted.door == lot.door)
            .unwrap_or(lot)
    }
}

pub(super) type HousingMix = super::block_cache::BlockCache<Fit>;

#[derive(Clone, Copy)]
struct Candidate {
    lot: BuildingLot,
    sidewalk: Point,
    units: u8,
}

impl Candidate {
    fn describe(self, units: u8) -> HousingMixBuilding {
        let kind = match units {
            1 => HousingMixKind::Single,
            2 => HousingMixKind::Duplex,
            _ => HousingMixKind::LargeApartment,
        };
        HousingMixBuilding {
            door: self.lot.door,
            approach: self.lot.outward_from_door(1),
            sidewalk: self.sidewalk,
            before_units: self.units,
            kind,
            units,
        }
    }

    fn area(self) -> i32 {
        let rect = self.lot.rect();
        (rect.max.x - rect.min.x) * (rect.max.y - rect.min.y)
    }
}

impl RegionalWorld {
    /// The fitted pair for a point owned by an affected ordinary district block.
    pub fn housing_mix_at(&self, point: Point) -> Option<HousingMixPair> {
        self.housing_mix.as_ref()?;
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        self.housing_mix_fit(district, district.block_at(point), anchor)
            .map(|fit| fit.description)
    }

    pub fn housing_mix_building_at(&self, door: Point) -> Option<HousingMixBuilding> {
        self.housing_mix_at(door)?
            .buildings
            .into_iter()
            .find(|building| building.door == door)
    }

    pub(super) fn housing_mix_fit(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Option<Fit> {
        let mix = self.housing_mix.as_ref()?;
        let draw = sample(
            self.seed ^ u64::from(anchor.id),
            ADMISSION,
            block.key.x,
            block.key.y,
        );
        if draw % 100 >= HOUSING_MIX_ADMISSION_PERCENT
            || !district.infill_belt(block)
            || !(district.infill_collector(block, 1)
                || district.infill_collector(block, -1)
                || self.near_arterial(block))
        {
            return None;
        }
        mix.fit((anchor.id, block.key), || {
            self.fit_housing_pair(district, block, anchor)
        })
    }

    fn fit_housing_pair(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Option<Fit> {
        let candidates: Vec<_> = self
            .baseline_lots_in(district, block, anchor, block.rect.min, block.rect.max)
            .filter_map(|lot| {
                Some(Candidate {
                    units: lot.belt_apartment_units()?,
                    sidewalk: self.housing_mix_sidewalk(lot, anchor)?,
                    lot,
                })
            })
            .collect();
        let draw = sample(
            self.seed ^ u64::from(anchor.id),
            RANK,
            block.key.x,
            block.key.y,
        );
        let low_units = if draw.is_multiple_of(3) { 1 } else { 2 };
        let mut options = Vec::new();
        for (i, &a) in candidates.iter().enumerate() {
            for &b in &candidates[i + 1..] {
                let total = a.units + b.units - low_units;
                if !(10..=17).contains(&total) {
                    continue;
                }
                let [small, large] = if (a.area(), a.lot.door) < (b.area(), b.lot.door) {
                    [a, b]
                } else {
                    [b, a]
                };
                let pitch =
                    a.sidewalk.x.abs_diff(b.sidewalk.x) + a.sidewalk.y.abs_diff(b.sidewalk.y);
                let tie = sample(
                    draw,
                    RANK.rotate_left(20),
                    large.lot.door.x,
                    large.lot.door.y,
                );
                options.push((
                    (pitch, tie, small.lot.door, large.lot.door),
                    small,
                    large,
                    total,
                ));
            }
        }
        options.sort_unstable_by_key(|option| option.0);
        options.into_iter().find_map(|(_, small, large, total)| {
            Some(Fit {
                description: HousingMixPair {
                    settlement: anchor.id,
                    block: block.key,
                    min: block.rect.min,
                    max: block.rect.max,
                    buildings: [small.describe(low_units), large.describe(total)],
                    street_corners: self.verify_housing_street(
                        block,
                        anchor,
                        small.sidewalk,
                        large.sidewalk,
                    )?,
                },
                lots: [
                    small.lot.with_housing_mix(self.seed, low_units)?,
                    large.lot.with_housing_mix(self.seed, total)?,
                ],
            })
        })
    }

    fn verify_housing_street(
        &self,
        block: Block,
        anchor: Settlement,
        from: Point,
        to: Point,
    ) -> Option<[Point; 4]> {
        let mut sides = [block.rect.min.x, block.rect.max.x];
        sides.sort_by_key(|&side| from.x.abs_diff(side) + to.x.abs_diff(side));
        let same_frontage = (from.y == to.y).then_some([from, from, to, to]);
        same_frontage
            .into_iter()
            .chain(sides.map(|x| [from, Point::new(x, from.y), Point::new(x, to.y), to]))
            .find(|&corners| {
                street_tiles(corners).into_iter().all(|p| {
                    self.housing_mix_surface(p, anchor).is_some_and(|tile| {
                        matches!(
                            tile.terrain,
                            Terrain::Road | Terrain::Bridge | Terrain::Pavement
                        ) && tile.walkable()
                    })
                })
            })
    }

    fn housing_mix_surface(&self, point: Point, anchor: Settlement) -> Option<crate::Tile> {
        let sample = self.atlas.sample(point)?;
        (sample.settlement?.id == anchor.id).then(|| {
            self.site_tile(point, sample.elevation_m)
                .unwrap_or_else(|| self.compose(point, sample, None))
        })
    }

    fn housing_mix_sidewalk(&self, lot: BuildingLot, anchor: Settlement) -> Option<Point> {
        for metres in 1..=8 {
            let point = lot.outward_from_door(metres);
            if !self.atlas.is_dry_ground(point) {
                return None;
            }
            let tile = self.housing_mix_surface(point, anchor)?;
            if tile.terrain == Terrain::Pavement && tile.walkable() {
                return Some(point);
            }
            if tile.terrain != Terrain::Grass || !tile.walkable() {
                return None;
            }
        }
        None
    }
}
