use super::venue_walk::{adjacent, follow, route, walk};
use sandbox_world::{Sandbox, inhabitants::Activity, stock::ItemKind};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use worldgen::{
    Point, RoomKind,
    regional::{RegionalWorld, venue::twin},
    storeys::FloorPlan,
};

fn aim(world: &mut Sandbox, floor: &FloorPlan, around: Point) {
    for _ in 0..90 {
        if let Some(path) = adjacent(around)
            .into_iter()
            .filter_map(|p| route(world, floor, p))
            .min_by_key(Vec::len)
        {
            follow(world, &path);
            return;
        }
        world.advance_inhabitants();
    }
    panic!("could not approach {around:?} from {:?}", world.player());
}
fn go(world: &mut Sandbox, floor: &FloorPlan, p: Point) {
    for _ in 0..90 {
        if let Some(path) = route(world, floor, p) {
            follow(world, &path);
            return;
        }
        world.advance_inhabitants();
    }
    panic!("could not reach {p:?} from {:?}", world.player());
}
fn restored(world: &Sandbox) -> Sandbox {
    let bytes = world.to_json().unwrap();
    let other = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(other.to_json().unwrap(), bytes);
    assert_eq!(other.inhabitants(), world.inhabitants());
    other
}

/// Start on the connected road and use ordinary movement, doors, stairs and inventory.
pub fn visit(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let access = region.twin_cinema_access().unwrap().clone();
    let building = region.twin_cinemas().next().unwrap().clone();
    let halls = twin::screens(&building).unwrap();
    let floors = building.resolved_storeys.as_ref().unwrap();
    let grade = floors.floor(0).unwrap();
    let upper = floors.floor(1).unwrap();
    let stair = floors.stairs[0];
    let [dx, dy] = access.inward;
    let mut world = Sandbox::from_region_at(region, access.street_to_door[0]).unwrap();
    checkpoint("street", &world);
    let door_index = access.street_to_door.len() - 1;
    follow(&mut world, &access.street_to_door[1..door_index]);
    checkpoint("entrance", &world);
    follow(&mut world, &access.street_to_door[door_index..]);
    let foyer = Point::new(access.entrance.x + dx * 2, access.entrance.y + dy * 2);
    walk(&mut world, grade, foyer);
    checkpoint("foyer", &world);
    let bin = world
        .active_stock()
        .into_iter()
        .find(|b| {
            b.room == RoomKind::Reading
                && b.stacks.iter().any(|s| s.item == ItemKind::AdmissionTicket)
        })
        .unwrap();
    aim(&mut world, grade, bin.at.point);
    let item = ItemKind::AdmissionTicket;
    assert!(world.take_item(bin.at, item));
    for h in &halls {
        walk(&mut world, grade, h.door);
        let view = Point::new(h.screen.point.x - dx * 2, h.screen.point.y - dy * 2);
        walk(&mut world, grade, view);
    }
    let attendees = |w: &Sandbox| {
        w.inhabitants()
            .into_iter()
            .filter(|r| r.assigned_seat.is_some())
            .collect::<Vec<_>>()
    };
    let mut arrived = BTreeSet::new();
    let mut row_steps = BTreeSet::new();
    for _ in 0..70 {
        world.advance_inhabitants();
        let visitors = attendees(&world);
        let locations: BTreeSet<_> = visitors.iter().map(|v| v.at).collect();
        assert_eq!(locations.len(), visitors.len());
        for v in visitors {
            let ticket = v.assigned_seat.unwrap();
            if v.seated_at == Some(ticket) {
                assert_eq!(v.at, ticket);
                arrived.insert(ticket);
            }
            if v.activity == Activity::Walking
                && v.at != ticket
                && halls
                    .iter()
                    .any(|h| h.seats.binary_search(&v.at.point).is_ok())
            {
                row_steps.insert(v.id);
            }
        }
    }
    assert_eq!(arrived.len(), 12, "six tickets in each of the two halls");
    assert!(!row_steps.is_empty());
    for (i, h) in halls.iter().enumerate() {
        assert_eq!(
            h.seats
                .iter()
                .filter(|p| arrived.contains(&worldgen::storeys::StoreyPosition {
                    point: **p,
                    level: 0
                }))
                .count(),
            6
        );
        // Look from near the middle of the audience through the front of the hall.
        let p = Point::new(
            h.screen.point.x - dx * 8 + dy * 3,
            h.screen.point.y - dy * 8 - dx * 3,
        );
        go(&mut world, grade, p);
        checkpoint(if i == 0 { "screen-a" } else { "screen-b" }, &world);
        assert!(world.cinema_show(h.screen.point).unwrap().playing);
        let front = Point::new(h.screen.point.x - 2 * dx, h.screen.point.y - 2 * dy);
        go(&mut world, grade, front);
        checkpoint(if i == 0 { "front-a" } else { "front-b" }, &world);
    }
    // Enter the middle bank and cold-reload while physically within the row.
    let h = &halls[0];
    let (seat, row) = h
        .seats
        .iter()
        .filter_map(|p| Some((*p, h.row_access(*p)?)))
        .find(|(_, r)| {
            r.len() == 4
                && r.iter()
                    .all(|q| !world.inhabitants().iter().any(|v| v.at.point == *q))
        })
        .unwrap();
    go(&mut world, grade, row[0]);
    follow(&mut world, &row[1..]);
    assert_eq!(world.player(), seat);
    world = restored(&world);
    follow(
        &mut world,
        &row.iter().rev().copied().skip(1).collect::<Vec<_>>(),
    );
    go(&mut world, grade, stair.lower.point);
    assert!(world.use_stairs(true));
    for h in &halls {
        aim(&mut world, upper, h.projector.point);
    }
    go(&mut world, upper, stair.upper.point);
    for _ in 0..12 {
        world.advance_inhabitants();
    }
    let projectionists = world
        .inhabitants()
        .into_iter()
        .filter(|p| p.assigned_projector.is_some())
        .collect::<Vec<_>>();
    assert_eq!(projectionists.len(), 2);
    for p in &projectionists {
        assert_eq!(p.occupation, "Projectionist");
        assert!(
            p.jobs > 0 && adjacent(p.at.point).contains(&p.assigned_projector.unwrap().point),
            "{p:?}"
        );
    }
    let a = halls[0].screen.point;
    let b = halls[1].screen.point;
    aim(&mut world, upper, halls[0].projector.point);
    checkpoint("booth-a", &world);
    assert!(world.take_item(halls[0].projector, ItemKind::FilmCan));
    assert!(!world.put_item(halls[0].projector, item));
    assert!(!world.cinema_show(a).unwrap().playing && world.cinema_show(b).unwrap().playing);
    world = restored(&world);
    checkpoint("unloaded-booth", &world);
    go(&mut world, upper, stair.upper.point);
    assert!(world.use_stairs(false));
    let first_view = Point::new(a.x - dx * 8 + dy * 3, a.y - dy * 8 - dx * 3);
    go(&mut world, grade, first_view);
    checkpoint("dark-screen-a", &world);
    let front = Point::new(a.x - 2 * dx, a.y - 2 * dy);
    go(&mut world, grade, front);
    checkpoint("dark-front-a", &world);
    assert!(!world.cinema_show(a).unwrap().playing && world.cinema_show(b).unwrap().playing);
    go(&mut world, grade, stair.lower.point);
    assert!(world.use_stairs(true));
    aim(&mut world, upper, halls[0].projector.point);
    assert!(world.put_item(halls[0].projector, ItemKind::FilmCan));
    assert!(world.cinema_show(a).unwrap().playing);
    aim(&mut world, upper, halls[1].projector.point);
    checkpoint("booth-b", &world);
    go(&mut world, upper, stair.upper.point);
    assert!(world.use_stairs(false));
    go(&mut world, grade, first_view);
    let mut replay = restored(&world);
    let mut exited = BTreeSet::new();
    let mut ate = BTreeSet::new();
    for _ in 0..224 {
        world.advance_inhabitants();
        replay.advance_inhabitants();
        let tick = world.inhabitant_tick();
        if (180..224).contains(&(tick % 224)) {
            for v in attendees(&world) {
                if v.at != v.assigned_seat.unwrap() {
                    exited.insert(v.id);
                }
                if v.meals > 0 {
                    ate.insert(v.id);
                }
            }
        }
    }
    assert_eq!(world.to_json().unwrap(), replay.to_json().unwrap());
    assert_eq!(world.cinema_show(a), replay.cinema_show(a));
    assert!(!exited.is_empty());
    assert!(!ate.is_empty(), "intermission refreshment");
    let reseated = attendees(&world)
        .iter()
        .filter(|r| r.seated_at == r.assigned_seat)
        .count();
    assert!(
        reseated >= 6,
        "audience returned after intermission: {reseated}"
    );
    json!({"seed":seed,"building":building.id,"street_steps":access.street_to_door.len()-1,"seat_fixtures":[halls[0].seats.len(),halls[1].seats.len()],
      "seated_per_hall":[6,6],"inner_row_traversals":row_steps.len(),"projectionists":projectionists.len(),
      "intermission_off_seat":exited.len(),"patrons_who_ate":ate.len(),"reseated":reseated,"cold_resume_ticks":224,"tick":world.inhabitant_tick()})
}
