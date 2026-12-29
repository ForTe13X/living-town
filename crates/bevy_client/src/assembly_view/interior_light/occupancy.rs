//! Locate the room from the occupied fitting, before asking how brightly
//! its lamps should run. Changing the controlled person cannot wake the
//! next household or turn the shop below into a bedroom.
use super::*;
use sandbox_world::{Sandbox, ai::affordances::AffordanceKind, routines::atomic::AtomicKind};
use worldgen::regional::town_interior::TownFloor;

pub(super) fn viewer_asleep(world: &Sandbox) -> bool {
    world.player_bed_rest().is_some()
        || world
            .agent_routine(world.active_protagonist_id())
            .and_then(|r| r.active_atomic.as_ref())
            .is_some_and(|a| a.kind == AtomicKind::Sleep)
}

pub(super) fn grid_beds(world: &Sandbox, site: Point, level: i8) -> Vec<Point> {
    let mut points = Vec::new();
    for ad in world.ai_affordances().affordances_in_building(site) {
        if ad.kind == AffordanceKind::Bed && ad.at.level == level && world.bed_occupied(ad.at) {
            points.push(ad.at.point);
        }
    }
    if world.player_level() == level && viewer_asleep(world) {
        let at = world.player_bed_rest().map(|r| r.head).or_else(|| {
            world
                .agent_fixture_use(world.active_protagonist_id())
                .map(|f| f.at)
        });
        points.push(at.map_or_else(|| world.player(), |p| p.point));
    }
    points.sort_unstable();
    points.dedup();
    points
}

pub(super) fn grid_rooms(floor: &FloorPlan, beds: &[Point]) -> BTreeSet<Point> {
    let mut rooms = BTreeSet::new();
    for &at in beds {
        if !rooms.contains(&at) {
            rooms.extend(floor.room_region(at, |_| true));
        }
    }
    rooms
}

pub(super) fn in_dwelling(plan: &worldgen::BuildingPlan, level: i8, at: Point) -> bool {
    plan.dwellings
        .iter()
        .any(|unit| unit.entrance.level == level && unit.cells.binary_search(&at).is_ok())
}

pub(super) fn town_beds(floor: &TownFloor, room: usize, level: i8) -> Vec<StoreyPosition> {
    let room = &floor.rooms[room];
    floor
        .fixtures
        .iter()
        .filter(|f| f.kind == worldgen::NonGridFixtureKind::Bed && room.contains(f.bounds.center()))
        .map(|f| StoreyPosition {
            point: f.point,
            level,
        })
        .collect()
}

pub(super) fn town_scale(world: &Sandbox, beds: &[StoreyPosition], normal: f32, night: f32) -> f32 {
    if normal != night && beds.iter().any(|&p| world.bed_occupied(p)) {
        night
    } else {
        normal
    }
}

#[cfg(test)]
pub(in crate::assembly_view) fn check_sleeping_room(world: &Sandbox, at: StoreyPosition) {
    if let Some(fx) = world.active_non_grid_fixtures() {
        let floor = fx.floor(at.level).expect("town bedroom floor");
        let mut bedside = 0;
        let mut neighbours = 0;
        for mount in super::super::non_grid::interior::ceiling_mounts(floor) {
            let beds = town_beds(floor, mount.room, at.level);
            let gain = town_scale(world, &beds, 1., 0.04);
            if beds.contains(&at) {
                assert_eq!(gain, 0.04);
                bedside += 1;
            } else if !beds.iter().any(|&p| world.bed_occupied(p)) {
                assert_eq!(gain, 1.);
                neighbours += 1;
            }
        }
        assert!(
            bedside > 0 && neighbours > 0,
            "bedroom and neighbouring lights {bedside} {neighbours}"
        );
    } else {
        let plan = world.active_building_plan().expect("occupied grid");
        let floor = world
            .active_interior()
            .expect("storeys")
            .floor(at.level)
            .expect("floor");
        let beds = grid_beds(world, plan.id, at.level);
        assert!(beds.contains(&at.point));
        let quiet = grid_rooms(floor, &beds);
        assert!(quiet.contains(&at.point));
        assert!(
            floor
                .cells
                .iter()
                .any(|c| matches!(c.kind, FloorCellKind::Room(_)) && !quiet.contains(&c.point))
        );
        for next in &plan.dwellings {
            if next.entrance.level == at.level && !beds.iter().any(|p| next.cells.contains(p)) {
                assert!(!next.cells.iter().any(|p| quiet.contains(p)));
            }
        }
    }
}
