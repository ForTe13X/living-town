//! Pair neighboring business parcels with open space and a checked curb connection.
use super::{
    Block, BuildingLot, District, FrontageZone, OCCUPIER, PRECINCT, RegionalWorld, Settlement,
    Zoning,
};
use crate::{
    BuildingKind, CHUNK_SIZE, ChunkCoord, Point, Terrain, Tile, district::Ground,
    region::RegionSample, sample,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontageYardKind {
    ServiceYard,
    ShopCourt,
}

/// An unroofed parcel attached to a surviving operator on the same street.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontageYard {
    pub kind: FrontageYardKind,
    pub min: Point,
    /// Exclusive bounds of the yard itself; its driveway continues to the street.
    pub max: Point,
    pub entrance: Point,
    pub operator: Point,
    pub(in crate::regional) source: Option<crate::district::SourceFrontage>,
    /// First district sidewalk tile encountered from the public road centerline.
    pub curb: Point,
    pub street: Point,
}

impl FrontageYard {
    fn fit(
        world: &RegionalWorld,
        anchor: Settlement,
        donor: BuildingLot,
        operator: Point,
        street_y: i32,
        zone: FrontageZone,
    ) -> Option<Self> {
        if donor.door.x.abs_diff(operator.x) > 84 {
            return None;
        }
        // Validate both curb cuts and the public street connecting these parcels.
        // The retired lot already passed the district's dry footprint admission.
        for door in [donor.door, operator] {
            let mut previous = None::<u16>;
            for y in door.y.min(street_y)..=door.y.max(street_y) {
                let point = Point::new(door.x, y);
                let s = world.atlas.sample(point)?;
                if s.water
                    || s.settlement?.id != anchor.id
                    || previous.is_some_and(|p| p.abs_diff(s.elevation_m) > 1)
                    || world.site_tile(point, s.elevation_m).is_some()
                    || !world.compose(point, s, None).walkable()
                {
                    return None;
                }
                previous = Some(s.elevation_m);
            }
        }
        let mut previous = None::<u16>;
        for x in donor.door.x.min(operator.x)..=donor.door.x.max(operator.x) {
            let p = Point::new(x, street_y);
            let s = world.atlas.sample(p)?;
            if s.water
                || s.settlement?.id != anchor.id
                || previous.is_some_and(|h| h.abs_diff(s.elevation_m) > 1)
                || world.site_tile(p, s.elevation_m).is_some()
                || world.compose(p, s, None).terrain != Terrain::Road
            {
                return None;
            }
            previous = Some(s.elevation_m);
        }
        let bounds = donor.rect();
        let district = world.district(anchor);
        let toward = (donor.door.y - street_y).signum();
        let curb = (1..=donor.door.y.abs_diff(street_y))
            .map(|n| Point::new(donor.door.x, street_y + n as i32 * toward))
            .find(|&p| district.ground(district.block_at(p), p) == Ground::Sidewalk)?;
        let yard = Self {
            kind: if zone == FrontageZone::Works {
                FrontageYardKind::ServiceYard
            } else {
                FrontageYardKind::ShopCourt
            },
            min: bounds.min,
            max: bounds.max,
            entrance: donor.door,
            operator,
            source: donor.frontage,
            curb,
            street: Point::new(donor.door.x, street_y),
        };
        let min = Point::new(
            bounds.min.x.min(yard.entrance.x - 1),
            bounds.min.y.min(yard.curb.y).min(yard.entrance.y),
        );
        let max = Point::new(
            bounds.max.x.max(yard.entrance.x + 2),
            bounds.max.y.max(yard.curb.y + 1).max(yard.entrance.y + 1),
        );
        world
            .riparian_private_ground_fits(min, max, |point| {
                bounds.contains(point)
                    || yard.surface(point).is_some()
                        && district.ground(district.block_at(point), point) == Ground::Yard
            })
            .then_some(yard)
    }

