//! Ordinary frontages share demand across real street intersections and admitted sites.
mod civic_access;
mod commercial_run;
mod operations;
mod survey;
mod works_access;
mod yards;
use super::block_cache::BlockCache;
pub use civic_access::CivicRoadConnection;
use civic_access::CivicRoads;
pub(super) use civic_access::{CIVIC_WALK_LIMIT, civic_owner};
pub use commercial_run::CommercialStreetRun;
use commercial_run::CommercialStreetRuns;
use operations::OperationBlock;
pub use operations::{FrontageOperation, FrontageOperationKind};
pub use survey::FrontageBuilding;
pub use works_access::WorksRoadConnection;
use works_access::WorksRoads;
pub use yards::{FrontageYard, FrontageYardKind};
#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
use super::{Block, BuildingLot, District, RegionalWorld, Settlement, distance_squared};
use crate::{BuildingKind, Point, Terrain, region::SettlementKind, sample};
use std::{collections::BTreeMap, sync::Arc};

const PRECINCT: u64 = 0x7d01_e167_db1f_5931;
const OCCUPIER: u64 = 0x5134_6ea0_c8da_c5f5;

pub(in crate::regional) fn main_street_width(kind: SettlementKind) -> i32 {
    match kind {
        SettlementKind::Metro => 5,
        SettlementKind::Regional => 3,
        SettlementKind::Town => 2,
        SettlementKind::Village => 1,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FrontageZone {
    Residential,
    HighStreet,
    Works,
    Civic,
}

mod operations_cache_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{BlockCache, OperationBlock};

    pub(super) fn serialize<S: Serializer>(
        value: &Option<BlockCache<OperationBlock>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.is_some().serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<BlockCache<OperationBlock>>, D::Error> {
        Ok(bool::deserialize(deserializer)?.then(BlockCache::default))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Zoning {
    civic: CivicDemand,
    works: Option<WorksRoads>,
    commercial_runs: Option<CommercialStreetRuns>,
    #[serde(skip)]
    yards: BlockCache<Arc<Vec<FrontageYard>>>,
    #[serde(with = "operations_cache_serde")]
    operations: Option<BlockCache<OperationBlock>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum CivicDemand {
    Radius(BTreeMap<u32, Vec<Point>>),
    Roads(CivicRoads),
}

impl Zoning {
    pub(super) fn clear_plans(&self) {
        self.yards.clear();
        if let Some(operations) = &self.operations {
            operations.clear();
        }
    }

    pub(super) fn civic_connection(&self, town: u32, street: Point) -> Option<CivicRoadConnection> {
        let CivicDemand::Roads(roads) = &self.civic else {
            return None;
        };
        roads.connection(town, street)
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let (civic, (works, commercial_runs)) = rayon::join(
            || {
                if world.version >= super::CIVIC_ROAD_ZONING_REGION_GENERATOR_VERSION {
                    CivicDemand::Roads(CivicRoads::plan(world))
                } else {
                    CivicDemand::Radius(Self::legacy_civic_sites(world))
                }
            },
            || {
                rayon::join(
                    || {
                        (world.version >= super::CONNECTED_WORKS_REGION_GENERATOR_VERSION)
                            .then(|| WorksRoads::plan(world))
                    },
                    || {
                        (world.version >= super::COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION)
                            .then(|| CommercialStreetRuns::plan(world))
                    },
                )
            },
        );
        Self {
            civic,
            works,
            commercial_runs,
            yards: BlockCache::default(),
            operations: None,
        }
    }

    fn legacy_civic_sites(world: &RegionalWorld) -> BTreeMap<u32, Vec<Point>> {
        let mut civic: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for point in world.civic_sites().iter().map(|s| s.access).chain(
            world
                .hospitals()
                .chain(world.public_venues())
                .map(|b| b.door),
        ) {
            if let Some(settlement) = world
                .atlas
                .settlements()
                .iter()
                .min_by_key(|s| (distance_squared(s.center, point), s.id))
            {
                civic.entry(settlement.id).or_default().push(point);
            }
        }
        civic
    }

    fn zone(
        &self,
        world: &RegionalWorld,
        district: District,
        anchor: Settlement,
        block: Block,
        point: Point,
        signed_street: Option<i32>,
    ) -> FrontageZone {
        // Use one address on the facing public street for both sides. The
        // street's jittered physical position comes from the materialized grid.
        let (south, street) = facing_street(block, point);
        let row = block.key.y + i32::from(south);
        let signed_street = Point::new(point.x, signed_street.unwrap_or(street.y));
        let civic = match &self.civic {
            CivicDemand::Radius(sites) => sites.get(&anchor.id).is_some_and(|sites| {
                sites
                    .iter()
                    .any(|&site| distance_squared(site, street) <= 150 * 150)
            }),
            CivicDemand::Roads(roads) => roads.reaches(anchor.id, signed_street),
        };
        if civic {
            return FrontageZone::Civic;
        }
        let works = if let Some(roads) = &self.works {
            roads.reaches(anchor.id, signed_street)
        } else {
            world
                .industry
                .approaches
                .get(&anchor.id)
                .is_some_and(|traces| {
                    traces
                        .iter()
                        .any(|&sample| distance_squared(sample, street) <= 142 * 142)
                })
        };
        if works {
            return FrontageZone::Works;
        }
        let center_blocks = main_street_width(anchor.kind);
        if row == 0 && (-center_blocks..center_blocks).contains(&block.key.x) {
            return FrontageZone::HighStreet;
        }
        if let Some(runs) = &self.commercial_runs {
            return if runs.for_address(district, point, signed_street).is_some() {
                FrontageZone::HighStreet
            } else {
                FrontageZone::Residential
            };
        }
        // Each group of eight blocks can support one shorter commercial run on
        // a real local collector. Adjacent parcels share its extent and phase.
        let precinct_x = block.key.x.div_euclid(8);
        let phase = sample(world.seed ^ u64::from(anchor.id), PRECINCT, precinct_x, row);
        if district.infill_collector(block, if south { -1 } else { 1 })
            && (block.key.x.rem_euclid(8) - (1 + (phase % 6) as i32)).abs() <= 1
        {
            return FrontageZone::HighStreet;
        }
        FrontageZone::Residential
    }

    /// Fast O(1) zoned `BuildingKind` classifier matching [`Self::fit_lot`] without mutating or
    /// refitting interior geometry (used by `P19` regional survey evaluation).
    pub(super) fn effective_building_kind(
        &self,
        world: &RegionalWorld,
        district: District,
        anchor: Settlement,
        block: Block,
        lot: BuildingLot,
        base_kind: BuildingKind,
    ) -> BuildingKind {
        if base_kind == BuildingKind::Apartment || lot.frontage.is_none() {
            return base_kind;
        }
        let roll = sample(world.seed, OCCUPIER, lot.door.x, lot.door.y) % 100;
        let zone = self.zone(
            world,
            district,
            anchor,
            block,
            lot.door,
            lot.frontage.map(|f| f.street_y),
        );
        let target = match zone {
            FrontageZone::Works if roll < 85 => BuildingKind::Workshop,
            FrontageZone::Works if roll < 92 => BuildingKind::Shop,
            FrontageZone::HighStreet if roll < 73 => BuildingKind::Shop,
            FrontageZone::Civic if roll < 28 => BuildingKind::Shop,
            FrontageZone::Residential if roll < 12 && base_kind == BuildingKind::Shop => {
                return BuildingKind::Shop;
            }
            FrontageZone::Residential if roll < 2 => return base_kind,
            _ => BuildingKind::House,
        };
        if target == BuildingKind::Shop && base_kind != BuildingKind::Shop {
            let rect = lot.rect();
            let w = rect.max.x - rect.min.x;
            let d = rect.max.y - rect.min.y;
            if w < 7 || d < 10 {
                return base_kind;
            }
        }
        target
    }

    pub(super) fn fit_lot(
        &self,
        world: &RegionalWorld,
        district: District,
        anchor: Settlement,
        block: Block,
        lot: BuildingLot,
    ) -> BuildingLot {
        let roll = sample(world.seed, OCCUPIER, lot.door.x, lot.door.y) % 100;
        let zone = self.zone(
            world,
            district,
            anchor,
            block,
            lot.door,
            lot.frontage.map(|f| f.street_y),
        );
        // Preserve a few scattered garages/shops. The denser industrial
        // frontage concentrates small businesses along admitted freight routes.
        let target = match zone {
            FrontageZone::Works if roll < 85 => BuildingKind::Workshop,
            FrontageZone::Works if roll < 92 => BuildingKind::Shop,
            FrontageZone::HighStreet if roll < 73 => BuildingKind::Shop,
            FrontageZone::Civic if roll < 28 => BuildingKind::Shop,
            FrontageZone::Residential if roll < 12 && lot.frontage_kind() == BuildingKind::Shop => {
                return lot;
            }
            FrontageZone::Residential if roll < 2 => return lot,
            _ => BuildingKind::House,
        };
        let grade_shop = target == BuildingKind::Shop && !roll.is_multiple_of(5);
        let fit = district.fit_frontage(lot, target, grade_shop);
        if fit == lot {
            return lot;
        }
        // Sidewalks follow each existing jittered street edge. Check the
        // entire public approach, including the upper dwelling's entrance.
        let open_front = |door: Point| {
            let toward = fit.outward_from_door(1).y - fit.door.y;
            let street_y = if toward < 0 {
                block.rect.min.y
            } else {
                block.rect.max.y
            };
            let mut grade = None::<u16>;
            for offset in 1..=door.y.abs_diff(street_y) {
                let point = Point::new(door.x, door.y + toward * offset as i32);
                let Some(s) = world.atlas.sample(point) else {
                    return false;
                };
                if s.water
                    || s.settlement.map(|a| a.id) != Some(anchor.id)
                    || grade.is_some_and(|g| g.abs_diff(s.elevation_m) > 1)
                    || world.site_tile(point, s.elevation_m).is_some()
                {
                    return false;
                }
                grade = Some(s.elevation_m);
                let tile = world.compose(point, s, None);
                if !tile.walkable() || tile.feature.is_some() {
                    return false;
                }
                if tile.terrain == Terrain::Road {
                    return true;
                }
            }
            false
        };
        if open_front(fit.door)
            && fit
                .shop_access()
                .is_none_or(|a| open_front(a.resident_entrance))
        {
            fit
        } else {
            lot
        }
    }
}

fn facing_street(block: Block, point: Point) -> (bool, Point) {
    let south = point.y - block.rect.min.y > block.rect.max.y - point.y;
    let y = if south {
        block.rect.max.y
    } else {
        block.rect.min.y
    };
    (south, Point::new(point.x, y))
}

impl RegionalWorld {
    /// Grade-connected secondary commercial frontage on the address's side of the street.
    pub fn commercial_street_run_at(&self, point: Point) -> Option<CommercialStreetRun> {
        let zoning = self.zoning.as_ref()?;
        let runs = zoning.commercial_runs.as_ref()?;
        let anchor = self.atlas.catchment_at(point)?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        let (south, mut street) = facing_street(block, point);
        let row = block.key.y + i32::from(south);
        if row == 0
            && (-main_street_width(anchor.kind)..main_street_width(anchor.kind))
                .contains(&block.key.x)
        {
            return None;
        }
        if let Some(frontage) = self
            .lot_at(point, anchor)
            .filter(|lot| lot.door == point)
            .and_then(|lot| lot.frontage)
        {
            street.y = frontage.street_y;
        }
        let run = runs.for_address(district, point, street)?;
        (zoning.zone(self, district, anchor, block, point, Some(street.y))
            == FrontageZone::HighStreet)
            .then_some(run)
    }

    /// Demand for ordinary street-facing properties inside this settlement.
    /// Special campuses retain their own admitted building programs.
    pub fn frontage_zone_at(&self, point: Point) -> Option<FrontageZone> {
        let zoning = self.zoning.as_ref()?;
        let anchor = self.atlas.catchment_at(point)?;
        let district = self.district(anchor);
        Some(zoning.zone(
            self,
            district,
            anchor,
            district.block_at(point),
            point,
            None,
        ))
    }

    /// Road connection supporting civic demand at an ordinary frontage address.
    pub fn civic_frontage_at(&self, point: Point) -> Option<CivicRoadConnection> {
        let zoning = self.zoning.as_ref()?;
        let anchor = self.atlas.catchment_at(point)?;
        let district = self.district(anchor);
        let (_, street) = facing_street(district.block_at(point), point);
        zoning.civic_connection(anchor.id, street)
    }

    /// Public road access to the freight gateway serving this frontage.
    pub fn works_frontage_at(&self, point: Point) -> Option<WorksRoadConnection> {
        let works = self.zoning.as_ref()?.works.as_ref()?;
        let anchor = self.atlas.catchment_at(point)?;
        let district = self.district(anchor);
        let (_, street) = facing_street(district.block_at(point), point);
        let street = self
            .lot_at(point, anchor)
            .filter(|lot| lot.door == point)
            .and_then(|lot| lot.frontage)
            .map_or(street, |front| Point::new(point.x, front.street_y));
        works.connection(anchor.id, street)
    }
}
