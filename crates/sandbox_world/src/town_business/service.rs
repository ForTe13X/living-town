//! Resolve the fitted department once for actions, destination selection,
//! stock distribution and fixture registration. Geometry alone cannot
//! distinguish a dispensary shelf from a receiving rack.
use crate::ai::affordances::AffordanceKind as Service;
use worldgen::{
    NonGridBuildingRole as Role, NonGridFixtureKind as F,
    regional::{NonGridInteriorFixtures, town_interior::TownDepartment as D},
    storeys::StoreyPosition,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TownService {
    pub kind: Service,
    pub department: D,
    pub use_kind: Role,
}

impl TownService {
    pub fn at(fx: &NonGridInteriorFixtures, at: StoreyPosition) -> Option<Self> {
        let floor = fx.floor(at.level)?;
        let fitting = floor.fitting_at(at.point)?;
        let department = floor.fitting_department(fx.role, fitting)?;
        let use_kind = fx.role.use_on_floor(at.level);
        let kind = match (department, fitting.kind) {
            (D::Examination | D::Ward, F::Bed) => Service::ClinicBed,
            (D::Dispensary, F::RetailShelf) => Service::ToiletryShelf,
            (D::Receiving | D::Workshop | D::Stores | D::Dispatch, F::RetailShelf) => {
                Service::StockroomPallet
            }
            (D::Dining, F::DiningSeat) => Service::RestaurantTable,
            (D::Taproom | D::Counter, F::Workstation) if use_kind == Role::BarLounge => {
                Service::BarCounter
            }
            (D::Taproom, F::DiningSeat) => Service::QuietLounge,
            (D::Auditorium, F::StageSeat) => Service::CinemaSeat,
            (
                D::Bedroom
                | D::Foyer
                | D::Auditorium
                | D::LivingRoom
                | D::GuestLounge
                | D::GuestRoom
                | D::FrontDesk
                | D::Reading
                | D::Nursing
                | D::Ward
                | D::Examination
                | D::Dispensary,
                F::EntertainmentSeat | F::StageSeat,
            ) => Service::QuietLounge,
            (D::FrontDesk, F::Workstation) => Service::HotelReception,
            _ => Service::from_non_grid_fixture(fitting.kind),
        };
        Some(Self {
            kind,
            department,
            use_kind,
        })
    }

    pub fn is_machine(self) -> bool {
        self.use_kind == Role::WorkshopIndustrial
            && self.department == D::Workshop
            && self.kind == Service::Workstation
    }

    pub fn is_sale_rack(self) -> bool {
        matches!(self.kind, Service::RetailShelf | Service::ToiletryShelf)
            && matches!(
                self.department,
                D::Market | D::Dispensary | D::Foyer | D::Auditorium
            )
    }
}
