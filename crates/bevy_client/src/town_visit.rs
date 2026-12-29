//! Find an existing address in a generated town. The observer starts on the
//! frontage, then uses the ordinary door, floor graph and stairs. No coordinates
//! or extra actors, furniture or room assignments enter the generator.
pub(crate) mod breakfast;
pub(crate) use breakfast::{enter_home, select_course, stations as breakfast_stations};
pub(crate) mod bedroll;
mod rest;
pub(crate) use rest::RestStop;
mod washing;
pub use washing::WashVisit;
pub(crate) use washing::{WashStop, enter_wash};

#[derive(Clone, Copy, Debug, Eq, PartialEq, bevy::prelude::Resource)]
pub enum HomeVisit {
    Breakfast,
    Tray,
    Wash(WashVisit),
    Bed,
    Wardrobe,
    Bedroll(Option<u8>),
    Household,
}

impl HomeVisit {
    fn parse(name: &str, grid: bool, floor: Option<u8>) -> Option<Self> {
        match name {
            "bed" => Some(Self::Bed),
            "bedroll" => Some(Self::Bedroll(floor)),
            "wardrobe" if grid => Some(Self::Wardrobe),
            "breakfast" => Some(Self::Breakfast),
            "tray" if grid => Some(Self::Tray),
            "household" => Some(Self::Household),
            "suite" | "bath" if !grid => None,
            "public-basin" if grid && floor.is_none_or(|l| l == 0) => {
                Some(Self::Wash(WashVisit::PublicBasin))
            }
            _ => Some(Self::Wash(WashVisit::parse(name)?)),
        }
    }

    pub(crate) fn enter(
        self,
        world: &mut Sandbox,
        level: Option<u8>,
        grid: bool,
    ) -> Result<(), String> {
        match self {
            Self::Breakfast | Self::Tray => enter_home(world, level, grid, self == Self::Tray),
            Self::Bed | Self::Wardrobe => rest::enter(world, level, grid, self == Self::Wardrobe),
            Self::Bedroll(requested) => bedroll::enter(world, requested, grid),
            Self::Wash(kind) => enter_wash(world, kind, level, grid),
            Self::Household => {
                use sandbox_world::ai::affordances::AffordanceKind;
                // Observe another member's ordinary routine. Do not start
                // any action or give the family supplies for the visit.
                let id = world
                    .households()
                    .iter()
                    .filter(|h| h.size() >= 2 && level.is_none_or(|l| h.home.level == l as i8))
                    .filter_map(|h| {
                        let observer = h.members.last()?.agent;
                        if world.agent_position(observer).level != h.home.level {
                            return None;
                        }
                        let resident = h.members.first()?.agent;
                        let (basin, _) = world.home_service(resident, AffordanceKind::Vanity)?;
                        if basin.standing().is_some() != grid {
                            return None;
                        }
                        let kitchen = breakfast_stations(world, resident).is_some();
                        Some((
                            (
                                !kitchen,
                                std::cmp::Reverse(h.size()),
                                crate::manhattan(world.player(), h.home.point),
                                h.id,
                            ),
                            observer,
                        ))
                    })
                    .min_by_key(|r| r.0)
                    .map(|r| r.1)
                    .ok_or("No shared home with a usable washroom on this floor")?;
                world
                    .set_active_protagonist(id)
                    .map_err(|e| format!("Cannot switch to housemate {e:?}"))
            }
        }
    }
}

/// Traverse exactly the controls offered by the player input system.
/// Stop after one complete cycle even when a service is busy or absent.
#[cfg(test)]
pub(crate) fn follow_to(
    w: &mut Sandbox,
    target: worldgen::storeys::StoreyPosition,
) -> (usize, usize) {
    use breakfast::follow;
    use sandbox_world::{FloorLeg, WORLD_TICK};
    let id = w.active_protagonist_id();
    let mut steps = 0;
    let mut flights = 0;
    for _ in 0..=usize::from(w.agent_position(id).level.abs_diff(target.level)) + 1 {
        let from = w.agent_position(id);
        if from == target {
            return (steps, flights);
        }
        let (point, stairs) = match w.floor_leg(from, target).expect("connected floors") {
            FloorLeg::Walk(p) => (p, None),
            FloorLeg::Stairs { landing, ascending } => (landing, Some(ascending)),
        };
        for p in w
            .local_actor_path(id, point)
            .unwrap_or_else(|| panic!("no route {from:?} to {point:?}"))
        {
            assert!(follow(w, p), "blocked at {p:?}");
            w.advance_time(WORLD_TICK);
            steps += 1;
        }
        if let Some(up) = stairs {
            assert!(w.use_stairs(up));
            w.advance_time(WORLD_TICK);
            flights += 1;
        }
    }
    panic!(
        "trip did not reach {target:?} from {:?}",
        w.agent_position(id)
    )
}