    /// Physical surface of the unroofed property and its three-tile driveway to the curb.
    pub fn surface(self, p: Point) -> Option<Terrain> {
        if p.x.abs_diff(self.entrance.x) <= 1
            && (self.entrance.y.min(self.curb.y)..=self.entrance.y.max(self.curb.y)).contains(&p.y)
        {
            return Some(Terrain::Pavement);
        }
        if !(self.min.x..self.max.x).contains(&p.x) || !(self.min.y..self.max.y).contains(&p.y) {
            return None;
        }
        let edge = (p.x - self.min.x)
            .min(self.max.x - 1 - p.x)
            .min(p.y - self.min.y)
            .min(self.max.y - 1 - p.y);
        let paved = match self.kind {
            FrontageYardKind::ServiceYard => edge > 0 || p.x.abs_diff(self.entrance.x) <= 2,
            FrontageYardKind::ShopCourt => {
                p.x.abs_diff(self.entrance.x) <= 1
                    || p.y.abs_diff(self.entrance.y) <= 2
                    || edge == 2
            }
        };
        Some(if paved {
            Terrain::Pavement
        } else {
            Terrain::Grass
        })
    }
}

impl Zoning {
    pub(in crate::regional) fn yards(
        &self,
        world: &RegionalWorld,
        district: District,
        anchor: Settlement,
        block: Block,
    ) -> Option<Arc<Vec<FrontageYard>>> {
        self.yards.fit((anchor.id, block.key), || {
            let street_rows = [block.rect.min.y, block.rect.max.y];
            let mut yards = Vec::new();
            let mut rows = [Vec::new(), Vec::new()];
            if !district.frontages(block).any(|(_, l, r)| {
                street_rows.iter().enumerate().any(|(i, &y)| {
                    let p = Point::new((l + r) / 2, y + if i == 0 { 1 } else { -1 });
                    matches!(
                        self.zone(world, district, anchor, block, p, None),
                        FrontageZone::HighStreet | FrontageZone::Works
                    )
                })
            }) {
                return None;
            }
            for original in
                world.retained_lots_in(district, block, anchor, block.rect.min, block.rect.max)
            {
                if original.door == world.objective.door {
                    continue;
                }
                let zone = self.zone(
                    world,
                    district,
                    anchor,
                    block,
                    original.door,
                    original.frontage.map(|f| f.street_y),
                );
                if !matches!(zone, FrontageZone::HighStreet | FrontageZone::Works) {
                    continue;
                }
                let row = usize::from(original.outward_from_door(1).y > original.door.y);
                let lot = world.riparian_refit(
                    district,
                    original,
                    self.fit_lot(world, district, anchor, block, original),
                );
                rows[row].push((original, lot, zone));
            }
            for (row, street_y) in rows.into_iter().zip(street_rows) {
                for (zone, kind) in [
                    (FrontageZone::Works, BuildingKind::Workshop),
                    (FrontageZone::HighStreet, BuildingKind::Shop),
                ] {
                    let mut operators: Vec<_> = row
                        .iter()
                        .filter(|&&(_, lot, z)| {
                            z == zone && lot.frontage_kind() == kind && lot.has_operating_frontage()
                        })
                        .map(|&(_, lot, _)| lot)
                        .collect();
                    operators.sort_by_key(|lot| {
                        (
                            sample(world.seed, PRECINCT, lot.door.x, lot.door.y),
                            lot.door,
                        )
                    });
                    let keep = if zone == FrontageZone::HighStreet && row.len() >= 5 {
                        2
                    } else {
                        1
                    };
                    operators.truncate(keep);
                    if operators.is_empty() {
                        continue;
                    }
                    for &(original, lot, z) in &row {
                        if z != zone
                            || operators.iter().any(|op| op.door == lot.door)
                            || !original.may_become_frontage_yard()
                        {
                            continue;
                        }
                        // Retain some independent mixed-use and residential occupants on a shopping street.
                        if zone == FrontageZone::HighStreet
                            && lot.frontage_kind() != BuildingKind::Shop
                            && sample(world.seed, OCCUPIER, lot.door.y, lot.door.x)
                                .is_multiple_of(3)
                        {
                            continue;
                        }
                        let Some(owner) = operators
                            .iter()
                            .min_by_key(|op| op.door.x.abs_diff(lot.door.x))
                        else {
                            continue;
                        };
                        if let Some(yard) =
                            FrontageYard::fit(world, anchor, original, owner.door, street_y, zone)
                        {
                            yards.push(yard);
                        }
                    }
                }
            }
            (!yards.is_empty()).then(|| Arc::new(yards))
        })
    }
}
impl RegionalWorld {
    /// Distinct yards whose grounds or curb apron physically intersect this chunk.
    pub fn frontage_yards_in_chunk(&self, coord: ChunkCoord) -> Vec<FrontageYard> {
        let Some(zoning) = &self.zoning else {
            return Vec::new();
        };
        let min = coord.origin();
        let max = Point::new(min.x + CHUNK_SIZE, min.y + CHUNK_SIZE);
        let mut yards = Vec::new();
        for &anchor in self.atlas.settlements() {
            let nearest = Point::new(
                anchor.center.x.clamp(min.x, max.x - 1),
                anchor.center.y.clamp(min.y, max.y - 1),
            );
            if super::distance_squared(anchor.center, nearest)
                > i64::from(anchor.radius + CHUNK_SIZE).pow(2)
            {
                continue;
            }
            let district = self.district(anchor);
            for block in district.blocks_in_chunk(coord) {
                let Some(sites) = zoning.yards(self, district, anchor, block) else {
                    continue;
                };
                for &yard in sites
                    .iter()
                    .filter(|yard| !self.highstreet.retires_yard(yard.entrance))
                {
                    let x = min.x.max(yard.min.x);
                    let end_x = max.x.min(yard.max.x);
                    let y = min.y.max(yard.min.y.min(yard.curb.y));
                    let end_y = max.y.min(yard.max.y.max(yard.curb.y + 1));
                    if (y..end_y)
                        .any(|py| (x..end_x).any(|px| yard.surface(Point::new(px, py)).is_some()))
                    {
                        yards.push(yard);
                    }
                }
            }
        }
        yards.sort_unstable_by_key(|s| s.entrance);
        yards.dedup_by_key(|s| s.entrance);
        yards
    }

