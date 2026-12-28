//! Market terms are advertised at a building address. Each actual lease
//! needs an unoccupied dwelling, complete with its floor and member slots.
//! The survey is derived from the world again on reload.
use super::{DwellingLot, HousingStock};
use crate::{Sandbox, WorldSource, urban_demographics::DwellingOffer};
use rustc_hash::{FxHashMap, FxHashSet};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Debug, Clone, Default)]
pub(crate) struct UnitIndex {
    buildings: FxHashMap<Point, Vec<DwellingLot>>,
}

impl UnitIndex {
    pub(crate) fn register(&mut self, lot: &DwellingLot) {
        let units = self.buildings.entry(lot.building).or_default();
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

impl Sandbox {
    pub(crate) fn survey_units_at(&self, building: Point) -> Vec<DwellingLot> {
        if !building.in_bounds() {
            return Vec::new();
        }
        let mut stock = HousingStock::default();
        let district = self.district_anchor_at(building);
        if let Some((_, fx)) = self.resolve_non_grid_at(building) {
            if fx.door == building {
                stock.survey_town(district, &fx);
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

    pub(crate) fn units_at(&mut self, building: Point) -> &[DwellingLot] {
        if !self.routines.unit_index.buildings.contains_key(&building) {
            let units = self.survey_units_at(building);
            self.routines.unit_index.buildings.insert(building, units);
        }
        &self.routines.unit_index.buildings[&building]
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
            for unit in self.units_at(offer.building) {
                if !unit.fits(1)
                    || occupied
                        .is_some_and(|homes| homes.iter().any(|&home| unit.floor.contains(home)))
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

    /// Currently available, signed addresses and their actual rent terms.
    pub fn vacant_homes(&mut self) -> Vec<(StoreyPosition, DwellingOffer)> {
        self.listings(&[])
            .into_iter()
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
        self.home_floor(building, home);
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
