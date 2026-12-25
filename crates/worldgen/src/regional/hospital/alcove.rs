mod fit;
mod waiting;
use crate::{
    BuildingKind, Point, PropSlot, furnishing::SupplyFamily, regional::RegionalWorld,
    storeys::StoreyPosition,
};
pub use waiting::ClinicalWaiting;

/// One work counter and its dedicated medical store on a signed hospital floor.
/// Fixture coordinates and faces are the slots registered on that floor.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ClinicalAlcove {
    pub level: i8,
    pub public_door: Point,
    pub store_door: Point,
    /// In order along the two legs. Slot 2 is their shared bend.
    pub counters: [PropSlot; 5],
    pub chair: PropSlot,
    pub shelves: [PropSlot; 4],
    pub work_cart: PropSlot,
    pub store_cart: PropSlot,
    pub iv_stand: PropSlot,
    pub work_cells: Vec<Point>,
    pub store_cells: Vec<Point>,
    /// Hall-side table with a noticeboard on the wall behind it.
    pub notice_table: Option<PropSlot>,
    /// Separate writing desk in a wider hall-side work area.
    pub desk_computer: Option<PropSlot>,
    pub waiting: Option<ClinicalWaiting>,
    /// Public doorway planting, separate from the seating area.
    pub hall_plant: Option<PropSlot>,
}

impl RegionalWorld {
    pub fn clinical_alcoves(&self, building: Point) -> &[ClinicalAlcove] {
        self.clinical_alcoves
            .get(&building)
            .map_or(&[], Vec::as_slice)
    }

    pub(in crate::regional) fn fit_clinical_alcoves(&mut self) {
        let plans = self
            .medical_campuses
            .iter_mut()
            .map(|c| c.building_mut())
            .chain(self.tracts.fitted_plans_mut())
            .chain(self.urban.fitted_plans_mut());
        for plan in plans.filter(|p| p.kind == BuildingKind::Hospital && !p.is_outpatient_clinic())
        {
            let Some(storeys) = plan.resolved_storeys.as_deref_mut() else {
                continue;
            };
            let mut alcoves = Vec::new();
            for floor in storeys
                .floors
                .iter_mut()
                .filter(|floor| (1..=2).contains(&floor.level))
            {
                if let Some(a) = fit::into_nursing_bay(self.seed, plan.id, floor) {
                    for &point in &a.store_cells {
                        self.clinical_reserves.insert(
                            StoreyPosition {
                                level: a.level,
                                point,
                            },
                            SupplyFamily::Medical,
                        );
                    }
                    alcoves.push(a);
                }
            }
            if !alcoves.is_empty() {
                waiting::fit_property(self.seed, plan.id, storeys, &mut alcoves);
                self.clinical_alcoves.insert(plan.id, alcoves);
            }
        }
    }
}
