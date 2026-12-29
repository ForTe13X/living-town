//! Clocking in at an installed post. A casual worker has no permanent
//! assignment. The installed machine, premises, worker and lease must
//! still agree on the last tick before payroll can settle.
use super::*;
use crate::town_business::TownService;
use worldgen::{NonGridBuildingRole as Use, regional::town_interior::TownDepartment as Dept};

impl Shift {
    pub(in crate::routines) fn label(self) -> &'static str {
        match self.role {
            FacilityRole::Mill => "Mill feed · 1 h",
            FacilityRole::Bakery => "Bake bread · 1 h",
            FacilityRole::Dairy => "Process milk · 1 h",
            FacilityRole::Factory => "Turn sleeves · 1 h",
            FacilityRole::SoapPaperWorks => "Mix soap · 1 h",
            FacilityRole::TextileApparelWorks => "Weave cloth · 1 h",
            FacilityRole::Warehouse => "Dispatch freight · 1 h",
            FacilityRole::UtilityPlant => "Repair district service · 1 h",
            FacilityRole::SanitationDepot => "Clean and restock · 1 h",
            _ => "Work shift · 1 h",
        }
    }
}

/// Public view of a live, claimed job, shared by the HUD, animation and
/// machine drives. Milliseconds of scene time never advance a work order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkSession {
    pub worker: AgentId,
    pub site: Point,
    pub post: StoreyPosition,
    pub role: FacilityRole,
    pub wage_cents: i64,
    pub remaining_ticks: u16,
    pub total_ticks: u16,
}

impl Sandbox {
    pub fn agent_work_session(&self, worker: AgentId) -> Option<WorkSession> {
        let state = self.agent_routine(worker)?;
        let shift = state.active_shift?;
        let session = self.agent_fixture_use(worker)?;
        let post = shift.post?;
        if session.activity != AtomicKind::WorkShift
            || session.site != shift.site
            || session.at != post.fixture
            || session.service != post.kind
            || shift.standing != self.agent_position(worker)
        {
            return None;
        }
        Some(WorkSession {
            worker,
            site: shift.site,
            post: post.fixture,
            role: shift.role,
            wage_cents: shift
                .wage
                .map(|w| w.cents)
                .unwrap_or_else(|| self.hourly_rate_cents(shift.employer, shift.role)),
            remaining_ticks: session.remaining_ticks,
            total_ticks: session.total_ticks,
        })
    }

    pub fn work_session_at(&self, site: Point, post: StoreyPosition) -> Option<WorkSession> {
        self.ai_affordances()
            .at_position(post)
            .filter(|ad| ad.building == site)
            .flat_map(|ad| &ad.claimed_by)
            .filter_map(|&worker| self.agent_work_session(worker))
            .find(|s| s.site == site && s.post == post)
    }

