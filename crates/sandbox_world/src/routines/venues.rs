//! Ordered destinations used by routine planning. Preserve tie order on
//! reload, including venues with multiple uses, such as a tavern with food.
use crate::economy::FacilityRole;
use serde::{Deserialize, Serialize};
use worldgen::Point;

#[derive(Clone, Debug, Default, Serialize, Deserialize, Eq, PartialEq)]
pub struct VenueDirectory {
    pub diners: Vec<Point>,
    pub entertainment_venues: Vec<Point>,
    pub public_restrooms: Vec<Point>,
    pub clinics: Vec<Point>,
    pub clothing_shops: Vec<Point>,
    pub laundromats: Vec<Point>,
    pub schools: Vec<Point>,
    pub libraries: Vec<Point>,
    pub civic_bank_posts: Vec<Point>,
    pub utility_plants: Vec<Point>,
    pub sanitation_depots: Vec<Point>,
}

impl VenueDirectory {
    pub(crate) fn publish(&mut self, site: Point, role: FacilityRole) {
        use FacilityRole as F;
        let list = match role {
            F::Diner | F::Cafe => &mut self.diners,
            F::Entertainment => &mut self.entertainment_venues,
            F::Clinic => &mut self.clinics,
            F::ClothingShop => &mut self.clothing_shops,
            F::Laundromat => &mut self.laundromats,
            F::School => &mut self.schools,
            F::Library => &mut self.libraries,
            F::CivicBankPost => &mut self.civic_bank_posts,
            F::UtilityPlant => &mut self.utility_plants,
            F::SanitationDepot => &mut self.sanitation_depots,
            _ => return,
        };
        if !list.contains(&site) {
            list.push(site);
        }
    }

    pub(crate) fn valid(&self) -> bool {
        [
            &self.diners,
            &self.entertainment_venues,
            &self.public_restrooms,
            &self.clinics,
            &self.clothing_shops,
            &self.laundromats,
            &self.schools,
            &self.libraries,
            &self.civic_bank_posts,
            &self.utility_plants,
            &self.sanitation_depots,
        ]
        .into_iter()
        .all(|sites| {
            let mut seen = rustc_hash::FxHashSet::default();
            sites.iter().all(|p| p.in_bounds() && seen.insert(*p))
        })
    }
}
