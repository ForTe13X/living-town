//! Walk two regional versions from the public road to the same camera square.
use super::{
    indoor_walk::{path_to, paths},
    venue_walk,
};
use sandbox_world::{Sandbox, inhabitants::Activity, stock::ItemStack};
use serde_json::{Value, json};
use std::{collections::BTreeSet, error::Error};
use worldgen::{
    BuildingPlan, Point,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        seating::{SeatForm, SeatingGroup, seating_groups},
    },
    regional::{RegionalWorld, SEATING_GROUP_REGION_GENERATOR_VERSION as FITTED},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition, plan_building},
};

type Failure = Box<dyn Error>;
fn distance(p: Point, q: Point) -> u32 {
    p.x.abs_diff(q.x) + p.y.abs_diff(q.y)
}
fn line(start: Point, end: Point) -> Vec<Point> {
    let (dx, dy) = ((end.x - start.x).signum(), (end.y - start.y).signum());
    assert!(dx == 0 || dy == 0);
    (0..=distance(start, end) as i32)
        .map(|i| Point::new(start.x + i * dx, start.y + i * dy))
        .collect()
}
struct Site {
    door: Point,
    street: Point,
    group: SeatingGroup,
    backed: bool,
    room: BTreeSet<Point>,
}
fn select(region: &RegionalWorld, suite: bool) -> Option<Site> {
    let level = i8::from(suite);
    let mut best = None;
    let mut consider = |b: &BuildingPlan, street| {
        let floors = plan_building(b);
        let Some(f) = floors.floor(level) else { return };
        let marks = room_dressings(region.seed(), FITTED, b, f);
        for g in seating_groups(region.seed(), FITTED, b, f) {
            if g.side_table.is_none() || g.form != SeatForm::Sofa {
                continue;
            }
            let backed = marks.iter().any(|m| {
                m.kind == DressingKind::Painting
                    && g.seats.contains(&m.anchor)
                    && m.facing == (g.facing + 2) % 4
            });
            let score = (
                !matches!(g.facing, 1 | 2),
                !backed,
                !g.has_lamp(),
                b.door,
                g.seats[0],
            );
            if best.as_ref().is_none_or(|(current, _)| score < *current) {
                let room = f.room_region(g.seats[0], |_| true);
                best = Some((
                    score,
                    Site {
                        door: b.door,
                        street,
                        group: g,
                        backed,
                        room,
                    },
                ));
            }
        }
    };
    if suite {
        for t in region.studio_transfers().take(12) {
            consider(&t.receiver.build_plan(region.seed()), t.receiver.street);
        }
    } else {
        for site in region.fringe_sites().iter().take(192) {
            if let Some(b) = region.fringe_house_plan(site.id) {
                consider(&b, site.access);
            }
        }
    }
    best.map(|(_, site)| site)
}
fn go(w: &mut Sandbox, f: &FloorPlan, p: Point) -> Result<(), Failure> {
    for _ in 0..128 {
        let map = paths(w, f);
        if map.contains_key(&p) {
            venue_walk::follow(w, &path_to(&map, p));
            return Ok(());
        }
        w.advance_inhabitants();
    }
    Err(format!("no walk from {:?} to {p:?}", w.player()).into())
}
fn enter(
    region: RegionalWorld,
    site: &Site,
    suite: bool,
    mut save: impl FnMut(&Sandbox),
) -> Result<(Sandbox, FloorPlan), Failure> {
    let route = line(site.street, site.door);
    let mut world = Sandbox::from_region_at(region, site.street).ok_or("no public street")?;
    let i = route.len().saturating_sub(5).max(1);
    venue_walk::follow(&mut world, &route[1..i]);
    save(&world);
    venue_walk::follow(&mut world, &route[i..]);
    let plan = world
        .active_building_plan()
        .ok_or("no interior at street entrance")?;
    assert_eq!(plan.id, site.door);
    let storeys = plan_building(plan);
    let grade = storeys.floor(0).ok_or("missing ground floor")?;
    if suite {
        let reachable = paths(&world, grade);
        let lower = storeys
            .stairs
            .iter()
            .find(|s| {
                s.lower.level == 0 && s.upper.level == 1 && reachable.contains_key(&s.lower.point)
            })
            .ok_or("no reachable upper stair")?
            .lower;
        venue_walk::follow(&mut world, &path_to(&reachable, lower.point));
        assert!(world.use_stairs(true));
    }
    Ok((
        world,
        storeys
            .floor(i8::from(suite))
            .ok_or("no visited storey")?
            .clone(),
    ))
}
/// Choose a stand that leaves the entrance to each cushion free in both worlds.
fn same_view(
    a: &Sandbox,
    b: &Sandbox,
    old: &FloorPlan,
    new: &FloorPlan,
    site: &Site,
) -> Result<Point, Failure> {
    let before = paths(a, old);
    let after = paths(b, new);
    let group = &site.group;
    let seated = group.seats[0];
    let desired = Point::new(seated.x + 2, seated.y + 2);
    let front: Vec<_> = group
        .seats
        .iter()
        .map(|p| venue_walk::adjacent(*p)[group.facing as usize])
        .collect();
    site.room
        .iter()
        .copied()
        .filter(|p| {
            !front.contains(p)
                && before.contains_key(p)
                && after.contains_key(p)
                && matches!(old.cell(*p), Some(FloorCellKind::Room(_)))
        })
        .min_by_key(|p| (distance(*p, desired), distance(*p, seated), *p))
        .ok_or_else(|| "no shared living-room viewpoint".into())
}
fn cabinet(
    world: &mut Sandbox,
    floor: &FloorPlan,
    table: StoreyPosition,
) -> Result<Value, Failure> {
    let map = paths(world, floor);
    let stand = venue_walk::adjacent(table.point)
        .into_iter()
        .filter(|p| map.contains_key(p) && floor.edge_between(*p, table.point).is_none())
        .min_by_key(|p| distance(*p, world.player()))
        .ok_or("no free side of cabinet")?;
    go(world, floor, stand)?;
    let content = |w: &Sandbox| w.stock_within_reach().into_iter().find(|b| b.at == table);
    let bin = content(world).ok_or("fitted cabinet missing from reachable stock")?;
    let stack = bin.stacks.first().ok_or("cabinet unexpectedly empty")?;
    let pocket = world.inventory();
    let count = |items: &[ItemStack]| {
        items
            .iter()
            .find(|s| s.item == stack.item)
            .map_or(0, |s| s.quantity)
    };
    assert!(world.take_item(table, stack.item));
    assert_eq!(count(&world.inventory()), count(&pocket) + 1);
    assert_eq!(count(&content(world).unwrap().stacks), stack.quantity - 1);
    let state = world.to_json()?;
    let mut cold = Sandbox::from_json(&state)?;
    assert_eq!(cold.to_json()?, state);
    assert_eq!(cold.inventory(), world.inventory());
    assert!(cold.put_item(table, stack.item));
    assert_eq!(content(&cold), Some(bin.clone()));
    assert_eq!(cold.inventory(), pocket);
    *world = cold;
    Ok(json!({"at":table,"stand":stand,"item":stack.item,"quantity":stack.quantity}))
}
pub fn visit(
    seed: u64,
    suite: bool,
    mut save: impl FnMut(u32, &str, &Sandbox),
) -> Result<Value, Failure> {
    let new = RegionalWorld::with_version(seed, FITTED).ok_or("unknown generator")?;
    let site = select(&new, suite).ok_or("no fitted lounge")?;
    let level = i8::from(suite);
    let old = RegionalWorld::with_version(seed, FITTED - 1).ok_or("unknown archive")?;
    let (mut a, old) = enter(old, &site, suite, |w| save(FITTED - 1, "approach", w))?;
    let (mut b, new) = enter(new, &site, suite, |w| save(FITTED, "approach", w))?;
    let stand = same_view(&a, &b, &old, &new, &site)?;
    go(&mut a, &old, stand)?;
    go(&mut b, &new, stand)?;
    a.advance_inhabitants();
    b.advance_inhabitants();
    assert_eq!(a.player(), b.player());
    if suite {
        assert!(a.occupied_dwelling().is_some() && b.occupied_dwelling().is_some());
    }
    save(FITTED - 1, "overview", &a);
    save(FITTED, "overview", &b);
    let table = StoreyPosition {
        level,
        point: site.group.side_table.unwrap(),
    };
    let transfer = cabinet(&mut b, &new, table)?;
    save(FITTED, "cabinet", &b);
    go(&mut b, &new, stand)?;
    let residents = b.inhabitants();
    assert!(!residents.is_empty());
    let mut rest = None;
    for _ in 0..512 {
        b.advance_inhabitants();
        if let Some(person) = b.inhabitants().into_iter().find(|n| {
            n.occupation == "Resident"
                && n.seated_at
                    .is_some_and(|seat| seat == n.at && site.room.contains(&seat.point))
        }) {
            rest = Some(person);
            break;
        }
    }
    let person = rest.ok_or_else(|| {
        format!(
            "resident never used real seating in {:?} at {:?}",
            site.door, stand
        )
    })?;
    let seat = person.seated_at.unwrap();
    let chair = new
        .props
        .iter()
        .find(|p| p.point == seat.point && p.role == worldgen::PropRole::Chair)
        .ok_or("invalid resting pose")?;
    assert_eq!(chair.facing, person.facing);
    assert_eq!(person.activity, Activity::Resting);
    assert!(!b.is_walkable(seat.point));
    save(FITTED, "seated", &b);
    let json = b.to_json()?;
    let mut cold = Sandbox::from_json(&json)?;
    assert_eq!(json, cold.to_json()?);
    let start = b.inhabitant_tick();
    while a.inhabitant_tick() < start {
        a.advance_inhabitants();
    }
    assert_eq!(a.player(), b.player());
    assert!(a.inhabitants().iter().all(|p| p.seated_at.is_none()));
    save(FITTED - 1, "rest-time", &a);
    let mut rose = None;
    for _ in 0..24 {
        b.advance_inhabitants();
        cold.advance_inhabitants();
        assert_eq!(b.inhabitants(), cold.inhabitants());
        assert_eq!(b.to_json()?, cold.to_json()?);
        let n = b
            .inhabitants()
            .into_iter()
            .find(|p| p.id == person.id)
            .ok_or("resident left private address")?;
        if rose.is_none() && n.seated_at.is_none() {
            save(FITTED, "after-rest", &b);
            assert_eq!(
                n.at.point,
                venue_walk::adjacent(seat.point)[usize::from(person.facing)]
            );
            assert!(!b.is_walkable(seat.point));
            rose = Some(b.inhabitant_tick());
        }
    }
    let rose = rose.ok_or("resident did not get up in the replay")?;
    Ok(
        json!({"seed":seed,"upper":suite,"public_steps":distance(site.street,site.door),"door":site.door,
        "level":level,"stand":stand,"form":format!("{:?}",site.group.form),"cushions":site.group.seats,
        "backed":site.backed,"lamp":site.group.has_lamp(),"rug":site.group.rug.is_some(),"variant":site.group.variant,
        "cabinet":transfer,"resident":person.id,"occupied":seat,"facing":person.facing,"seated_tick":start,"rose_tick":rose,"identical_ticks":24}),
    )
}