    pub fn frontage_yard_at(&self, point: Point) -> Option<FrontageYard> {
        let anchor = self.atlas.sample(point)?.settlement?;
        let d = self.district(anchor);
        if d.ground(d.block_at(point), point) == crate::district::Ground::Street {
            return None;
        }
        self.yard_on(anchor, point)
    }

    fn yard_on(&self, anchor: Settlement, point: Point) -> Option<FrontageYard> {
        let district = self.district(anchor);
        self.zoning
            .as_ref()?
            .yards(self, district, anchor, district.block_at(point))?
            .iter()
            .find(|yard| {
                !self.highstreet.retires_yard(yard.entrance) && yard.surface(point).is_some()
            })
            .copied()
    }

    pub(in crate::regional) fn with_frontage_surface(
        &self,
        point: Point,
        sample: RegionSample,
        tile: Tile,
    ) -> Tile {
        if self.zoning.is_none()
            || tile.feature.is_some()
            || matches!(
                tile.terrain,
                Terrain::Floor | Terrain::Road | Terrain::Bridge | Terrain::Water
            )
        {
            return tile;
        }
        if let Some(drive) = self.driveway_tile(point, sample, tile) {
            return drive;
        }
        if self.commercial_pavement(point, sample) {
            return Tile {
                terrain: Terrain::Pavement,
                ..tile
            };
        }
        sample
            .settlement
            .and_then(|s| self.yard_on(s, point))
            .and_then(|y| {
                if let Some(court) = crate::regional::parking::YardParking::fit(y)
                    && court.paved(point)
                {
                    let occupied = court.bays(self.seed).into_iter().any(|b| b.blocks(point));
                    return Some(Tile {
                        terrain: Terrain::Pavement,
                        feature: occupied.then_some(crate::Feature::ParkedVehicle),
                        ..tile
                    });
                }
                y.surface(point).map(|terrain| Tile { terrain, ..tile })
            })
            .unwrap_or(tile)
    }
}