fn choose_control<T>(
    world: &mut Sandbox,
    accept: impl Fn(&Sandbox, sandbox_world::routines::PlayerUsableFixture) -> Option<T>,
) -> Option<T> {
    let first = world.usable_fixture_for(world.active_protagonist_id())?;
    let mut prompt = first;
    loop {
        if let Some(result) = accept(world, prompt) {
            return Some(result);
        }
        prompt = world.cycle_player_fixture()?;
        if prompt == first {
            return None;
        }
    }
}

mod shift;
use crate::StartSite;
use sandbox_world::{Sandbox, economy::FacilityRole};
pub(crate) use shift::{ShiftWatch, observe_shift, subject as shift_subject};
use worldgen::{
    NonGridBuilding, NonGridBuildingRole as Role, NonGridFixtureKind as F, NonGridTypology as Form,
    Point,
    regional::{NonGridInteriorFixtures, RegionalWorld},
};

const SITES: [(&str, Role); 11] = [
    ("home", Role::ResidentialHouse),
    ("apartment", Role::ApartmentBlock),
    ("grocery", Role::GroceryShop),
    ("diner", Role::DinerCafe),
    ("bar", Role::BarLounge),
    ("cinema", Role::CinemaEntertainment),
    ("workshop", Role::WorkshopIndustrial),
    ("warehouse", Role::WarehouseDepot),
    ("civic", Role::CivicHall),
    ("clinic", Role::ClinicApothecary),
    ("hotel", Role::HotelLodging),
];

const TRADES: [(&str, FacilityRole); 8] = [
    ("mill", FacilityRole::Mill),
    ("bakery", FacilityRole::Bakery),
    ("dairy", FacilityRole::Dairy),
    ("machine", FacilityRole::Factory),
    ("textile", FacilityRole::TextileApparelWorks),
    ("soap", FacilityRole::SoapPaperWorks),
    ("power", FacilityRole::UtilityPlant),
    ("sanitation", FacilityRole::SanitationDepot),
];

const FORMS: [(&str, Form); 6] = [
    ("setback", Form::SteppedPodiumTower),
    ("courtyard", Form::PerimeterU),
    ("elbow", Form::PerimeterL),
    ("cottage", Form::DetachedLCottage),
    ("rowhouse", Form::RowhouseBay),
    ("anchor", Form::CornerAnchor),
];

const FITTINGS: [(&str, F); 13] = [
    ("bed", F::Bed),
    ("toilet", F::Toilet),
    ("shower", F::Shower),
    ("basin", F::Vanity),
    ("stove", F::Stove),
    ("fridge", F::Fridge),
    ("table", F::DiningSeat),
    ("post", F::Workstation),
    ("shelf", F::RetailShelf),
    ("lounge", F::EntertainmentSeat),
    ("arcade", F::ArcadeCabinet),
    ("bookcase", F::BookshopShelf),
    ("seat", F::StageSeat),
];

pub(super) fn parse(name: &str) -> Option<StartSite> {
    let (grid, slug) = if let Some(s) = name.strip_prefix("grid-") {
        (true, s)
    } else {
        (false, name.strip_prefix("town-")?)
    };
    if !grid && slug == "shift" {
        return Some(StartSite::TownShift);
    }
    let (name, requested) = match slug.rsplit_once('-') {
        Some((name, suffix)) if suffix.bytes().all(|b| b.is_ascii_digit()) => (
            name,
            Some(suffix.parse::<u8>().ok().filter(|n| *n <= i8::MAX as u8)?),
        ),
        _ => (slug, None),
    };
    if grid {
        return Some(StartSite::GridHome(
            HomeVisit::parse(name, true, requested)?,
            requested,
        ));
    }
    if let Some(plan) = HomeVisit::parse(name, false, requested) {
        return Some(StartSite::TownHome(plan, requested));
    }
    let level = requested.unwrap_or(0);
    if let Some((kind, item)) = name.split_once('-') {
        let &(_, role) = SITES.iter().find(|(k, _)| *k == kind)?;
        let &(_, fitting) = FITTINGS.iter().find(|(k, _)| *k == item)?;
        return Some(StartSite::TownFitting(role, fitting, level));
    }
    if let Some(&(_, role)) = SITES.iter().find(|(k, _)| *k == name) {
        return Some(StartSite::TownRoom(role, level));
    }
    if let Some(&(_, trade)) = TRADES.iter().find(|(k, _)| *k == name) {
        return Some(StartSite::TownIndustry(trade, level));
    }
    let &(_, form) = FORMS.iter().find(|(k, _)| *k == name)?;
    Some(StartSite::TownForm(form, level))
}

