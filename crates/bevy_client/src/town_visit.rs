//! Find an existing address in a generated town. The observer starts on the
//! frontage, then uses the ordinary door, floor graph and stairs. No coordinates
//! or extra actors, furniture or room assignments enter the generator.
use crate::StartSite;
use sandbox_world::Sandbox;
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

const FORMS: [(&str, Form); 6] = [
    ("setback", Form::SteppedPodiumTower),
    ("courtyard", Form::PerimeterU),
    ("elbow", Form::PerimeterL),
    ("cottage", Form::DetachedLCottage),
    ("rowhouse", Form::RowhouseBay),
    ("anchor", Form::CornerAnchor),
];

pub(super) fn parse(name: &str) -> Option<StartSite> {
    let slug = name.strip_prefix("town-")?;
    let (name, level) = match slug.rsplit_once('-') {
        Some((name, suffix)) => (name, suffix.parse::<u8>().ok()?),
        None => (slug, 0),
    };
    if level > i8::MAX as u8 {
        return None;
    }
    if let Some(&(_, role)) = SITES.iter().find(|(k, _)| *k == name) {
        return Some(StartSite::TownRoom(role, level));
    }
    let &(_, form) = FORMS.iter().find(|(k, _)| *k == name)?;
    Some(StartSite::TownForm(form, level))
}

fn destination(fx: &NonGridInteriorFixtures, level: i8) -> Option<Point> {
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
                        floor.department(fx.role, f.room) != Some(D::Workshop)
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

pub(super) fn enter(
    region: RegionalWorld,
    level: u8,
    accepts: impl Fn(&NonGridBuilding) -> bool,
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
    for (_, id, approach) in candidates {
        if !world.move_near_outdoor(approach, 0) {
            continue;
        }
        let Some(fx) = region.shared_town_interior(id) else {
            continue;
        };
        let Some(target) = destination(&fx, level as i8) else {
            continue;
        };
        if !world.can_step_between(fx.approach, fx.door)
            || !world.can_step_between(fx.door, fx.entry)
        {
            continue;
        }
        let from = world.player();
        if !world.step(fx.door.x - from.x, fx.door.y - from.y)
            || !world.step(fx.entry.x - fx.door.x, fx.entry.y - fx.door.y)
            || world.active_non_grid_building().is_none_or(|b| b.id != id)
        {
            continue;
        }
        if !(0..level).all(|_| walk(&mut world, fx.stair_tile) && world.use_stairs(true))
            || !walk(&mut world, target)
        {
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
            assert_eq!(Some(world.player()), destination(fx, level as i8));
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
            assert_eq!(Some(world.player()), destination(fx, level as i8));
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
