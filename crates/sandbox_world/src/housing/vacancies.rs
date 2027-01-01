//! Market terms are advertised at a building address. Each actual lease
//! needs an unoccupied dwelling, complete with its floor and member slots.
//! The survey is derived from the world again on reload.
use super::{DwellingLot, HousingStock};
use crate::{Sandbox, WorldSource, urban_demographics::DwellingOffer};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::OnceLock;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Debug, Clone, Default)]
pub(crate) struct UnitIndex {
    buildings: FxHashMap<Point, OnceLock<Vec<DwellingLot>>>,
}

impl UnitIndex {
    /// Register saved addresses without generating towns or waking
    /// residents in deferred blocks. A read-only prompt can be the first
    /// request for an apartment, before anyone has run a daily routine.
    pub(crate) fn reserve(&mut self, buildings: impl Iterator<Item = Point>) {
        for building in buildings {
            self.buildings.entry(building).or_default();
        }
    }

    pub(crate) fn register(&mut self, lot: &DwellingLot) {
        let cell = self
            .buildings
            .entry(lot.building)
            .or_insert_with(|| OnceLock::from(Vec::new()));
        // A reserved, unsurveyed address needs the full survey, even if
        // an expansion only found a subset of its unoccupied floors.
        let Some(units) = cell.get_mut() else {
            return;
        };
        if !units.iter().any(|u| u.home == lot.home) {
            units.push(lot.clone());
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Listing {
    pub offer: DwellingOffer,
    pub unit: DwellingLot,
}

/// Snapshot both ends of a move before changing any address or pantry.
/// Busy units stay in the pool so a move into a different flat won't
/// withdraw the entire building's offer.
pub(crate) struct HousingMarket {
    pub pool: Vec<Listing>,
    pub in_use: FxHashSet<StoreyPosition>,
}

impl Sandbox {
    /// Keep sleeping space and assigned standing places free even during a shift away.
    pub(crate) fn claimed_home_space(&self, building: Point, at: StoreyPosition) -> bool {
        self.households()
            .iter()
            .filter(|h| h.building == building)
            .any(|h| {
                h.member_slots.contains(&at)
                    || self.leased_home(building, h.home).is_some_and(|lease| {
                        (0..h.size())
                            .filter_map(|i| lease.rest_for(i))
                            .any(|p| p == at || lease.extension(p) == Some(at))
                    })
            })
    }

    /// Only the edited floor plan and its routines depend on this placement.
    pub(crate) fn refresh_home_floor(&mut self, building: Point, at: StoreyPosition) {
        if let Some(entry) = self.routines.unit_index.buildings.get_mut(&building) {
            entry.take();
        }
        self.routines
            .home_leases
            .retain(|_, lease| !lease.contains(at));
        self.routines
            .circuits
            .retain(|_, plan| plan.home_building != building);
    }

    pub(crate) fn survey_units_at(&self, building: Point) -> Vec<DwellingLot> {
        if !building.in_bounds() {
            return Vec::new();
        }
        let mut stock = HousingStock::default();
        let district = self.district_anchor_at(building);
        if let Some((lot, fx)) = self.resolve_non_grid_at(building) {
            if fx.door == building {
                stock.survey_town(district, &lot, &fx);
            }
        } else if let Some(plan) = self
            .buildings_in_chunk(building.chunk())
            .into_iter()
            .find(|p| p.id == building)
        {
            match self.worldgen() {
                WorldSource::Expedition(_) => stock.survey_outpost(self, district, &plan),
                WorldSource::Region(_) => stock.survey_grid(self, district, &plan),
            }
        }
        stock.units
    }

    fn indexed_units(&self, building: Point) -> Option<&[DwellingLot]> {
        let cell = self.routines.unit_index.buildings.get(&building)?;
        Some(cell.get_or_init(|| self.survey_units_at(building)))
    }

    pub(crate) fn leased_home(
        &self,
        building: Point,
        home: StoreyPosition,
    ) -> Option<&super::HomeLease> {
        self.routines.home_leases.get(&home).or_else(|| {
            self.indexed_units(building)?
                .iter()
                .find(|u| u.lease.contains(home))
                .map(|u| &u.lease)
        })
    }

    fn index_units(&mut self, building: Point) {
        self.routines
            .unit_index
            .buildings
            .entry(building)
            .or_default();
    }

    pub(crate) fn units_at(&mut self, building: Point) -> &[DwellingLot] {
        self.index_units(building);
        self.indexed_units(building).expect("reserved building")
    }

    pub(crate) fn listings(&mut self, candidates: &[DwellingOffer]) -> Vec<Listing> {
        let mut occupied: FxHashMap<Point, Vec<StoreyPosition>> = FxHashMap::default();
        let mut pantries = FxHashSet::default();
        for hh in &self.households.households {
            occupied.entry(hh.building).or_default().push(hh.home);
            pantries.insert(hh.home.point);
        }
        let offers = if candidates.is_empty() {
            self.economy.labor_market.vacant_dwellings.clone()
        } else {
            candidates.to_vec()
        };
        let mut listings = Vec::new();
        for offer in offers {
            let occupied = occupied.get(&offer.building);
            self.index_units(offer.building);
            for unit in self.indexed_units(offer.building).expect("reserved offer") {
                if !unit.fits(1)
                    || unit.has_local_household(self)
                    || occupied
                        .is_some_and(|homes| homes.iter().any(|&home| unit.lease.contains(home)))
                    || !pantries.insert(unit.home.point)
                {
                    continue;
                }
                listings.push(Listing {
                    offer: DwellingOffer {
                        bedrooms: unit.beds,
                        ..offer
                    },
                    unit: unit.clone(),
                });
            }
        }
        listings
    }

    // Leases cover walkable rooms, sometimes on several storeys. Include
    // the working side of a fitting as well as its user's position. A
    // person passing through, or still on their way home, can reroute.
    fn occupied_places(&self) -> FxHashSet<StoreyPosition> {
        let mut places = FxHashSet::default();
        let now = self.inhabitant_tick();
        for (&id, state) in &self.routines.agents {
            if !self.agents.is_alive(id) {
                continue;
            }
            if state.active_atomic.is_some() || state.active_procedure.is_some() {
                places.insert(self.agent_position(id));
            }
            if let Some(ad) = state
                .claimed_affordance
                .and_then(|k| self.ai_affordances().get(k))
                && ad.held_at(id, now)
            {
                places.insert(ad.destination());
            }
        }
        for bed in self
            .actor_custody
            .beds
            .values()
            .copied()
            .chain(self.player_bed_rest())
        {
            places.insert(bed.head);
            places.insert(StoreyPosition {
                level: bed.head.level,
                point: bed.approach,
            });
        }
        for use_ in self
            .actor_custody
            .home_activities
            .values()
            .copied()
            .chain(self.player_home_activity())
        {
            places.insert(use_.position);
            places.insert(StoreyPosition {
                level: use_.position.level,
                point: use_.approach,
            });
        }
        places
    }

    pub(crate) fn housing_market(&mut self, candidates: &[DwellingOffer]) -> HousingMarket {
        let pool = self.listings(candidates);
        let mut in_use = FxHashSet::default();
        if !pool.is_empty() {
            let places = self.occupied_places();
            let busy = |lease: &super::HomeLease| lease.positions().any(|p| places.contains(&p));
            for h in &self.households.households {
                if self.leased_home(h.building, h.home).map_or_else(
                    || {
                        places.contains(&h.home)
                            || h.member_slots.iter().any(|p| places.contains(p))
                    },
                    busy,
                ) {
                    in_use.insert(h.home);
                }
            }
            for l in &pool {
                if busy(&l.unit.lease) {
                    in_use.insert(l.unit.home);
                }
            }
        }
        HousingMarket { pool, in_use }
    }

    /// Currently available, signed addresses and their actual rent terms.
    pub fn vacant_homes(&mut self) -> Vec<(StoreyPosition, DwellingOffer)> {
        let market = self.housing_market(&[]);
        market
            .pool
            .into_iter()
            .filter(|l| !market.in_use.contains(&l.unit.home))
            .map(|l| (l.unit.home, l.offer))
            .collect()
    }

    pub(crate) fn rebind_household(&mut self, index: usize) {
        let h = &self.households.households[index];
        let building = h.building;
        let home = h.home;
        let arrivals: Vec<_> = h
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| (m.agent, h.slot_for_member(i).point))
            .collect();
        self.home_lease(building, home);
        self.publish_home(building);
        let fridge = arrivals
            .first()
            .is_some_and(|&(id, _)| self.has_home_fridge(id));
        if !fridge {
            for lot in &mut self.economy.spoilage.batches {
                if lot.site == home.point {
                    lot.refrigerated = false;
                }
            }
        }
        self.economy.waste.register_bin(home, building, 24);
        for (id, slot) in arrivals {
            self.routines.circuits.remove(&id);
            self.routines.journeys.remove(&id);
            if let Some(state) = self.routines.agents.get_mut(&id) {
                if let Some(chain) = state.chain.as_mut() {
                    chain.home = slot;
                }
                state.committed_restroom = None;
                state.best_restroom_progress = None;
                state.restroom_blocked_ticks = 0;
                state.goal_hold_until = 0;
                if state.active_atomic.is_none() {
                    state.active_venue_target = None;
                }
            }
        }
    }
}
