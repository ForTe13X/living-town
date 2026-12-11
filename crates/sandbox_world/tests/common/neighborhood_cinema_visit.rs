use super::venue_walk::{adjacent, follow, route};
use sandbox_world::{
    Sandbox,
    stock::{ItemKind, ItemStack},
};
use serde_json::{Value, json};
use worldgen::{
    Point, PropRole, RoomKind, Terrain,
    regional::{RegionalWorld, venue::auditoriums},
    storeys::FloorPlan,
};

fn navigate(
    world: &mut Sandbox,
    floor: &FloorPlan,
    destinations: impl IntoIterator<Item = Point> + Clone,
) {
    for _ in 0..60 {
        if let Some(path) = destinations
            .clone()
            .into_iter()
            .filter_map(|point| route(world, floor, point))
            .min_by_key(Vec::len)
        {
            follow(world, &path);
            return;
        }
        world.advance_inhabitants();
    }
    panic!("cinema route unavailable from {:?}", world.player());
}

fn screening(world: &Sandbox, screen: Point) -> bool {
    world.cinema_show(screen).expect("fitted show").playing
}

pub fn visit(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let (building, hall) = region
        .public_venues()
        .find_map(|plan| {
            let [hall]: [_; 1] = auditoriums(plan)?.try_into().ok()?;
            Some((plan.clone(), hall))
        })
        .expect("generated urban neighborhood cinema");
    let [dx, dy] = hall.facing;
    let mut approach = vec![building.door];
    let road = (1..=16)
        .map(|n| Point::new(building.door.x - n * dx, building.door.y - n * dy))
        .find(|point| {
            if region.tile(*point).terrain == Terrain::Road {
                true
            } else {
                assert_eq!(region.tile(*point).terrain, Terrain::Pavement);
                approach.push(*point);
                false
            }
        })
        .expect("direct paved admission approach");
    let mut world = Sandbox::from_region_at(region, road).unwrap();
    checkpoint("street", &world);
    approach.reverse();
    follow(&mut world, &approach[..approach.len() - 1]);
    checkpoint("entrance", &world);
    follow(&mut world, &approach[approach.len() - 1..]);

    let floors = building.resolved_storeys.as_ref().unwrap();
    let grade = floors.floor(0).unwrap();
    let upper = floors.floor(1).unwrap();
    let stair = floors.stairs[0];
    assert_eq!(
        world.cinema_auditoriums(),
        Some(std::slice::from_ref(&hall))
    );
    let booth_stock = ItemKind::FilmCan;
    let ticket_item = ItemKind::AdmissionTicket;
    let ticket = world
        .active_stock()
        .into_iter()
        .find(|bin| {
            bin.room == RoomKind::Reading && bin.stacks.iter().any(|s| s.item == ticket_item)
        })
        .expect("stocked admissions");
    navigate(&mut world, grade, adjacent(ticket.at.point));
    checkpoint("foyer", &world);
    assert!(world.take_item(ticket.at, ticket_item));
    navigate(&mut world, grade, [hall.door]);
    let screen = hall.screen.point;
    let view = Point::new(screen.x - 2 * dx + 3 * dy, screen.y - 2 * dy - 3 * dx);
    navigate(&mut world, grade, [view]);
    for _ in 0..35 {
        world.advance_inhabitants();
    }
    let patrons = world.inhabitants();
    let actual_patrons = patrons
        .iter()
        .filter(|r| r.occupation == "Cinema patron")
        .count();
    let seated = patrons
        .iter()
        .filter(|r| {
            r.occupation == "Cinema patron"
                && r.seated_at
                    .is_some_and(|a| hall.seats.binary_search(&a.point).is_ok())
        })
        .count();
    assert_eq!(actual_patrons, 6);
    assert!(seated > 0, "seated audience in seed {seed}");
    assert!(screening(&world, screen));
    checkpoint("auditorium", &world);

    navigate(&mut world, grade, [stair.lower.point]);
    assert!(world.use_stairs(true));
    let prior_jobs = world
        .inhabitants()
        .into_iter()
        .find(|r| r.occupation == "Projectionist")
        .expect("projectionist works while the visitor is downstairs")
        .jobs;
    assert!(prior_jobs > 0);
    for _ in 0..25 {
        world.advance_inhabitants();
    }
    let operators = world
        .inhabitants()
        .into_iter()
        .filter(|r| r.occupation == "Projectionist")
        .collect::<Vec<_>>();
    assert_eq!(operators.len(), 1, "{operators:?}");
    assert_eq!(operators[0].assigned_projector, Some(hall.projector));
    assert!(operators[0].jobs > 0, "{operators:?}");
    let machine_sides = adjacent(hall.projector.point)
        .into_iter()
        .filter(|&p| {
            upper.cell(p) == Some(worldgen::storeys::FloorCellKind::Room(RoomKind::Staff))
                && upper.edge_between(p, hall.projector.point).is_none()
        })
        .collect::<Vec<_>>();
    navigate(&mut world, upper, machine_sides.clone());
    let print = world
        .stock_within_reach()
        .into_iter()
        .find(|b| b.at == hall.projector)
        .expect("real upstairs film container");
    assert_eq!(print.role, PropRole::FilmProjector);
    assert_eq!(print.capacity(), 1);
    assert_eq!(
        print.stacks,
        [ItemStack {
            item: booth_stock,
            quantity: 1
        }]
    );
    checkpoint("booth", &world);
    assert!(screening(&world, screen));
    assert!(world.take_item(hall.projector, booth_stock));
    assert!(!world.put_item(hall.projector, ticket_item));
    assert!(!screening(&world, screen));

    let saved = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&saved).unwrap();
    assert_eq!(cold.to_json().unwrap(), saved);
    assert_eq!(cold.inhabitants(), world.inhabitants());
    assert_eq!(cold.cinema_show(screen), world.cinema_show(screen));
    assert!(cold.inventory().iter().any(|s| s.item == booth_stock));
    checkpoint("unloaded-booth", &cold);
    navigate(&mut cold, upper, [stair.upper.point]);
    assert!(cold.use_stairs(false));
    navigate(&mut cold, grade, [view]);
    assert!(!screening(&cold, screen));
    checkpoint("dark-screen", &cold);

    navigate(&mut cold, grade, [stair.lower.point]);
    assert!(cold.use_stairs(true));
    navigate(&mut cold, upper, machine_sides);
    assert!(cold.put_item(hall.projector, booth_stock));
    assert!(screening(&cold, screen));
    checkpoint("loaded-booth", &cold);
    json!({
        "seed": seed,
        "building": building.id,
        "admission": ticket.at,
        "admission_units": ticket.stacks.iter().find(|s| s.item == ticket_item).unwrap().quantity,
        "admission_total": ticket.stacks.iter().map(|s| s.quantity).sum::<u16>(),
        "street_steps": approach.len(),
        "seats": hall.seats.len(),
        "seated_patrons": seated,
        "projectionist_jobs": operators[0].jobs,
        "projectionist_jobs_before_ascent": prior_jobs,
        "projector": hall.projector,
        "screen": hall.screen,
        "stair": [stair.lower, stair.upper],
    })
}