    /// Claims, saved shift state and outstanding payroll hours together
    /// describe commitments. There is no second reservation ledger to drift
    /// on a cancellation, a change of controller or a reload.
    pub(super) fn offer_line_hour(
        &self,
        site: Point,
        line: crate::economy::ProductionLine,
    ) -> Result<(), &'static str> {
        let booked = self
            .ai_affordances()
            .affordances_in_building(site)
            .flat_map(|ad| ad.claimed_by.iter().map(move |id| (ad, *id)))
            .filter(|(ad, id)| {
                self.agent_routine(*id).is_some_and(|state| {
                    state.claimed_affordance == Some(ad.id)
                        && state.active_shift.is_some_and(|s| s.site == site)
                })
            })
            .count();
        self.line_ready(site, line, booked)
    }

    pub(super) fn line_ready(
        &self,
        site: Point,
        line: crate::economy::ProductionLine,
        other_bookings: usize,
    ) -> Result<(), &'static str> {
        if !self.building_has_power(site) {
            return Err("Machine has no power");
        }
        if line.requires_water && !self.building_has_water(site) {
            return Err("Process needs water");
        }
        let Some(factory) = self.economy.production.factories.get(&site) else {
            return Err("Production line unavailable");
        };
        let paid = self
            .economy
            .production
            .facility_work_hours
            .get(&site)
            .copied()
            .unwrap_or_default();
        let lots = factory.required_lots(paid + 1. + other_bookings as f32);
        for sku in line.inputs {
            if u64::from(self.economy.spoilage.site_qty(site, sku.to_item_kind())) < lots {
                return Err(match sku {
                    crate::economy::SupplySkuFamily::Flour => "Waiting for grain",
                    crate::economy::SupplySkuFamily::Fibre => "Waiting for fibre",
                    crate::economy::SupplySkuFamily::Feed => "Waiting for feed",
                    crate::economy::SupplySkuFamily::SoyMeal => "Waiting for soy meal",
                    crate::economy::SupplySkuFamily::PlantOil => "Waiting for oil",
                    crate::economy::SupplySkuFamily::Steel => "Waiting for steel",
                    _ => "Waiting for materials",
                });
            }
        }
        if u64::from(line.capacity(&self.economy.spoilage, factory)) < lots {
            return Err("Finished goods bin full");
        }
        Ok(())
    }

    pub(in crate::routines) fn job_offer(
        &self,
        id: AgentId,
        standing: StoreyPosition,
        site: Point,
        at: StoreyPosition,
        kind: AffordanceKind,
    ) -> Result<Shift, &'static str> {
        let unavailable = "This position is for staff";
        let role = self.economy.production.role_of(site).ok_or(unavailable)?;
        if !self.is_adult_worker(id)
            || !self.touches_service(standing, at, site)
            || !self.resident_in_reach(id, standing, at)
        {
            return Err(unavailable);
        }
        if let Some((_, fx)) = self.resolve_non_grid_at(at.point) {
            let place = TownService::at(&fx, at).ok_or(unavailable)?;
            let depot = place.use_kind == Use::WarehouseDepot
                && role == FacilityRole::Warehouse
                && matches!(place.department, Dept::Dispatch | Dept::Stores)
                && matches!(
                    kind,
                    AffordanceKind::Workstation
                        | AffordanceKind::LoadingDock
                        | AffordanceKind::StockroomPallet
                );
            if fx.door != site || place.kind != kind || !(place.is_machine() || depot) {
                return Err(unavailable);
            }
            if place.is_machine() && standing != at {
                return Err("Stand at the controls");
            }
        } else {
            // A grid offer must come from installed equipment, never a door,
            // a facility marker or a guessed address.
            let suitable = match role {
                FacilityRole::Warehouse => matches!(
                    kind,
                    AffordanceKind::StockroomPallet
                        | AffordanceKind::LoadingDock
                        | AffordanceKind::Workstation
                ),
                FacilityRole::SanitationDepot => matches!(
                    kind,
                    AffordanceKind::SanitationStation | AffordanceKind::Workstation
                ),
                FacilityRole::UtilityPlant => matches!(
                    kind,
                    AffordanceKind::UtilityPanel | AffordanceKind::Workstation
                ),
                _ => {
                    role.production_line().is_some()
                        && matches!(
                            kind,
                            AffordanceKind::Workstation
                                | AffordanceKind::Kiln
                                | AffordanceKind::PotteryWheel
                        )
                }
            };
            if !suitable
                || !self.ai_affordances().at_position(at).any(|ad| {
                    ad.building == site
                        && ad.kind == kind
                        && ad.is_available_at(self.inhabitant_tick(), Some(id))
                })
            {
                return Err(unavailable);
            }
        }
        if self.register_closed(site) {
            return Err("Workplace closed");
        }
        if let Some(line) = role.production_line() {
            self.offer_line_hour(site, line)?;
        } else if role == FacilityRole::UtilityPlant {
            if self.district_utilities_at(site).outage_reason.is_none() {
                return Err("District service is running");
            }
        } else if role == FacilityRole::SanitationDepot {
            if !self.dirty_restrooms().contains(&site) {
                return Err("No cleaning needed");
            }
        } else if role != FacilityRole::Warehouse {
            return Err(unavailable);
        }
        let wage = self
            .quote_hour(site, role, self.economy_agent_id(id))
            .ok_or("No funded shift")?;
        Ok(Shift {
            callout: None,
            wage: Some(wage),
            employer: site,
            role,
            site,
            standing,
            post: Some(stops::Post {
                kind,
                at,
                fixture: at,
            }),
            code: Self::role_specific_work_atomic_code(role, role == FacilityRole::UtilityPlant),
        })
    }
}
