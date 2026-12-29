//! Level-aware access to the generated world. The region owns floor plans,
//! thresholds and stairs. The sandbox applies locks, actors and moving stock.
use super::town_interior::envelope::{TownEnvelope, TownSection};
use super::{
    NonGridBuilding, NonGridInteriorFixtures, ParcelUse, RegionalWorld,
    block_cache::SharedPlanCache, build_non_grid_interior_fixtures,
};
use crate::{
    ChunkCoord, Point,
    storeys::{BuildingStoreys, StoreyPosition, plan_building},
};
use std::sync::Arc;

type FloorKey = (ChunkCoord, Option<Point>);
type Floors = [Arc<BuildingStoreys>];

/// Derived from an immutable region. These caches are absent from saves.
pub(super) struct AccessCache {
    floors: SharedPlanCache<FloorKey, Floors>,
    fixtures: SharedPlanCache<u64, NonGridInteriorFixtures>,
    sections: SharedPlanCache<u64, TownSection>,
    envelopes: SharedPlanCache<(u64, Option<Point>), TownEnvelope>,
}

impl Default for AccessCache {
    fn default() -> Self {
        Self {
            // A regional crowd can revisit several hundred distinct signed chunks
            // in one movement tick. Keep that working set across storey queries.
            floors: SharedPlanCache::new(512),
            fixtures: SharedPlanCache::new(512),
            sections: SharedPlanCache::new(2048),
            envelopes: SharedPlanCache::new(512),
        }
    }
}

/// Structural classification of a horizontal move through a rotated town.
/// Unclaimed edges still require the ground or storey checks of their owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TownPassage {
    Unclaimed,
    Inside,
    Enter(u64),
    Exit,
    Blocked,
}

impl RegionalWorld {
    pub fn town_section(&self, building: &NonGridBuilding) -> TownSection {
        *self.access_cache.sections.get_or_init(building.id, || {
            Arc::new(TownSection::survey(self, building))
        })
    }

    pub fn town_envelope(
        &self,
        building: &NonGridBuilding,
        pinned: Option<Point>,
    ) -> Arc<TownEnvelope> {
        self.access_cache
            .envelopes
            .get_or_init((building.id, pinned), || {
                Arc::new(TownEnvelope::survey(self, building, pinned))
            })
    }

    /// A bin hit on a displaced building must never produce a phantom room.
    #[inline]
    pub fn active_town_building_at(
        &self,
        point: Point,
        pinned: Option<Point>,
    ) -> Option<NonGridBuilding> {
        self.non_grid_building_at_door_or_interior(point)
            .filter(|b| {
                b.use_kind != ParcelUse::PocketPark
                    && !pinned.is_some_and(|id| self.non_grid_building_overlaps_legacy(b, id))
            })
    }