fn select(fx: &NonGridInteriorFixtures, level: i8, request: Option<F>) -> Option<Point> {
    use Role::*;
    let priority = match (fx.role, level) {
        (ResidentialHouse | ApartmentBlock, _)
        | (GroceryShop | DinerCafe | BarLounge | HotelLodging, 1..) => F::Bed,
        (ClinicApothecary, _) => F::Bed,
        (GroceryShop | WarehouseDepot, _) => F::RetailShelf,
        (DinerCafe, _) => F::DiningSeat,
        (CinemaEntertainment, _) => F::StageSeat,
        (CivicHall, _) => F::BookshopShelf,
        _ => F::Workstation,
    };
    let floor = fx.floor(level)?;
    use worldgen::regional::town_interior::TownDepartment as D;
    floor
        .fixtures
        .iter()
        .filter(|f| request.is_none_or(|kind| kind == f.kind))
        .min_by_key(|f| {
            let open = sandbox_world::nav::DIRS
                .iter()
                .filter(|&&(dx, dz, _)| {
                    fx.allows_step(level, f.point, Point::new(f.point.x + dx, f.point.y + dz))
                })
                .count();
            (
                f.kind != priority,
                match (fx.role, level) {
                    (CinemaEntertainment, _) => floor.screen_at(f.point).is_none(),
                    (HotelLodging, 0) => floor.department(fx.role, f.room) != Some(D::FrontDesk),
                    (GroceryShop, 0) => floor.department(fx.role, f.room) != Some(D::Market),
                    (WorkshopIndustrial, _) => {
                        floor.fitting_department(fx.role, f) != Some(D::Workshop)
                    }
                    _ => false,
                },
                matches!(f.kind, F::Vanity | F::Toilet | F::Shower),
                std::cmp::Reverse(open),
                f.point,
            )
        })
        .map(|f| f.point)
}

fn walk(world: &mut Sandbox, goal: Point) -> bool {
    let Some(path) = world.local_actor_path(world.active_protagonist_id(), goal) else {
        return false;
    };
    for p in path {
        let from = world.player();
        if !world.step(p.x - from.x, p.y - from.y) {
            return false;
        }
    }
    world.player() == goal
}

fn arrive(world: &mut Sandbox, fx: &NonGridInteriorFixtures, id: u64, level: i8) -> bool {
    if !world.move_near_outdoor(fx.approach, 0)
        || !world.can_step_between(fx.approach, fx.door)
        || !world.can_step_between(fx.door, fx.entry)
    {
        return false;
    }
    let from = world.player();
    world.step(fx.door.x - from.x, fx.door.y - from.y)
        && world.step(fx.entry.x - fx.door.x, fx.entry.y - fx.door.y)
        && world.active_non_grid_building().is_some_and(|b| b.id == id)
        && (0..level).all(|_| walk(world, fx.stair_tile) && world.use_stairs(true))
}

pub(super) fn enter(
    region: RegionalWorld,
    level: u8,
    accepts: impl Fn(&NonGridBuilding) -> bool,
) -> Option<Sandbox> {
    seek(region, level, accepts, None, None)
}

pub(super) fn fitting(region: RegionalWorld, level: u8, role: Role, item: F) -> Option<Sandbox> {
    seek(region, level, |b| b.role() == role, None, Some(item))
}

pub(super) fn workshop(region: RegionalWorld, level: u8, trade: FacilityRole) -> Option<Sandbox> {
    seek(
        region,
        level,
        |b| b.role() == Role::WorkshopIndustrial,
        Some(trade),
        None,
    )
}

