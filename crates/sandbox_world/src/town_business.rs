//! One trade per address. Both the census and ordinary exploration use the
//! host settlement's survey and the building's permanent identity. Neither
//! the visitor's starting point nor the order of streaming chooses the trade.

mod bins;
pub use bins::WorkshopCapacity;
mod grid;
pub use grid::{SalesDesk, ShopProgram};
mod service;
mod shelves;
#[cfg(test)]
mod tests;
pub(crate) use service::TownService;
pub use shelves::{ShelfLine, TownShelf, TownStock};

use crate::{Sandbox, WorldSource, economy::FacilityRole};
use worldgen::{
    NonGridBuildingRole as Role, Point,
    regional::{NonGridInteriorFixtures, RegionalWorld},
};

#[derive(Clone, Copy)]
pub(crate) struct Establishment {
    pub site: Point,
    pub role: FacilityRole,
    pub public: bool,
    pub stock_scale: f32,
}

pub(crate) struct TownTrades {
    stock_scale: f32,
    grocery_pct: u64,
}

impl Default for TownTrades {
    fn default() -> Self {
        Self {
            grocery_pct: 60,
            stock_scale: 1.0,
        }
    }
}
impl TownTrades {
    pub(crate) fn industry(id: u64) -> FacilityRole {
        use FacilityRole as F;
        match id % 8 {
            0 => F::Mill,
            1 => F::Bakery,
            2 => F::Dairy,
            3 => F::SoapPaperWorks,
            4 => F::TextileApparelWorks,
            5 => F::UtilityPlant,
            6 => F::SanitationDepot,
            _ => F::Factory,
        }
    }

    pub(crate) fn retailer(&self, id: u64) -> FacilityRole {
        let bucket = id % 100;
        if bucket < self.grocery_pct {
            FacilityRole::Grocery
        } else if bucket < (self.grocery_pct + 20).min(90) {
            FacilityRole::ClothingShop
        } else {
            FacilityRole::Laundromat
        }
    }

    pub(crate) fn retail_scale(
        base: f32,
        priors: Option<&crate::pseudo_survey::SettlementSurveyPriors>,
    ) -> f32 {
        let prior = priors.map_or(1.0, |p| {
            (0.90 + (p.retail_demand_share_01 as f32) * 0.35).clamp(0.90, 1.15)
        });
        ((base + prior) * 0.5).clamp(0.85, 1.25)
    }

    pub(crate) fn for_settlement(region: &RegionalWorld, id: u32) -> Self {
        let Some((i, hint)) = region
            .atlas()
            .settlements()
            .iter()
            .position(|s| s.id == id)
            .and_then(|i| region.settlement_survey_prior_hint(i).map(|hint| (i, hint)))
        else {
            return Self::default();
        };
        let priors = crate::pseudo_survey::settlement_survey_priors(region, i);
        Self {
            grocery_pct: (hint.grocery_store_share() * 100.0).round() as u64,
            stock_scale: Self::retail_scale(hint.retail_stock_scale(), priors.as_ref()),
        }
    }

    pub(crate) fn plan(&self, site: Point, role: Role, id: u64) -> Option<Establishment> {
        Some(Establishment {
            site,
            role: self.tenant(role, id)?,
            public: !matches!(role, Role::WorkshopIndustrial | Role::WarehouseDepot),
            stock_scale: self.stock_scale,
        })
    }

    pub(crate) fn tenant(&self, role: Role, id: u64) -> Option<FacilityRole> {
        use FacilityRole as F;
        Some(match role {
            Role::ResidentialHouse | Role::ApartmentBlock => return None,
            Role::GroceryShop => self.retailer(id),
            Role::DinerCafe => {
                if id & 1 == 0 {
                    F::Diner
                } else {
                    F::Cafe
                }
            }
            Role::BarLounge | Role::CinemaEntertainment => F::Entertainment,
            Role::WorkshopIndustrial => Self::industry(id),
            Role::WarehouseDepot => F::Warehouse,
            Role::CivicHall => match id % 4 {
                0 => F::School,
                1 => F::Library,
                _ => F::CivicBankPost,
            },
            Role::HotelLodging => F::Hotel,
            Role::ClinicApothecary => F::Clinic,
        })
    }
}

impl Sandbox {
    /// Querying an unvisited building never creates accounts, stock or jobs.
    pub fn town_tenant(&self, site: &NonGridInteriorFixtures) -> Option<FacilityRole> {
        if matches!(site.role, Role::ResidentialHouse | Role::ApartmentBlock) {
            return None;
        }
        if site.role == Role::HotelLodging {
            return Some(FacilityRole::Hotel);
        }
        if let Some(role) = self
            .economy
            .production
            .role_of(site.door)
            .or_else(|| self.routines.facility_roles.get(&site.door).copied())
        {
            return Some(role);
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        TownTrades::for_settlement(region, site.settlement_id).tenant(site.role, site.building_id)
    }

    pub(crate) fn open_town_business(&mut self, site: &NonGridInteriorFixtures) {
        let WorldSource::Region(region) = self.worldgen() else {
            return;
        };
        if let Some(plan) = TownTrades::for_settlement(region, site.settlement_id).plan(
            site.door,
            site.role,
            site.building_id,
        ) {
            self.open_establishment(plan, None);
        }
    }
}
