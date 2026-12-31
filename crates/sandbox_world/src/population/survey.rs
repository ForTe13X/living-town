//! Gather occupied addresses without mutating the living world. A proposal
//! in a demand forecast does not have a door, register or payroll.
use super::District;
use crate::{
    Sandbox, WorldSource,
    economy::FacilityRole as F,
    housing::HousingStock,
    pseudo_survey,
    town_business::{Establishment, TownTrades},
};
use rayon::prelude::*;
use worldgen::{
    BuildingKind, BuildingPlan, Point,
    config::{CivicArchetypeKind as Civic, R2VenueKind as R2},
    regional::{RegionalWorld, ThirdPlaceKind, VenueCategory},
};

fn distance2(a: Point, b: Point) -> i64 {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    dx * dx + dy * dy
}
impl District {
    pub(super) fn survey(world: &Sandbox, target_agents: usize) -> Self {
        let mut d = Self::default();
        let focus = world.player();
        let mut homes = HousingStock::default();
        let base = (target_agents.saturating_mul(2) / 3 + 96).max(320);
        match world.worldgen() {
            WorldSource::Region(r) => {
                let pinned = world.pinned_legacy_building();
                let desired = d.forecast(r, focus, target_agents, base);
                d.landmarks(r, pinned);
                if r.features().non_grid_towns {
                    d.towns(r, focus, pinned, &mut homes, desired);
                }
                if homes.units.len() < desired {
                    r.visit_neighborhood_buildings(focus, pinned, |anchor, plan| {
                        homes.survey_grid(world, anchor, plan);
                        d.grid_site(world, plan);
                        homes.units.len() < desired
                    });
                }
            }
            WorldSource::Expedition(outpost) => {
                // Outposts have one dwelling per sector at most. Count the
                // actual household draw, excluding units leased earlier, and
                // stop at the same vacancy reserve used for relocations.
                let occupied: rustc_hash::FxHashSet<_> = world
                    .households()
                    .iter()
                    .map(|family| family.building)
                    .collect();
                let mut needed = target_agents.saturating_sub(world.total_saved_agent_count());
                let mut vacancies = 0;
                for b in outpost.nearby_outposts(focus) {
                    let index = homes.units.len();
                    homes.survey_outpost(world, focus, &b);
                    d.grid_site(world, &b);
                    if !occupied.contains(&b.id)
                        && let Some(n) = homes
                            .units
                            .get(index)
                            .and_then(|lot| lot.planned_population(world.seed()))
                    {
                        if needed == 0 {
                            vacancies += 1;
                            if vacancies == super::VACANCY_BUFFER {
                                break;
                            }
                        } else {
                            needed = needed.saturating_sub(n);
                        }
                    }
                }
                if d.workplaces.is_empty() {
                    d.employer(outpost.first_outpost(), F::Factory, false);
                }
                if d.groceries.is_empty() {
                    d.employer(outpost.supply(), F::Grocery, false);
                }
            }
        }
        d.dwellings = homes.units;
        d
    }