fn seek(
    region: RegionalWorld,
    level: u8,
    accepts: impl Fn(&NonGridBuilding) -> bool,
    tenant: Option<FacilityRole>,
    request: Option<F>,
) -> Option<Sandbox> {
    let spawn = region.spawn();
    let mut candidates = region
        .non_grid_towns()
        .iter()
        .flat_map(|t| &t.buildings)
        .filter(|b| b.storeys > level && accepts(b))
        .map(|b| {
            let dx = i64::from(b.door_world.x) - i64::from(spawn.x);
            let dz = i64::from(b.door_world.y) - i64::from(spawn.y);
            (dx * dx + dz * dz, b.id, b.approach_world)
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    let mut world = Sandbox::from_region_near_outdoor(region, candidates.first()?.2, 48)?;
    let handle = world.shared_worldgen();
    let sandbox_world::WorldSource::Region(region) = handle.as_ref() else {
        return None;
    };
    for (_, id, _) in candidates {
        let Some(fx) = region.shared_town_interior(id) else {
            continue;
        };
        let Some(target) = select(&fx, level as i8, request) else {
            continue;
        };
        if let Some(trade) = tenant {
            let floor = fx.floor(level as i8)?;
            let fitting = floor.fitting_at(target)?;
            if world.town_tenant(&fx) != Some(trade)
                || fitting.kind != F::Workstation
                || floor.fitting_department(fx.role, fitting)
                    != Some(worldgen::regional::town_interior::TownDepartment::Workshop)
            {
                continue;
            }
        }
        if !arrive(&mut world, &fx, id, level as i8) || !walk(&mut world, target) {
            continue;
        }
        let prompt = world.player_usable_fixture_at(target)?;
        if prompt.at.point != target || prompt.building != fx.door {
            continue;
        }
        let b = region.non_grid_building_by_id(id)?;
        let (role, form) = (b.role(), b.typology);
        eprintln!(
            "Town visit {role:?} {form:?} address {id} via {:?} and {:?}, floor {level} of {}, {} rooms, {:?} at {target:?}",
            fx.approach,
            fx.door,
            fx.storey_count,
            fx.floor(level as i8)?.rooms.len(),
            prompt.kind
        );
        return Some(world);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visits_can_discover_a_building_form_and_reach_a_setback() {
        for (seed, name) in [
            (42, "town-setback-4"),
            (573114, "town-courtyard-1"),
            (99173, "town-rowhouse"),
        ] {
            let site = StartSite::parse(name).unwrap();
            let StartSite::TownForm(form, level) = site else {
                unreachable!()
            };
            let world = site.start(seed).unwrap();
            let b = world.active_non_grid_building().unwrap();
            assert_eq!(b.typology, form);
            assert_eq!(world.player_level(), level as i8);
            if form == Form::SteppedPodiumTower {
                assert_ne!(b.structure().ground(), b.structure().level(level).unwrap());
            }
            let fx = world.active_non_grid_fixtures().unwrap();
            assert_eq!(Some(world.player()), select(fx, level as i8, None));
        }
    }
    #[test]
    fn surveyed_visits_walk_to_the_selected_service_and_floor() {
        assert_eq!(StartSite::parse("town-home-256"), None);
        assert_eq!(StartSite::parse("town-shop-abc"), None);
        assert_eq!(
            StartSite::parse("town-clinic-1"),
            Some(StartSite::TownRoom(Role::ClinicApothecary, 1))
        );
        for (seed, name) in [
            (42, "town-clinic-1"),
            (573114, "town-workshop"),
            (99173, "town-hotel-1"),
        ] {
            let site = StartSite::parse(name).unwrap();
            let StartSite::TownRoom(role, level) = site else {
                unreachable!()
            };
            let world = site.start(seed).unwrap();
            assert_eq!(
                world.generation_version(),
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION
            );
            let fx = world.active_non_grid_fixtures().unwrap();
            assert_eq!((fx.role, world.player_level()), (role, level as i8));
            assert_eq!(Some(world.player()), select(fx, level as i8, None));
            assert_eq!(
                world
                    .player_usable_fixture_at(world.player())
                    .unwrap()
                    .at
                    .point,
                world.player()
            );
        }
    }
}