    /// The facade is an edge constraint. A pair of individually walkable
    /// tiles can lie on opposite sides of a diagonal wall. Only the actual
    /// approach-to-threshold edge connects the street to this building.
    #[inline]
    pub fn town_passage(
        &self,
        from: Point,
        to: Point,
        level: i8,
        pinned: Option<Point>,
    ) -> TownPassage {
        use TownPassage::*;
        if !self.features().non_grid_towns || level < 0 {
            return Unclaimed;
        }
        let a = self.active_town_building_at(from, pinned);
        let b = self.active_town_building_at(to, pinned);
        if a.is_none() && b.is_none() {
            return Unclaimed;
        }
        if from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y)) != 1 {
            return Blocked;
        }
        match (a, b) {
            (Some(a), Some(b))
                if a.id == b.id && self.fitted_town_interior(a).allows_step(level, from, to) =>
            {
                Inside
            }
            (None, Some(b)) if level == 0 && from == b.approach_world && to == b.door_world => {
                Enter(b.id)
            }
            (Some(a), None) if level == 0 && from == a.door_world && to == a.approach_world => Exit,
            _ => Blocked,
        }
    }

    /// Reuse the same layout for a visitor, a resident, and room inspection.
    pub fn shared_town_interior(&self, id: u64) -> Option<Arc<NonGridInteriorFixtures>> {
        self.non_grid_building_by_id(id)
            .map(|b| self.fitted_town_interior(b))
    }

    fn fitted_town_interior(&self, building: NonGridBuilding) -> Arc<NonGridInteriorFixtures> {
        self.access_cache.fixtures.get_or_init(building.id, || {
            Arc::new(build_non_grid_interior_fixtures(building))
        })
    }

    /// Resolve a signed storey by coverage of that storey, not ground
    /// ownership. A gallery, an attached bedroom or a basement can extend
    /// over another parcel. Plans are shared by every actor in the chunk.
    pub fn storeys_at(
        &self,
        at: StoreyPosition,
        pinned: Option<Point>,
    ) -> Option<Arc<BuildingStoreys>> {
        let coord = at.point.chunk();
        let floors = self.access_cache.floors.get_or_init((coord, pinned), || {
            self.active_buildings_in_chunk(coord, pinned)
                .into_iter()
                .filter_map(|mut plan| {
                    if let Some(resolved) = plan.resolved_storeys.take() {
                        return Some(Arc::from(resolved));
                    }
                    (plan.storeys > 1).then(|| Arc::new(plan_building(&plan)))
                })
                .collect::<Vec<_>>()
                .into()
        });
        floors
            .iter()
            .find(|plan| {
                plan.floor(at.level)
                    .is_some_and(|f| f.cell(at.point).is_some())
            })
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;
    use std::collections::BTreeSet;

    #[test]
    fn rotated_facades_admit_only_their_threshold_and_do_not_grow_upper_doors() {
        for seed in [42, 573114, 99173] {
            let region = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
            let mut ids = rustc_hash::FxHashSet::default();
            let mut rowhouses = 0;
            for b in region.non_grid_towns().iter().flat_map(|t| &t.buildings) {
                assert!(
                    ids.insert(b.id),
                    "duplicate building {} at {:?}",
                    b.id,
                    b.door_world
                );
                let found = region.non_grid_building_by_id(b.id).unwrap();
                assert_eq!(
                    (found.door_world, found.settlement_id),
                    (b.door_world, b.settlement_id)
                );
                rowhouses += usize::from(b.typology == super::super::NonGridTypology::RowhouseBay);
            }
            eprintln!(
                "seed {seed}, {} unique building addresses with {rowhouses} rowhouses",
                ids.len()
            );
            let mut families = BTreeSet::new();
            let mut buildings = 0;
            let mut off_axis = 0;
            let mut stairs = 0;
            let mut seam = 0;
            for b in region
                .non_grid_towns()
                .iter()
                .flat_map(|t| &t.buildings)
                .filter(|b| b.use_kind != ParcelUse::PocketPark)
                .take(160)
            {
                let fx = region.shared_town_interior(b.id).unwrap();
                assert!(Arc::ptr_eq(
                    &fx,
                    &region.shared_town_interior(b.id).unwrap()
                ));
                assert_eq!(*fx, build_non_grid_interior_fixtures(*b));
                let step = |a, b, level| region.town_passage(a, b, level, None);
                assert_eq!(step(fx.approach, fx.door, 0), TownPassage::Enter(b.id));
                assert_eq!(step(fx.door, fx.approach, 0), TownPassage::Exit);
                assert_eq!(step(fx.door, fx.entry, 0), TownPassage::Inside);
                assert_eq!(step(fx.entry, fx.door, 1), TownPassage::Blocked);
                assert_eq!(step(fx.door, fx.approach, 1), TownPassage::Blocked);
                let owner = b.owner_chunk();
                let mut crosses = false;
                for &pt in fx.interior_tiles.iter().chain([&fx.door]) {
                    crosses |= pt.chunk() != owner;
                    for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                        let adj = Point::new(pt.x + dx, pt.y + dy);
                        if adj == fx.approach && pt == fx.door
                            || region.point_blocked_by_non_grid_building(adj, None)
                        {
                            continue;
                        }
                        if region.active_town_building_at(adj, None).is_none() {
                            off_axis += 1;
                            assert_eq!(step(pt, adj, 0), TownPassage::Blocked);
                            assert_eq!(step(adj, pt, 0), TownPassage::Blocked);
                        } else if adj != fx.door
                            && pt != fx.door
                            && fx.interior_tiles.contains(&adj)
                        {
                            let expected = if fx.allows_step(0, pt, adj) {
                                TownPassage::Inside
                            } else {
                                TownPassage::Blocked
                            };
                            assert_eq!(step(pt, adj, 0), expected);
                            assert_eq!(step(adj, pt, 0), expected);
                            assert_eq!(step(pt, adj, b.storeys as i8), TownPassage::Blocked);
                        }
                    }
                }
                buildings += 1;
                stairs += usize::from(b.storeys > 1);
                seam += usize::from(crosses);
                families.insert(fx.role as u8);
            }
            eprintln!(
                "seed {seed}, {buildings} buildings, {} roles, {stairs} multi-storey, {seam} straddle chunks, {off_axis} unsealed adjacent edges guarded",
                families.len()
            );
            assert!(families.len() >= 4 && stairs > 0 && seam > 0 && off_axis > 0);
        }
    }
}
