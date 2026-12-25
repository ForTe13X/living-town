//! A private study fits the dead-end streetward end of the existing upper hall.
use super::{HighStreetAtlas, HighStreetSite};
use crate::{
    BuildingPlan, Point, PropSlot, RoomKind,
    furnishing::{
        activity::{
            ActivityDetail, ActivityDetailKind, ActivityFixture, ActivityGroup, ActivityKind,
            ActivityRole,
        },
        upper_home::{UpperProgram, UpperRoom, frontage},
    },
    regional::RegionalWorld,
    storeys::{DwellingPlan, FloorCellKind as Cell, FloorEdgeKind, FloorPlan, StoreyPosition},
    windows::{CurtainBay, exterior_face},
};
use std::collections::{BTreeSet, VecDeque};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const LEVEL: i8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HighStreetStudy {
    /// The existing lobby address owns the room on its second upper floor.
    pub building: Point,
    /// The unchanged entrance to the private flat.
    pub entrance: StoreyPosition,
    /// The internal door connecting the study to its flat.
    pub door: StoreyPosition,
    pub desk: ActivityFixture,
    pub chair: ActivityFixture,
    pub windows: [CurtainBay; 2],
}

impl RegionalWorld {
    /// The fitted street-facing study at an ordinary HighStreet lobby address.
    pub fn highstreet_study(&self, lobby: Point) -> Option<&HighStreetStudy> {
        self.highstreet.study(lobby)
    }
}

impl HighStreetAtlas {
    fn study(&self, lobby: Point) -> Option<&HighStreetStudy> {
        self.sites[*self.buildings.get(&lobby)?]
            .study
            .as_ref()
            .filter(|study| study.building == lobby)
    }
}

