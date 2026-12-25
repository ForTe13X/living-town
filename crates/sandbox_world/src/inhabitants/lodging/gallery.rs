//! The gallery attendant shares the grade linen reserve with the motor court.
use super::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
struct Passage {
    at: StoreyPosition,
    door: Option<StoreyPosition>,
    facing: u8,
}

#[derive(Debug)]
pub(super) struct GallerySupply {
    pub(super) shelf: StoreyPosition,
    pub(super) stands: Vec<Point>,
    pub(super) rest: Vec<Point>,
    links: BTreeMap<StoreyPosition, Vec<Passage>>,
}

impl GallerySupply {
    pub(super) fn build(
        building: &BuildingPlan,
        floor: &FloorPlan,
        world: &Sandbox,
    ) -> Option<Self> {
        if floor.level != 1
            || building.kind != worldgen::BuildingKind::Motel
            || !world.is_gallery_motel(building.id)
        {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let motel = region.motel_building_on(building.id, 0)?;
        let gallery = motel.gallery()?;
        let grade = motel.floor_on(0)?;
        let store = guest_rooms(building, 0).iter().find_map(|r| r.service)?;
        let at = |point, level| StoreyPosition { point, level };
        let mut links = BTreeMap::new();
        for f in [grade, floor] {
            // Staff use the grade service rooms and public court. Other guests' bedrooms
            // and bathrooms are never through routes to a flight.
            let grade_private: BTreeSet<_> = guest_rooms(building, 0)
                .iter()
                .flat_map(|r| [r.entrance, r.bath_door])
                .collect();
            let solids: BTreeSet<_> = f.props.iter().map(|p| p.point).collect();
            let mut cells: BTreeSet<_> = f
                .cells
                .iter()
                .filter(|c| c.kind.walkable() && !solids.contains(&c.point))
                .filter(|c| {
                    f.level != 0
                        || !(grade_private.contains(&c.point)
                            || matches!(
                                c.kind,
                                FloorCellKind::Room(
                                    worldgen::RoomKind::Bath | worldgen::RoomKind::Rest
                                )
                            ))
                })
                .map(|c| c.point)
                .collect();
            if f.level == 0 {
                let (min, max) = motel.site.bounds();
                for y in min.y - 1..=max.y {
                    for x in min.x - 1..=max.x {
                        let p = Point::new(x, y);
                        if f.cell(p).is_none() && motel.paving_at(p).is_some() {
                            cells.insert(p);
                        }
                    }
                }
            }
            for &from in &cells {
                let mut next = Vec::with_capacity(4);
                for facing in 0..4 {
                    let p = offset(from, facing);
                    if !cells.contains(&p) {
                        continue;
                    }
                    let door = match f.edge_between(from, p).map(|e| e.kind) {
                        Some(FloorEdgeKind::Door { anchor }) => Some(at(anchor, f.level)),
                        Some(_) => continue,
                        None => (f.cell(p) == Some(FloorCellKind::Door)).then_some(at(p, f.level)),
                    };
                    next.push(Passage {
                        at: at(p, f.level),
                        door,
                        facing,
                    });
                }
                links.insert(at(from, f.level), next);
            }
        }
        for flight in &gallery.stairs {
            for (a, b) in [(flight.lower, flight.upper), (flight.upper, flight.lower)] {
                if !links.contains_key(&b) {
                    continue;
                }
                let dx = b.point.x - a.point.x;
                let dy = b.point.y - a.point.y;
                let facing = if dx > 0 {
                    1
                } else if dx < 0 {
                    3
                } else if dy > 0 {
                    2
                } else {
                    0
                };
                if let Some(edges) = links.get_mut(&a) {
                    edges.push(Passage {
                        at: b,
                        door: None,
                        facing,
                    });
                }
            }
        }
        let stands: Vec<_> = (0..4)
            .map(|n| offset(store.point, (store.facing + n) % 4))
            .filter(|&p| {
                links.contains_key(&at(p, 0))
                    && matches!(grade.cell(p), Some(FloorCellKind::Room(_)))
                    && grade.edge_between(store.point, p).is_none()
            })
            .collect();
        let front = *stands.first()?;
        let mut rest: Vec<_> = links
            .keys()
            .filter(|p| {
                p.level == 0
                    && matches!(grade.cell(p.point), Some(FloorCellKind::Room(_)))
                    && !stands.contains(&p.point)
                    && dist(front, p.point) <= 3
            })
            .map(|p| p.point)
            .collect();
        if rest.is_empty() {
            rest.push(front);
        }
        Some(Self {
            shelf: at(store.point, 0),
            stands,
            rest,
            links,
        })
    }

    pub(super) fn contains(&self, at: StoreyPosition) -> bool {
        self.links.contains_key(&at)
    }

    pub(super) fn travel(
        &self,
        world: &mut Sandbox,
        p: &mut Person,
        occupied: &crate::inhabitants::OccupiedGrid,
        home: &HotelFloor,
        suite: Point,
        destination: (i8, &[Point]),
    ) -> bool {
        let (level, goals) = destination;
        let start = p.at(home.key);
        let goal = |at: StoreyPosition| at.level == level && goals.contains(&at.point);
        if goal(start) {
            return true;
        }
        let player = StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        };
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, None)]);
        while let Some((from, first)) = queue.pop_front() {
            for &edge in self.links.get(&from).into_iter().flatten() {
                let to = edge.at;
                if seen.contains(&to)
                    || to == player
                    || occupied.contains(&to)
                    || (to.level == home.key.level
                        && home.bedrooms.get(&to.point).is_some_and(|r| *r != suite))
                {
                    continue;
                }
                if let Some(door) = edge.door
                    && door.level == home.key.level
                    && home.private.contains(&door.point)
                    && (door.point != suite
                        || (!world.door_open_at(door)
                            && home.initial_locks.contains(&door.point)
                                ^ world.changed_door_locks.contains(&door)))
                {
                    continue;
                }
                seen.insert(to);
                let step = first.unwrap_or(edge);
                if goal(to) {
                    p.facing = step.facing;
                    if let Some(door) = step.door
                        && !world.door_open_at(door)
                    {
                        if door.level == 0 {
                            world.opened_doors.insert(door.point);
                        } else {
                            world.opened_storey_doors.insert(door);
                        }
                        world.bump_scenery_revision();
                        world.update_hall_sight(true);
                        p.activity = Activity::Working;
                    } else {
                        p.point = step.at.point;
                        p.away_level = (step.at.level != home.key.level).then_some(step.at.level);
                        p.activity = Activity::Walking;
                    }
                    return false;
                }
                queue.push_back((to, Some(step)));
            }
        }
        p.activity = Activity::Waiting;
        false
    }
}
