use super::*;
use crate::lodging_path::Graph;
use worldgen::storeys::{BuildingStoreys, FloorPlan};

pub(super) struct Itinerary {
    pub guest: HotelGuest,
    pub bed: At,
    pub window: (Point, Point),
    pub alternate: (Point, Point),
    pub stops: VecDeque<Stop>,
}
fn near_fixture(
    site: HallHotelSite,
    seed: u64,
    graph: &Graph<'_>,
    start: At,
    room: Space,
    level: i8,
    role: PropRole,
) -> Option<(Vec<At>, Point)> {
    let floor = graph.stack.floor(level)?;
    let mut candidates = Vec::new();
    for prop in floor
        .props
        .iter()
        .filter(|p| p.role == role && site.space_at(seed, p.point, level) == Some(room))
    {
        for (i, (x, y)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
            let q = offset(prop.point, x, y);
            if floor.cell(q).is_some_and(|c| c.walkable())
                && site.space_at(seed, q, level) == Some(room)
                && !graph.furnishings.contains(&at(q, level))
                && floor.edge_between(q, prop.point).is_none()
            {
                let range = room == Space::Kitchen
                    && site.kitchen_station(prop.point)
                        != Some(worldgen::hotel::HotelKitchenStation::Range);
                candidates.push((
                    range,
                    i != usize::from(prop.facing),
                    manhattan(q, start.point),
                    q,
                    prop.point,
                ));
            }
        }
    }
    candidates.sort_unstable();
    candidates
        .into_iter()
        .find_map(|(_, _, _, q, p)| Some((graph.route(start, at(q, level))?, p)))
}
fn anchor(f: &FloorPlan, a: Point, b: Point) -> Option<Point> {
    match f.edge_between(a, b)?.kind {
        Kind::Door { anchor } => Some(anchor),
        _ => None,
    }
}
fn append(steps: &mut VecDeque<Stop>, stack: &BuildingStoreys, nodes: &[At], landing: bool) {
    let mut batch = VecDeque::new();
    let flush = |steps: &mut VecDeque<Stop>, batch: &mut VecDeque<At>| {
        if !batch.is_empty() {
            steps.push_back(Stop::Walk(std::mem::take(batch)));
        }
    };
    for p in nodes.windows(2) {
        let (a, b) = (p[0], p[1]);
        if a.level != b.level {
            flush(steps, &mut batch);
            steps.push_back(Stop::Flight(a, b));
            if landing && b.level == 1 {
                steps.push_back(Stop::Frame(Frame::Landing, None));
            }
            continue;
        }
        if let Some(key) = stack
            .floor(a.level)
            .and_then(|f| anchor(f, a.point, b.point))
        {
            flush(steps, &mut batch);
            steps.push_back(Stop::Pass(a, b, at(key, a.level)));
        }
        batch.push_back(b);
    }
    flush(steps, &mut batch);
}
pub(super) fn select(seed: u64, b: &HallHotelBuilding) -> Option<Itinerary> {
    let site = b.site;
    let plan = b.plan();
    let stack = plan.resolved_storeys.as_deref()?;
    let mut steps = VecDeque::new();
    let grade = stack.floor(0)?;
    let street: Vec<_> = b.street_to_lobby().map(|p| at(p, 0)).collect();
    let entry = at(site.entrance, 0);
    if street.last() != Some(&entry) {
        return None;
    }
    steps.push_back(Stop::Frame(Frame::Street, None));
    append(&mut steps, stack, &street, false);
    let entries = site.exterior_doors(seed);
    let public = Graph::new(stack, BTreeSet::new());
    let mut service = BTreeSet::new();
    for e in &grade.edges {
        if let Kind::Door { anchor } = e.kind
            && site.space_at(seed, e.a, 0).is_some()
            && site.space_at(seed, e.b, 0).is_some()
            && site.private_latch(seed, at(anchor, 0)).is_none()
        {
            service.insert(at(anchor, 0));
        }
    }
    let grade_graph = Graph::new(stack, service);
    let mut here = entry;
    // Let the player enter the grade hall before looking toward its stair or public counter.
    let hall = grade
        .cells
        .iter()
        .filter(|c| {
            site.space_at(seed, c.point, 0) == Some(Space::Hall)
                && manhattan(c.point, site.entrance) >= 3
                && c.kind.walkable()
                && !public.furnishings.contains(&at(c.point, 0))
        })
        .min_by_key(|c| (manhattan(c.point, site.entrance), c.point))?;
    let hall = at(hall.point, 0);
    append(&mut steps, stack, &public.route(here, hall)?, false);
    here = hall;
    steps.push_back(Stop::Frame(Frame::Hall, None));
    if site.program == Program::Dining34 {
        for (space, role, shot) in [
            (Space::Dining, PropRole::Table, Frame::Dining),
            (Space::Kitchen, PropRole::Counter, Frame::Kitchen),
        ] {
            let (leg, fixture) = near_fixture(site, seed, &grade_graph, here, space, 0, role)?;
            here = *leg.last()?;
            append(&mut steps, stack, &leg, false);
            steps.push_back(Stop::Frame(shot, Some(fixture)));
        }
        append(&mut steps, stack, &grade_graph.route(here, hall)?, false);
        here = hall;
    }
    let mut guests = site.guest_rooms(seed, 2);
    guests.sort_by_key(|g| (manhattan(g.outside, here.point), g.index));
    for guest in guests {
        let z = guest.level;
        let door = at(guest.entrance, z);
        let bath_key = at(guest.bath_door, z);
        if [door, bath_key]
            .into_iter()
            .any(|k| site.private_latch(seed, k) != Some((k.point, false)))
        {
            continue;
        }
        let Some(up) = public.route(here, at(guest.outside, z)) else {
            continue;
        };
        let graph = Graph::new(stack, BTreeSet::from([door, bath_key]));
        let Some((bed_leg, cot)) = near_fixture(
            site,
            seed,
            &graph,
            door,
            Space::Guest { index: guest.index },
            z,
            PropRole::Cot,
        ) else {
            continue;
        };
        let bed = *bed_leg.last()?;
        let bath = at(guest.bath_door, z);
        let Some(bath_leg) = graph.route(bed, bath) else {
            continue;
        };
        let Some(back) = graph.route(bath, bed) else {
            continue;
        };
        let mut alternates: Vec<_> = entries
            .iter()
            .copied()
            .filter(|&(p, _)| p != site.entrance && site.space_at(seed, p, 0) == Some(Space::Hall))
            .collect();
        alternates.sort_by_key(|&(p, _)| std::cmp::Reverse((manhattan(site.entrance, p), p)));
        let outside_suite = at(guest.outside, z);
        let bath_approach = at(guest.bath_approach, z);
        let Some(to_closed_bath) = graph.route(bed, bath_approach) else {
            continue;
        };
        let Some(to_outside_suite) = graph.route(bath_approach, outside_suite) else {
            continue;
        };
        let Some((alternate, exit)) = alternates
            .into_iter()
            .find_map(|pair| Some((pair, public.route(outside_suite, at(pair.0, 0))?)))
        else {
            continue;
        };
        let floor = stack.floor(z)?;
        let mut windows: Vec<_> = floor
            .edges
            .iter()
            .filter(|e| e.kind == Kind::Window)
            .flat_map(|e| [(e.a, e.b), (e.b, e.a)])
            .filter(|&(a, b)| {
                site.space_at(seed, a, z) == Some(Space::Guest { index: guest.index })
                    && floor.cell(b).is_none()
            })
            .collect();
        windows.sort_by_key(|&(a, b)| (std::cmp::Reverse(manhattan(a, door.point)), b));
        let Some(((win, outside), win_leg, back_to_bed)) =
            windows.into_iter().find_map(|(w, o)| {
                std::iter::once(w)
                    .chain([(1, 0), (0, 1), (-1, 0), (0, -1)].map(|(x, y)| offset(w, x, y)))
                    .filter(|&p| {
                        site.space_at(seed, p, z) == Some(Space::Guest { index: guest.index })
                            && !graph.furnishings.contains(&at(p, z))
                    })
                    .find_map(|p| {
                        Some((
                            (w, o),
                            graph.route(bed, at(p, z))?,
                            graph.route(at(p, z), bed)?,
                        ))
                    })
            })
        else {
            continue;
        };
        append(&mut steps, stack, &up, true);
        steps.push_back(Stop::Frame(Frame::Gallery, Some(guest.entrance)));
        for phase in 0..4 {
            steps.push_back(Stop::Sight(phase));
        }
        append(&mut steps, stack, &[at(guest.outside, z), door], false);
        steps.push_back(Stop::Secure(door, at(guest.outside, z)));
        steps.push_back(Stop::Frame(Frame::WindowFar, Some(outside)));
        append(&mut steps, stack, &bed_leg, false);
        steps.push_back(Stop::Frame(Frame::Bed, Some(cot)));
        append(&mut steps, stack, &win_leg, false);
        steps.push_back(Stop::Frame(Frame::WindowNear, Some(outside)));
        append(&mut steps, stack, &back_to_bed, false);
        append(&mut steps, stack, &bath_leg, false);
        steps.push_back(Stop::Frame(Frame::Bath, None));
        append(&mut steps, stack, &back, false);

        steps.push_back(Stop::Save);
        steps.push_back(Stop::Frame(Frame::Restored, Some(cot)));
        append(&mut steps, stack, &to_closed_bath, false);
        steps.push_back(Stop::CloseBath);
        append(&mut steps, stack, &to_outside_suite, false);
        steps.push_back(Stop::CloseSuite);
        steps.push_back(Stop::DoorwaySave);
        append(&mut steps, stack, &exit, false);
        append(
            &mut steps,
            stack,
            &[at(alternate.0, 0), at(alternate.1, 0)],
            false,
        );
        steps.push_back(Stop::Frame(Frame::Exit, Some(alternate.0)));
        steps.push_back(Stop::Outside);
        steps.push_back(Stop::Frame(Frame::Return, None));
        steps.push_back(Stop::Finish);
        return Some(Itinerary {
            guest,
            bed,
            window: (win, outside),
            alternate,
            stops: steps,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_hotel_programs_have_a_public_stair_and_an_independently_entered_bath() {
        let seed = 42;
        let region = RegionalWorld::new(seed).unwrap();
        for program in [Program::Compact32, Program::Dining34] {
            let parcel = region.first_hall_hotel(program).unwrap();
            let route = select(seed, parcel).unwrap();
            let g = route.guest;
            let stops = route.stops;
            assert_eq!(g.level, 2);
            assert_eq!(
                parcel.site.space_at(seed, route.bed.point, 2),
                Some(Space::Guest { index: g.index })
            );
            assert_ne!(route.alternate.0, parcel.site.entrance);
            let flights: Vec<_> = stops
                .iter()
                .filter_map(|s| match s {
                    Stop::Flight(a, b) => Some((a.level, b.level)),
                    _ => None,
                })
                .collect();
            assert_eq!(flights, [(0, 1), (1, 2), (2, 1), (1, 0)]);
            let photos: Vec<_> = stops
                .iter()
                .filter_map(|s| match s {
                    Stop::Frame(frame, _) => Some(*frame),
                    _ => None,
                })
                .collect();
            assert!(photos.contains(&Frame::Bath) && photos.contains(&Frame::WindowNear));
            assert_eq!(
                photos.contains(&Frame::Kitchen),
                program == Program::Dining34
            );
        }
    }
}
