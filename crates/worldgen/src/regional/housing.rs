//! Enumerate retained parcels by neighborhood. A rectangular chunk survey
//! revisits large buildings, misses much of the housing behind long streets
//! and cannot tell a proposed facility from a built address.
use super::RegionalWorld;
use crate::{BuildingPlan, Point, geom::distance_squared};
use rustc_hash::FxHashSet;

impl RegionalWorld {
    /// Visit occupied grid frontages and relocation tracts, starting near
    /// `focus`. Returning false stops the survey without furnishing further
    /// lots. The caller decides which rooms are suitable for each use.
    pub fn visit_neighborhood_buildings(
        &self,
        focus: Point,
        pinned: Option<Point>,
        mut visit: impl FnMut(Point, &BuildingPlan) -> bool,
    ) {
        let mut anchors = self.atlas().settlements().to_vec();
        anchors.sort_unstable_by_key(|s| (distance_squared(focus, s.center), s.id));
        let mut seen = FxHashSet::default();
        let mut retained = |door: Point| {
            seen.insert(door)
                && !self.is_legacy_building_suppressed(door, pinned)
                && self.building_id_at(door) == Some(door)
        };
        for anchor in anchors {
            let parcels = self
                .urban_districts()
                .iter()
                .filter(|d| d.settlement == anchor.id)
                .map(|d| (d.id, &d.parcels))
                .chain(
                    self.settlement_tracts()
                        .iter()
                        .filter(|t| t.settlement == anchor.id)
                        .map(|t| (t.id, &t.parcels)),
                );
            for (district, parcels) in parcels {
                for parcel in parcels {
                    if let Some(plan) = parcel.plan_ref()
                        && retained(plan.id)
                        && !visit(district, plan)
                    {
                        return;
                    }
                }
            }

            let district = self.district(anchor);
            let here = district.block_at(anchor.center).key;
            let mut blocks: Vec<_> = district.blocks_near_center(anchor.radius).collect();
            blocks.sort_unstable_by_key(|b| (distance_squared(here, b.key), b.key));
            for block in blocks {
                let lots = self.live_lots_for_block(district, block, anchor);
                for &lot in lots.iter() {
                    if !retained(lot.door) {
                        continue;
                    }
                    let mut plan = self.plan_lot(lot, self.select_cellar(lot));
                    self.preserves_markets.furnish(&mut plan);
                    if !visit(anchor.center, &plan) {
                        return;
                    }
                }
            }
        }
    }
}
