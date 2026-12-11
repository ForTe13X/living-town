use super::*;
use crate::lodging_path::Graph;
use std::cmp::Reverse;
pub(super) struct Route {
    pub lobby: At,
    pub desk: Point,
    pub suite: HotelGuest,
    pub bed: At,
    pub bath: At,
    pub lobby_leg: Vec<At>,
    pub dining_leg: Vec<At>,
    pub service: Option<GradeVisit>,
    pub guest_leg: Vec<At>,
    pub bath_leg: Vec<At>,
    pub balcony_leg: Vec<At>,
}

pub(super) struct GradeVisit {
    pub legs: [Vec<At>; 5],
    pub fixtures: [Point; 3],
}

// Follow the public arrival and the working side of the restaurant. A fixture's
// adjacent floor must actually be reached without cutting through a counter.
fn grade_visit(public: &Graph, site: HotelSite, seed: u64, lobby: At) -> Option<GradeVisit> {
    use HotelSpace::{Bar, Dining, Hall, Kitchen, Lobby, Staff, Storage};
    let floor = public.stack.floor(0)?;
    let space = |p| site.space_at(seed, p, 0);
    let mut portals = BTreeSet::new();
    let mut service_doors = Vec::new();
    for edge in &floor.edges {
        let Kind::Door { anchor } = edge.kind else {
            continue;
        };
        let (Some(a), Some(b)) = (space(edge.a), space(edge.b)) else {
            continue;
        };
        let pair = (a, b);
        if matches!(pair, (Kitchen, Hall | Staff | Storage)) {
            service_doors.push((edge.a, edge.b));
        }
        if matches!(pair, (Hall | Staff | Storage, Kitchen)) {
            service_doors.push((edge.b, edge.a));
        }
        if matches!(
            pair,
            (Lobby, Bar | Dining | Hall)
                | (Bar | Dining | Hall, Lobby)
                | (Dining, Kitchen)
                | (Kitchen, Dining | Hall | Staff | Storage)
                | (Hall | Staff | Storage, Kitchen)
        ) {
            portals.insert(at(anchor, 0));
        }
    }
    let mut graph = Graph::new(public.stack, portals);
    graph.stairs.clear();
    let approach = |start: At, area, role| {
        let mut candidates = Vec::new();
        for prop in floor
            .props
            .iter()
            .filter(|p| p.role == role && space(p.point) == Some(area))
        {
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let p = offset(prop.point, dx, dy);
                if space(p) == Some(area)
                    && !graph.furnishings.contains(&at(p, 0))
                    && floor.cell(p).is_some_and(|c| c.walkable())
                    && floor.edge_between(p, prop.point).is_none()
                {
                    let facing = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(prop.facing)];
                    let range = area == Kitchen
                        && site.kitchen_station(prop.point)
                            != Some(worldgen::hotel::HotelKitchenStation::Range);
                    candidates.push((
                        range,
                        area != Dining && (dx, dy) != facing,
                        manhattan(p, start.point),
                        prop.point,
                        p,
                    ));
                }
            }
        }
        candidates.sort_unstable();
        candidates
            .into_iter()
            .find_map(|(_, _, _, fixture, p)| Some((graph.route(start, at(p, 0))?, fixture)))
    };
    let (bar, bar_fixture) = approach(lobby, Bar, PropRole::Counter)?;
    let (dining, table) = approach(*bar.last()?, Dining, PropRole::Table)?;
    let (kitchen, line) = approach(*dining.last()?, Kitchen, PropRole::Counter)?;
    let work = *kitchen.last()?;
    service_doors.sort_by_key(|&(inside, outside)| (manhattan(work.point, inside), outside));
    let (service, returning) = service_doors.into_iter().find_map(|(inside, outside)| {
        let mut path = graph.route(work, at(inside, 0))?;
        path.push(at(outside, 0));
        let returning = graph.route(at(outside, 0), lobby)?;
        Some((path, returning))
    })?;
    Some(GradeVisit {
        legs: [bar, dining, kitchen, service, returning],
        fixtures: [bar_fixture, table, line],
    })
}
pub(super) fn select(plan: &BuildingPlan, site: HotelSite, seed: u64) -> Option<Route> {
    let stack = plan.resolved_storeys.as_deref()?;
    let ground = stack.floor(0)?;
    let gates: BTreeSet<_> = stack
        .floors
        .iter()
        .flat_map(|floor| {
            site.public_gates(seed, floor.level)
                .into_iter()
                .filter_map(|(a, b)| {
                    if let Kind::Door { anchor } = floor.edge_between(a, b)?.kind {
                        Some(at(anchor, floor.level))
                    } else {
                        None
                    }
                })
        })
        .collect();
    let public = Graph::new(stack, gates.clone());
    let entry = at(plan.door, 0);
    let stand = |level: i8, space: HotelSpace, near: Point| {
        let f = stack.floor(level)?;
        f.cells
            .iter()
            .filter(|c| {
                c.kind.walkable()
                    && site.space_at(seed, c.point, level) == Some(space)
                    && !public.furnishings.contains(&at(c.point, level))
            })
            .min_by_key(|c| (manhattan(c.point, near), c.point))
            .map(|c| at(c.point, level))
    };
    let desk = ground
        .props
        .iter()
        .filter(|p| site.space_at(seed, p.point, 0) == Some(HotelSpace::Lobby))
        .min_by_key(|p| (p.role != PropRole::Counter, manhattan(p.point, plan.door)))
        .map_or(plan.door, |p| p.point);
    let (lobby, lobby_leg) = stand(0, HotelSpace::Lobby, desk)
        .and_then(|p| Some((p, public.route(entry, p)?)))
        .unwrap_or((entry, vec![entry]));
    let service = if site.version > worldgen::regional::HOTEL_REGION_GENERATOR_VERSION {
        Some(grade_visit(&public, site, seed, lobby)?)
    } else {
        None
    };
    let dining_leg = if service.is_some() {
        Vec::new()
    } else {
        ground
            .edges
            .iter()
            .filter_map(|e| {
                let Kind::Door { anchor } = e.kind else {
                    return None;
                };
                let (a, b) = (site.space_at(seed, e.a, 0), site.space_at(seed, e.b, 0));
                let food = if a == Some(HotelSpace::Dining) && b == Some(HotelSpace::Lobby) {
                    e.a
                } else if b == Some(HotelSpace::Dining) && a == Some(HotelSpace::Lobby) {
                    e.b
                } else {
                    return None;
                };
                let mut allowed = gates.clone();
                allowed.insert(at(anchor, 0));
                let table = ground
                    .props
                    .iter()
                    .filter(|p| {
                        p.role == PropRole::Table
                            && site.space_at(seed, p.point, 0) == Some(HotelSpace::Dining)
                    })
                    .min_by_key(|p| manhattan(p.point, food))
                    .map_or(food, |p| p.point);
                let dest = stand(0, HotelSpace::Dining, table)?;
                Graph::new(stack, allowed).route(lobby, dest)
            })
            .min_by_key(|path| path.len())?
    };
    let mut suites: Vec<_> = stack
        .floors
        .iter()
        .flat_map(|floor| site.terrace_rooms(seed, floor.level))
        .collect();
    // Visit the highest accessible balcony floor, preferring a third latch the guest can operate.
    suites.sort_by_key(|g| {
        (
            Reverse(g.level),
            !g.terrace_door
                .and_then(|(a, _)| site.private_latch(seed, at(a, g.level)))
                .is_some_and(|(_, locked)| locked),
            manhattan(g.entrance, plan.door),
            g.index,
        )
    });
    for suite in suites {
        let top = suite.level;
        let floor = stack.floor(top)?;
        let threshold = at(suite.entrance, top);
        if [threshold, at(suite.bath_door, top)]
            .into_iter()
            .any(|p| site.private_latch(seed, p).is_none_or(|(_, locked)| locked))
        {
            continue;
        }
        let Some((inside, outside)) = suite.terrace_door else {
            continue;
        };
        let mut permitted = gates.clone();
        permitted.extend([threshold, at(suite.bath_door, top), at(inside, top)]);
        let graph = Graph::new(stack, permitted);
        let Some(cot) = floor.props.iter().find(|p| {
            p.role == PropRole::Cot
                && site.space_at(seed, p.point, top)
                    == Some(HotelSpace::Guest { index: suite.index })
        }) else {
            continue;
        };
        let Some(bed) = stand(top, HotelSpace::Guest { index: suite.index }, cot.point) else {
            continue;
        };
        let Some(bath) = stand(
            top,
            HotelSpace::Bath { index: suite.index },
            suite.bath_door,
        ) else {
            continue;
        };
        let Some(guest_leg) = graph.route(lobby, bed) else {
            continue;
        };
        let Some(bath_leg) = graph.route(bed, bath) else {
            continue;
        };
        let rail = floor
            .cells
            .iter()
            .filter(|c| {
                site.space_at(seed, c.point, top)
                    == Some(HotelSpace::Balcony { index: suite.index })
                    && [(1, 0), (0, 1), (-1, 0), (0, -1)]
                        .into_iter()
                        .any(|(x, y)| floor.cell(offset(c.point, x, y)).is_none())
            })
            .min_by_key(|c| (manhattan(c.point, outside), c.point))
            .map(|c| at(c.point, top));
        let Some(balcony_leg) = rail.and_then(|p| graph.route(bath, p)) else {
            continue;
        };
        let crossed=guest_leg.windows(2).filter(|w| w[0].level==w[1].level && stack.floor(w[0].level).and_then(|f|f.edge_between(w[0].point,w[1].point)).is_some_and(|e|matches!(e.kind,Kind::Door{anchor} if gates.contains(&at(anchor,w[0].level))))).count();
        if crossed == 2 {
            return Some(Route {
                lobby,
                desk,
                suite,
                bed,
                bath,
                lobby_leg,
                dining_leg,
                service,
                guest_leg,
                bath_leg,
                balcony_leg,
            });
        }
    }
    None
}
