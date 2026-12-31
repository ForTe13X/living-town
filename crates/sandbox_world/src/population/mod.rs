//! Survey, settle and employ in separate passes. The survey only reads
//! generated addresses. Settlement only fills vacant units. Opening a
//! district never reissues a starter inventory to existing residents.
mod employment;
mod facilities;
mod households;
mod offers;
mod recruitment;
mod survey;
#[cfg(test)]
mod tests;

use crate::{
    Sandbox, WorldSource, housing::DwellingLot, pseudo_survey, town_business::Establishment,
};
use rustc_hash::FxHashSet;
use std::sync::Arc;
use worldgen::{
    Point,
    region::SettlementKind,
    regional::{EconomicBase, NonGridInteriorFixtures, SettlementSurveyDensityBudget},
};

// Keep a small choice of homes available for subsequent moves.
const VACANCY_BUFFER: usize = 64;

#[derive(Default)]
struct District {
    urban: bool,
    budget: Option<SettlementSurveyDensityBudget>,
    priors: Option<pseudo_survey::SettlementSurveyPriors>,
    settlements: Vec<(Point, i32, SettlementKind, EconomicBase)>,
    dwellings: Vec<DwellingLot>,
    employers: Vec<Establishment>,
    seen: FxHashSet<Point>,
    workplaces: Vec<Point>,
    schools: Vec<Point>,
    parks: Vec<Point>,
    third_places: Vec<Point>,
    clinics: Vec<Point>,
    groceries: Vec<Point>,
    warehouses: Vec<Point>,
    bathrooms: Vec<Point>,
    interiors: Vec<Arc<NonGridInteriorFixtures>>,
    interests: rustc_hash::FxHashMap<worldgen::storeys::StoreyPosition, Establishment>,
    grid: Vec<Point>,
    food_counters: Vec<Point>,
}

impl Sandbox {
    /// Fill retained homes up to a minimum population, allowing the last
    /// household to move in together. Repeating a met target is a no-op.
    pub fn populate_regional_living_world(&mut self, target_agents: usize) {
        let target_agents = target_agents.min(crate::agents::MAX_SIM_AGENTS);
        self.ensure_player_agent();
        let present = self.total_saved_agent_count();
        if present >= target_agents {
            return;
        }
        // Distant residents may still be encoded in deferred binary
        // chunks. They already occupy housing and count toward the goal.
        let target_active = self.agents.len() + (target_agents - present);
        let first = self.households.households.len();
        let (mut district, habitat) = rayon::join(
            || District::survey(self, target_agents),
            || (first == 0).then(|| self.survey_wildlife(self.player)),
        );
        district.move_in(self, target_active);
        let indexed = district.open_facilities(self);
        district.employ(self, first, indexed);
        self.seed_economy_baseline(25_000);
        self.spawn_household_commute_vehicles(first);
        if let Some(survey) = habitat {
            self.settle_wildlife(survey);
        }
        if matches!(self.worldgen(), WorldSource::Region(_)) {
            self.ensure_farcamp_wave();
        }
        self.survey_priors = district.priors;
        self.survey_quota_verification = self.verify_survey_demographic_quotas();
    }
}
