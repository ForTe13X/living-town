//! Admit ordinary street properties against the actual channel-side reserve.
use super::{
    BuildingLot, District, Ground, RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION, RegionalWorld,
};
use crate::Point;

const PRIVATE_APPROACH_LIMIT: i32 = 24;

impl RegionalWorld {
    pub(super) fn riparian_frontage_fits(&self, district: District, lot: BuildingLot) -> bool {
        if self.version < RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION
            || lot.door == self.objective.door
        {
            return true;
        }
        let bounds = lot.rect();
        // Include private approaches and the offset residence entrances of
        // shops. The common dry case never expands the footprint into tiles.
        let halo = PRIVATE_APPROACH_LIMIT;
        if !self.atlas.riparian_reserve_near(
            Point::new(bounds.min.x - halo, bounds.min.y - halo),
            Point::new(bounds.max.x + halo, bounds.max.y + halo),
        ) {
            return true;
        }
        if lot
            .footprint_tiles()
            .any(|p| self.atlas.is_riparian_reserve(p))
        {
            return false;
        }

        let outside = lot.outward_from_door(1);
        let (dx, dy) = (outside.x - lot.door.x, outside.y - lot.door.y);
        let private = |p| district.ground(district.block_at(p), p) == Ground::Yard;
        let clear = |p| !self.atlas.is_riparian_reserve(p);
        let lead_clears = |door: Point| {
            (1..=PRIVATE_APPROACH_LIMIT)
                .map(|i| Point::new(door.x + dx * i, door.y + dy * i))
                .take_while(|&p| private(p))
                .all(clear)
        };
        lead_clears(lot.door)
            && lot
                .storefront_approach()
                .is_none_or(|points| points.into_iter().all(|p| !private(p) || clear(p)))
            && lot.shop_access().is_none_or(|site| {
                clear(site.resident_entrance)
                    && site
                        .resident_approach
                        .iter()
                        .all(|&p| !private(p) || clear(p))
            })
    }

    pub(super) fn riparian_refit(
        &self,
        district: District,
        previous: BuildingLot,
        candidate: BuildingLot,
    ) -> BuildingLot {
        if self.version >= RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION
            && previous != candidate
            && !self.riparian_frontage_fits(district, candidate)
        {
            previous
        } else {
            candidate
        }
    }

    pub(super) fn reserves_riparian_ground(&self, point: Point) -> bool {
        self.version >= RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION
            && self.atlas.is_riparian_reserve(point)
    }
}
