//! Complete-address surveys of occupied neighborhoods.
use super::{RegionalWorld, Settlement};
use crate::{BuildingKind, BuildingPlan, Point};
use std::collections::BTreeMap;

/// One generated building, keyed by its real entrance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontageBuilding {
    pub door: Point,
    pub center: Point,
    pub grade_size: [i32; 2],
    pub kind: BuildingKind,
    pub contains_dwellings: bool,
    pub contains_retail: bool,
    pub contains_civic: bool,
}

impl FrontageBuilding {
    fn from_plan(world: &RegionalWorld, p: &BuildingPlan) -> Self {
        let mut lo = p.door;
        let mut hi = p.door;
        for cell in &p.tiles {
            lo.x = lo.x.min(cell.x);
            lo.y = lo.y.min(cell.y);
            hi.x = hi.x.max(cell.x);
            hi.y = hi.y.max(cell.y);
        }
        let contains_civic = p.kind == BuildingKind::Hospital
            || (p.kind == BuildingKind::Civic
                && (p.civic_venue().is_some()
                    || world.civic_sites().iter().any(|s| s.id == p.door)));
        Self {
            door: p.door,
            grade_size: [hi.x - lo.x + 1, hi.y - lo.y + 1],
            center: Point::new((lo.x + hi.x + 1) / 2, (lo.y + hi.y + 1) / 2),
            kind: p.kind,
            contains_dwellings: !p.dwellings.is_empty()
                || matches!(p.kind, BuildingKind::House | BuildingKind::Apartment),
            contains_retail: p.kind == BuildingKind::Shop || p.storefront.is_some(),
            contains_civic,
        }
    }
}

impl RegionalWorld {
    /// Survey ordinary street properties by entrance inside half-open bounds.
    /// Includes businesses inside apartment buildings and dwellings above shops.
    pub fn district_frontages(
        &self,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> Vec<FrontageBuilding> {
        if min.x >= max.x || min.y >= max.y {
            return Vec::new();
        }
        let district = self.district(anchor);
        let first = district.block_at(min).key;
        let last = district.block_at(Point::new(max.x - 1, max.y - 1)).key;
        let mut buildings = Vec::new();
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let block = district.block(Point::new(x, y));
                for lot in
                    self.live_lots_in(district, block, anchor, block.rect.min, block.rect.max)
                {
                    let p = lot.door;
                    if !(min.x..max.x).contains(&p.x)
                        || !(min.y..max.y).contains(&p.y)
                        || self
                            .atlas
                            .sample(p)
                            .and_then(|s| s.settlement)
                            .map(|s| s.id)
                            != Some(anchor.id)
                    {
                        continue;
                    }
                    let bounds = lot.rect();
                    buildings.push(FrontageBuilding {
                        door: p,
                        grade_size: [bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y],
                        center: Point::new(
                            (bounds.min.x + bounds.max.x) / 2,
                            (bounds.min.y + bounds.max.y) / 2,
                        ),
                        kind: lot.frontage_kind(),
                        contains_dwellings: lot.dwelling_count() > 0,
                        contains_retail: lot.frontage_kind() == BuildingKind::Shop
                            || lot.storefront().is_some(),
                        contains_civic: false,
                    });
                }
            }
        }
        buildings.extend(
            self.highstreet
                .plans_in_settlement(anchor.id)
                .filter(|p| {
                    (min.x..max.x).contains(&p.door.x) && (min.y..max.y).contains(&p.door.y)
                })
                .map(|p| FrontageBuilding::from_plan(self, p)),
        );
        buildings
    }

    /// Census all ordinary and special buildings by entrance in a half-open area.
    /// Both paths use the same materialization sources as streamed chunks.
    pub fn frontage_buildings_in(&self, min: Point, max: Point) -> Vec<FrontageBuilding> {
        if min.x >= max.x || min.y >= max.y {
            return Vec::new();
        }
        let mut addresses = BTreeMap::new();
        for &town in self.atlas.settlements() {
            let a = Point::new(
                min.x.max(town.center.x - town.radius),
                min.y.max(town.center.y - town.radius),
            );
            let b = Point::new(
                max.x.min(town.center.x + town.radius + 1),
                max.y.min(town.center.y + town.radius + 1),
            );
            for address in self.district_frontages(town, a, b) {
                addresses.insert(address.door, address);
            }
        }
        let lo = min.chunk();
        let hi = Point::new(max.x - 1, max.y - 1).chunk();
        let mut plans = Vec::new();
        for cy in lo.y..=hi.y {
            for cx in lo.x..=hi.x {
                let chunk = crate::ChunkCoord::new(cx, cy);
                self.append_site_buildings(chunk, &mut plans);
                for p in plans.drain(..).filter(|p| {
                    p.door.chunk() == chunk
                        && (min.x..max.x).contains(&p.door.x)
                        && (min.y..max.y).contains(&p.door.y)
                }) {
                    addresses.insert(p.door, FrontageBuilding::from_plan(self, &p));
                }
            }
        }
        addresses.into_values().collect()
    }
}