pub(super) fn fit(site: &HighStreetSite) -> Option<(BuildingPlan, HighStreetStudy)> {
    let original = site.plans.iter().find(|b| b.id == site.compound.lobby)?;
    let unit = original
        .dwellings
        .iter()
        .find(|u| u.entrance.level == LEVEL)?;
    let storeys = original.resolved_storeys.as_ref()?;
    let floor = storeys.floor(LEVEL)?;
    let below = storeys.floor(LEVEL - 1)?;
    let landing = storeys
        .stairs
        .iter()
        .find(|s| s.upper.level == LEVEL)?
        .upper;
    let [0, inward @ (-1 | 1)] = site.compound.forward else {
        return None;
    };
    let front_y = floor.cells.iter().map(|cell| cell.point.y * inward).min()? * inward;
    let out = (0, -inward);
    let shaft: BTreeSet<_> = storeys
        .stairs
        .iter()
        .filter(|s| s.upper.level == LEVEL || s.lower.level == LEVEL)
        .flat_map(|s| {
            s.treads.into_iter().chain(
                [s.upper, s.lower]
                    .into_iter()
                    .filter(|at| at.level == LEVEL)
                    .map(|at| at.point),
            )
        })
        .collect();
    let mut blocked: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    let mut reserved = shaft.clone();
    for fixture in original
        .domestic_rooms(LEVEL)
        .iter()
        .flat_map(|r| &r.fixtures)
    {
        blocked.extend(&fixture.footprint);
        reserved.extend(fixture.working.iter().copied().chain([fixture.point]));
        if fixture.mount_height_dm.is_some() {
            reserved.insert(step(
                fixture.point,
                SIDES[usize::from((fixture.facing + 2) % 4)],
            ));
        }
    }
    for slot in &floor.props {
        reserved.insert(step(slot.point, SIDES[usize::from(slot.facing) % 4]));
    }
    reserved.extend(&blocked);
    reserved.insert(unit.entrance.point);
    let reach = Access::new(floor, unit, landing, &blocked, &reserved);
    let wall_x = unit.entrance.point.x;

    for across in [-1, 1] {
        // A private threshold has a common landing on the hall side. This
        // identifies the real strip to consider before looking at its frontage.
        if floor.cell(Point::new(wall_x + across, landing.point.y))
            != Some(Cell::Room(RoomKind::Circulation))
        {
            continue;
        }
        let at = |lateral, depth| Point::new(wall_x + across * lateral, front_y + inward * depth);
        let windows = match [
            exterior_face(floor, at(1, 1), out),
            exterior_face(floor, at(2, 1), out),
        ] {
            [Some(a), Some(b)]
                if [a, b]
                    .iter()
                    .all(|w| below.cell(w.wall.point) == Some(Cell::Wall)) =>
            {
                [a, b]
            }
            _ => continue,
        };
        for depth in [5, 4, 3] {
            let cells: BTreeSet<_> = (1..=depth).flat_map(|d| [at(1, d), at(2, d)]).collect();
            let divider = [at(1, depth + 1), at(2, depth + 1)];
            if cells.iter().copied().chain(divider).any(|p| {
                reserved.contains(&p)
                    || reach.private.contains(&p)
                    || floor.cell(p) != Some(Cell::Room(RoomKind::Circulation))
                    || !reach.public_before.contains(&p)
                    || below.cell(p).is_none()
            }) || (1..=depth + 1).any(|d| {
                [at(0, d), at(3, d)]
                    .iter()
                    .any(|p| floor.cell(*p) != Some(Cell::Wall))
            }) {
                continue;
            }
            for d in (2..=depth).rev() {
                let door = at(0, d);
                if reserved.contains(&door)
                    || !matches!(
                        floor.cell(at(-1, d)),
                        Some(Cell::Room(RoomKind::Rest | RoomKind::Living))
                    )
                    || !reach.private_before.contains(&at(-1, d))
                {
                    continue;
                }

                let mut trial = floor.clone();
                for cell in &mut trial.cells {
                    cell.kind = if cell.point == door {
                        Cell::Door
                    } else if divider.contains(&cell.point) {
                        Cell::Wall
                    } else if cells.contains(&cell.point) {
                        Cell::Room(RoomKind::Reading)
                    } else {
                        cell.kind
                    };
                }
                let mut private = reach.private.clone();
                private.extend(cells.iter().copied().chain([door]));
                let public = walk(&trial, landing.point, |p| {
                    !private.contains(&p) && !blocked.contains(&p)
                });
                if !public.iter().copied().eq(reach
                    .public_before
                    .iter()
                    .copied()
                    .filter(|p| !cells.contains(p) && !divider.contains(p)))
                {
                    continue;
                }
                let Some((desk, chair)) =
                    fit_desk(&trial, &reach, &private, &cells, windows, at(1, d))
                else {
                    continue;
                };
                let study = HighStreetStudy {
                    building: original.id,
                    entrance: unit.entrance,
                    door: StoreyPosition {
                        point: door,
                        level: LEVEL,
                    },
                    desk,
                    chair,
                    windows,
                };
                return Some((install(original, trial, cells, study, landing, out), study));
            }
        }
    }
    None
}

struct Access<'a> {
    entrance: Point,
    blocked: &'a BTreeSet<Point>,
    reserved: &'a BTreeSet<Point>,
    private: BTreeSet<Point>,
    private_before: BTreeSet<Point>,
    public_before: BTreeSet<Point>,
}

impl<'a> Access<'a> {
    fn new(
        floor: &FloorPlan,
        unit: &DwellingPlan,
        landing: StoreyPosition,
        blocked: &'a BTreeSet<Point>,
        reserved: &'a BTreeSet<Point>,
    ) -> Self {
        let entrance = unit.entrance.point;
        let private: BTreeSet<_> = unit.cells.iter().copied().chain([entrance]).collect();
        let private_before = walk(floor, entrance, |p| {
            private.contains(&p) && !blocked.contains(&p)
        });
        let public_before = walk(floor, landing.point, |p| {
            !private.contains(&p) && !blocked.contains(&p)
        });
        Self {
            entrance,
            blocked,
            reserved,
            private,
            private_before,
            public_before,
        }
    }
}