    fn forecast(&mut self, r: &RegionalWorld, focus: Point, target: usize, base: usize) -> usize {
        self.urban = r.features().urban_planning_v1;
        let settlements = r.atlas().settlements();
        if self.urban {
            for s in settlements {
                let base = r
                    .settlement_profile(s.id)
                    .map_or(worldgen::regional::EconomicBase::AgriculturalMarket, |p| {
                        p.economic_base
                    });
                self.settlements
                    .push((s.center, s.radius.max(120), s.kind, base));
            }
        }
        let Some((index, _)) = settlements
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| (distance2(focus, s.center), s.id))
        else {
            return base;
        };
        self.budget = r.settlement_survey_density_budget(index, target);
        self.priors = pseudo_survey::settlement_survey_priors(r, index);
        let Some(budget) = self.budget else {
            return base;
        };
        let Some(priors) = self.priors.as_ref() else {
            return budget.desired_dwellings;
        };
        let by_size = ((target as f64
            / f64::from(priors.survey_mean_household_size.clamp(1.85, 3.4)))
        .ceil() as usize)
            .saturating_add(96);
        ((budget.desired_dwellings + by_size) / 2)
            .clamp(base.saturating_sub(48).max(256), base.saturating_add(128))
            .max(320)
    }

    fn employer(&mut self, site: Point, role: F, public: bool) {
        let base = self.budget.map_or(1.0, |b| b.retail_stock_scale);
        let stock_scale = TownTrades::retail_scale(base, self.priors.as_ref());
        self.add_employer(Establishment {
            site,
            role,
            public,
            stock_scale,
        });
    }

    fn add_employer(&mut self, plan: Establishment) {
        let Establishment { site, role, .. } = plan;
        if !self.seen.insert(site) {
            return;
        }
        self.workplaces.push(site);
        self.employers.push(plan);
        match role {
            F::Grocery => self.groceries.push(site),
            F::Clinic => self.clinics.push(site),
            F::School => self.schools.push(site),
            F::Warehouse => self.warehouses.push(site),
            _ => {}
        }
    }

    fn landmarks(&mut self, r: &RegionalWorld, pinned: Option<Point>) {
        let retained = |id| !r.is_legacy_building_suppressed(id, pinned);
        for f in r.livestock_farms().iter().filter(|f| retained(f.id)) {
            self.employer(
                f.id,
                if (f.id.x.wrapping_add(f.id.y)).rem_euclid(2) == 0 {
                    F::Farm
                } else {
                    F::Dairy
                },
                false,
            );
        }
        for e in r.employment_estates().iter().filter(|e| retained(e.id)) {
            self.employer(e.id, F::Warehouse, false);
        }
        for p in r.third_places().iter().filter(|p| retained(p.id)) {
            self.third_places.push(p.id);
            match p.kind {
                ThirdPlaceKind::Cafe => self.employer(p.id, F::Cafe, true),
                ThirdPlaceKind::TavernPub => self.employer(p.id, F::Entertainment, true),
                ThirdPlaceKind::CivicPlaza => {
                    self.parks.push(p.id);
                    self.bathrooms.push(p.plan.id);
                }
            }
        }
        for v in r.venues_v2().iter().filter(|v| retained(v.id)) {
            let role = match v.category {
                VenueCategory::Civic(Civic::School) => F::School,
                VenueCategory::Civic(Civic::Substation) => F::UtilityPlant,
                VenueCategory::Civic(Civic::FireStation) => F::SanitationDepot,
                VenueCategory::Civic(Civic::Church) => F::CivicBankPost,
                VenueCategory::Civic(Civic::Supermarket) => F::Grocery,
                VenueCategory::R2(R2::Restaurant) => F::Diner,
                VenueCategory::R2(
                    R2::Gym | R2::SportsCourt | R2::KaraokeLounge | R2::PartyHall,
                ) => F::Entertainment,
                _ => {
                    self.bathrooms.push(v.id);
                    continue;
                }
            };
            if matches!(role, F::Diner | F::Entertainment) {
                self.third_places.push(v.id);
            }
            self.employer(v.id, role, true);
        }
    }

    fn grid_site(&mut self, world: &Sandbox, b: &BuildingPlan) {
        if self.grid.len() < 256 {
            self.grid.push(b.id);
        }
        let site = b.id;
        let hash = |scale| (site.x.wrapping_mul(scale) ^ site.y).unsigned_abs();
        if b.standalone_washroom() {
            if !self.bathrooms.contains(&site) {
                self.bathrooms.push(site);
            }
            return;
        }
        if let Some(shop) = world.shop_program(b) {
            self.add_employer(shop.business(world));
            if shop.checkout.is_some() && self.grid.last() != Some(&site) {
                self.grid.push(site);
            }
            if shop.food.is_some() {
                self.food_counters.push(site);
                self.third_places.push(site);
            }
            return;
        }
        let role = match b.kind {
            BuildingKind::Shop
                if world.generation_version()
                    >= worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION
                    && b.room_tiles
                        .iter()
                        .any(|&(_, room)| room == worldgen::RoomKind::Workshop) =>
            {
                TownTrades::industry(u64::from(hash(31)))
            }
            BuildingKind::Workshop => TownTrades::industry(u64::from(hash(31))),
            BuildingKind::Civic => match hash(17) % 4 {
                0 => F::Library,
                1 => F::CivicBankPost,
                2 => F::School,
                _ => F::PublicRestroom,
            },
            BuildingKind::Hospital => F::Clinic,
            BuildingKind::Hotel => F::Hotel,
            BuildingKind::Shop => TownTrades::default().retailer(u64::from(hash(29))),
            _ => return,
        };
        self.employer(site, role, true);
    }

    fn towns(
        &mut self,
        r: &RegionalWorld,
        focus: Point,
        pinned: Option<Point>,
        homes: &mut HousingStock,
        desired: usize,
    ) {
        use worldgen::NonGridBuildingRole as Role;
        let mut towns: Vec<_> = r.non_grid_towns().iter().collect();
        towns.sort_unstable_by_key(|t| (distance2(focus, t.center), t.settlement_id));
        const WALK_IN_PLANS: usize = 512;
        for town in towns {
            let trades = TownTrades::for_settlement(r, town.settlement_id);
            let mut buildings: Vec<_> = town.buildings.iter().collect();
            buildings.sort_unstable_by_key(|b| (distance2(focus, b.door_world), b.id));
            if let Some(id) = pinned {
                buildings.retain(|b| !r.non_grid_building_overlaps_legacy(b, id));
            }

            // Fitting the nearest plans dominates the initial survey. Cook
            // them independently, then commit in distance and address order.
            // Worker timing cannot affect leases, jobs, or registry ids.
            let mut remaining = buildings.as_slice();
            while !remaining.is_empty() {
                if homes.units.len() >= desired
                    && self.interiors.len() >= WALK_IN_PLANS
                    && !self.groceries.is_empty()
                {
                    return;
                }
                // Every still-open walk-in slot must be filled. Give all of
                // that work to the pool at once so large sites can overlap
                // the rest of the district. Probe small batches beyond it.
                let take = remaining
                    .len()
                    .min(WALK_IN_PLANS.saturating_sub(self.interiors.len()).max(32));
                let (batch, tail) = remaining.split_at(take);
                remaining = tail;
                let open = self.interiors.len() < WALK_IN_PLANS;
                // Survey homes on every opened block, including the far side
                // of the district when central towers already meet the quota.
                let need_homes = homes.units.len() < desired || open;
                let plans: Vec<_> = batch
                    .par_iter()
                    .map(|&&b| {
                        let domestic = need_homes
                            && matches!(
                                b.role().use_on_floor((b.storeys as i8 - 1).max(0)),
                                Role::ResidentialHouse | Role::ApartmentBlock
                            );
                        let required = b.use_kind != worldgen::regional::ParcelUse::PocketPark
                            && (open || domestic);
                        (
                            b,
                            domestic,
                            if required {
                                r.shared_town_interior(b.id)
                            } else {
                                None
                            },
                        )
                    })
                    .collect();
                for (b, domestic, fitted) in plans {
                    if homes.units.len() >= desired
                        && self.interiors.len() >= WALK_IN_PLANS
                        && !self.groceries.is_empty()
                    {
                        return;
                    }
                    let site = b.door_world;
                    if b.use_kind == worldgen::regional::ParcelUse::PocketPark {
                        self.parks.push(site);
                        continue;
                    }
                    let role = b.role();
                    if let Some(fx) = fitted {
                        if domestic
                            && (homes.units.len() < desired || self.interiors.len() < WALK_IN_PLANS)
                        {
                            homes.survey_town(town.center, &b, &fx);
                        }
                        if self.interiors.len() < WALK_IN_PLANS {
                            self.interiors.push(fx);
                        }
                    }
                    if let Some(plan) = trades.plan(site, role, b.id) {
                        if matches!(
                            role,
                            Role::HotelLodging
                                | Role::DinerCafe
                                | Role::CinemaEntertainment
                                | Role::BarLounge
                                | Role::CivicHall
                        ) {
                            self.third_places.push(site);
                        }
                        self.add_employer(plan);
                    }
                }
            }
        }
    }
}