fn fit_desk(
    floor: &FloorPlan,
    original: &Access<'_>,
    private: &BTreeSet<Point>,
    room: &BTreeSet<Point>,
    windows: [CurtainBay; 2],
    door_stand: Point,
) -> Option<(ActivityFixture, ActivityFixture)> {
    let clear_body = |p: Point| {
        room.contains(&p)
            && p != door_stand
            && !windows.iter().any(|bay| bay.inside == p)
            && !original.reserved.contains(&p)
    };
    for desk in room.iter().copied().filter(|&p| clear_body(p)) {
        for (facing, side) in SIDES.into_iter().enumerate() {
            let back = step(desk, SIDES[(facing + 2) % 4]);
            let chair = step(desk, side);
            if !clear_body(chair)
                || floor.cell(back) != Some(Cell::Wall)
                || floor.edge_between(desk, chair).is_some()
            {
                continue;
            }
            let free = |p| p != desk && p != chair && !original.blocked.contains(&p);
            let reached = walk(floor, original.entrance, |p| {
                private.contains(&p) && free(p)
            });
            if !original.private_before.is_subset(&reached)
                || !room
                    .iter()
                    .copied()
                    .filter(|&p| free(p))
                    .all(|p| reached.contains(&p))
            {
                continue;
            }
            let Some(approach) = [facing, (facing + 1) % 4, (facing + 3) % 4]
                .into_iter()
                .map(|side| step(chair, SIDES[side]))
                .find(|p| {
                    clear_body(*p) && reached.contains(p) && floor.edge_between(chair, *p).is_none()
                })
            else {
                continue;
            };
            return Some((
                ActivityFixture {
                    role: ActivityRole::ComputerDesk,
                    point: desk,
                    facing: facing as u8,
                    approach,
                },
                ActivityFixture {
                    role: ActivityRole::DeskChair,
                    point: chair,
                    facing: ((facing + 2) % 4) as u8,
                    approach,
                },
            ));
        }
    }
    None
}

fn install(
    original: &BuildingPlan,
    mut floor: FloorPlan,
    cells: BTreeSet<Point>,
    study: HighStreetStudy,
    landing: StoreyPosition,
    street: (i32, i32),
) -> BuildingPlan {
    let mut building = original.clone();
    if let Some(unit) = building
        .dwellings
        .iter_mut()
        .find(|u| u.entrance == study.entrance)
    {
        unit.cells
            .extend(cells.iter().copied().chain([study.door.point]));
        unit.cells.sort_unstable();
    }
    let fixtures = vec![study.desk, study.chair];
    floor.props.extend(fixtures.iter().map(|s| PropSlot {
        point: s.point,
        role: s.role.prop_role(),
        facing: s.facing,
    }));
    let room = UpperRoom {
        program: UpperProgram::ShopStudy,
        building: building.id,
        level: LEVEL,
        entrance: study.entrance,
        landing,
        cells: cells.into_iter().collect(),
        shelves: Vec::new(),
        activities: vec![ActivityGroup {
            kind: ActivityKind::Study,
            entrance: study.entrance,
            anchor: study.desk.point,
            fixtures,
            details: [ActivityDetailKind::Computer, ActivityDetailKind::DeskLamp]
                .map(|kind| ActivityDetail {
                    kind,
                    point: study.desk.point,
                    facing: study.desk.facing,
                })
                .into(),
            rug: vec![study.chair.approach],
        }],
        pantry: None,
        frontage: Some(study.windows.into()),
        walls: Vec::new(),
    };
    let room = frontage::describe_walls(room, &floor, &building.dwellings, street);
    if let Some(levels) = building.resolved_storeys.as_deref_mut() {
        if let Some(existing) = levels.floors.iter_mut().find(|f| f.level == LEVEL) {
            *existing = floor;
        }
        levels.upper_home.entry(LEVEL).or_default().push(room);
    }
    building
}

fn step(p: Point, [x, y]: [i32; 2]) -> Point {
    Point::new(p.x + x, p.y + y)
}

fn walk(floor: &FloorPlan, start: Point, allowed: impl Fn(Point) -> bool) -> BTreeSet<Point> {
    let mut reached = BTreeSet::new();
    if !allowed(start) || !floor.cell(start).is_some_and(Cell::walkable) {
        return reached;
    }
    reached.insert(start);
    let mut open = VecDeque::from([start]);
    while let Some(p) = open.pop_front() {
        for side in SIDES {
            let q = step(p, side);
            if allowed(q)
                && floor.cell(q).is_some_and(Cell::walkable)
                && floor
                    .edge_between(p, q)
                    .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                && reached.insert(q)
            {
                open.push_back(q);
            }
        }
    }
    reached
}
