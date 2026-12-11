//! Fits a complete cellar below a generated foundation and a clear stair run.

use std::collections::{HashSet, VecDeque};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition, plan_building},
};

const PLACEMENT: u64 = 0xefb7_8315_0471_92eb;
const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const DESIGNS: [Design; 2] = [Design::UtilityStore, Design::SplitStores];

pub(crate) const MIN_CELLAR_WATER_TABLE_DEPTH_CM: i32 = 280;

pub(crate) fn fit_with_water_table(
    seed: u64,
    building: &mut BuildingPlan,
    min_water_table_depth_cm: i32,
) -> bool {
    if min_water_table_depth_cm < MIN_CELLAR_WATER_TABLE_DEPTH_CM {
        return false;
    }
    fit(seed, building)
}

pub(crate) fn fit(seed: u64, building: &mut BuildingPlan) -> bool {
    if building.kind != BuildingKind::Workshop
        && !(building.kind == BuildingKind::House && building.detached_family.is_some())
    {
        return false;
    }
    let mut storeys = plan_building(building);
    if storeys.floors.iter().any(|floor| floor.level < 0) {
        return false;
    }
    let Some(grade) = storeys.floors.iter_mut().find(|floor| floor.level == 0) else {
        return false;
    };
    let occupied: HashSet<_> = grade
        .props
        .iter()
        .chain(&building.props)
        .map(|prop| prop.point)
        .collect();
    let reserved: HashSet<_> = storeys
        .stairs
        .iter()
        .flat_map(|flight| {
            [
                flight.lower.point,
                flight.treads[0],
                flight.treads[1],
                flight.treads[2],
                flight.upper.point,
            ]
        })
        .chain([building.door, building.supply])
        .collect();
    let foundation = building.tiles.iter().copied().collect();
    let key = sample(seed, PLACEMENT, building.id.x, building.id.y);
    let Some(cellar) = select(grade, &occupied, &reserved, &foundation, key) else {
        return false;
    };
    let flight = cellar.flight();
    for cell in &mut grade.cells {
        if flight.treads.contains(&cell.point) {
            cell.kind = FloorCellKind::Opening;
        }
    }
    building
        .room_tiles
        .retain(|(point, _)| !flight.treads.contains(point));
    for unit in &mut building.dwellings {
        if unit.entrance.level == 0 {
            unit.cells.retain(|point| !flight.treads.contains(point));
        }
    }
    storeys.floors.insert(0, cellar.floor());
    storeys.stairs.insert(0, flight);
    building.resolved_storeys = Some(Box::new(storeys));
    true
}

#[derive(Clone, Copy)]
enum Design {
    UtilityStore,
    SplitStores,
}

impl Design {
    /// Along the stair run and across it, inclusive of exterior walls.
    fn bounds(self) -> [[i32; 2]; 2] {
        match self {
            Self::UtilityStore => [[-4, 5], [-1, 3]],
            Self::SplitStores => [[-1, 5], [-1, 5]],
        }
    }

    fn cell(self, along: i32, across: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        let [length, width] = self.bounds();
        if length.contains(&along) || width.contains(&across) {
            return Wall;
        }
        match self {
            Self::UtilityStore if along == -1 => {
                if across == 1 {
                    Door
                } else {
                    Wall
                }
            }
            Self::UtilityStore if along < -1 => Room(RoomKind::Storage),
            Self::SplitStores if across == 2 => {
                if along == 1 || along == 3 {
                    Door
                } else {
                    Wall
                }
            }
            Self::SplitStores if across > 2 => {
                if along == 2 {
                    Wall
                } else {
                    Room(RoomKind::Storage)
                }
            }
            _ if across == 0 => Room(RoomKind::Circulation),
            _ => Room(RoomKind::Workshop),
        }
    }
}

#[derive(Clone, Copy)]
struct Module {
    origin: Point,
    direction: usize,
    side: i32,
    design: Design,
}

impl Module {
    fn point(self, along: i32, across: i32) -> Point {
        let (dx, dy) = DIRECTIONS[self.direction];
        let across = across * self.side;
        Point::new(
            self.origin.x + dx * along - dy * across,
            self.origin.y + dy * along + dx * across,
        )
    }

    fn coordinates(self) -> impl Iterator<Item = (i32, i32)> {
        let [[first, last], [left, right]] = self.design.bounds();
        (first..=last).flat_map(move |along| (left..=right).map(move |across| (along, across)))
    }

    fn flight(self) -> StairFlight {
        StairFlight {
            lower: StoreyPosition {
                point: self.origin,
                level: -1,
            },
            upper: StoreyPosition {
                point: self.point(4, 0),
                level: 0,
            },
            treads: [self.point(1, 0), self.point(2, 0), self.point(3, 0)],
        }
    }

    fn floor(self) -> FloorPlan {
        let mut cells = self
            .coordinates()
            .map(|(along, across)| FloorCell {
                point: self.point(along, across),
                kind: self.design.cell(along, across),
            })
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|cell| cell.point);
        let fixtures: &[(i32, i32, PropRole)] = match self.design {
            Design::UtilityStore => &[(-3, 2, PropRole::Shelf), (4, 2, PropRole::Counter)],
            Design::SplitStores => &[
                (0, 4, PropRole::Shelf),
                (4, 4, PropRole::Shelf),
                (4, 1, PropRole::Counter),
            ],
        };
        let props = fixtures
            .iter()
            .map(|&(along, across, role)| PropSlot {
                point: self.point(along, across),
                role,
                facing: self.direction as u8,
            })
            .collect();
        FloorPlan {
            edges: Vec::new(),
            level: -1,
            cells,
            props,
        }
    }
}

fn select(
    grade: &FloorPlan,
    occupied: &HashSet<Point>,
    reserved: &HashSet<Point>,
    foundation: &HashSet<Point>,
    key: u64,
) -> Option<Module> {
    if grade.cells.is_empty() {
        return None;
    }
    let start = (key % grade.cells.len() as u64) as usize;
    let forward = ((key >> 16) % DIRECTIONS.len() as u64) as usize;
    let left = if key & 2 == 0 { -1 } else { 1 };
    let preferred = (key & 1) as usize;
    for design in [DESIGNS[preferred], DESIGNS[1 - preferred]] {
        for origin in grade.cells[start..].iter().chain(&grade.cells[..start]) {
            if !matches!(origin.kind, FloorCellKind::Room(_) | FloorCellKind::Wall) {
                continue;
            }
            for turn in 0..DIRECTIONS.len() {
                let mut cellar = Module {
                    origin: origin.point,
                    direction: (turn + forward) % DIRECTIONS.len(),
                    side: left,
                    design,
                };
                let flight = cellar.flight();
                let run = [
                    flight.lower.point,
                    flight.treads[0],
                    flight.treads[1],
                    flight.treads[2],
                    flight.upper.point,
                ];
                if run
                    .iter()
                    .any(|point| occupied.contains(point) || reserved.contains(point))
                    || run[1..]
                        .iter()
                        .any(|&point| !matches!(grade.cell(point), Some(FloorCellKind::Room(_))))
                {
                    continue;
                }
                for side in [left, -left] {
                    cellar.side = side;
                    if cellar
                        .coordinates()
                        .all(|(along, across)| foundation.contains(&cellar.point(along, across)))
                    {
                        if preserves_grade_access(grade, occupied, flight) {
                            return Some(cellar);
                        }
                        // Both lateral placements share the same grade cut.
                        break;
                    }
                }
            }
        }
    }
    None
}

fn preserves_grade_access(
    grade: &FloorPlan,
    occupied: &HashSet<Point>,
    flight: StairFlight,
) -> bool {
    let room = |point| {
        matches!(grade.cell(point), Some(FloorCellKind::Room(_)))
            && !occupied.contains(&point)
            && !flight.treads.contains(&point)
    };

    // Removing a connected group of tiles preserves room reachability if
    // the remaining neighbors stay in one component. Treat existing doors
    // as closed during that check and keep both approaches to every door.
    let mut border = HashSet::new();
    for point in flight.treads.into_iter().flat_map(neighbors) {
        if grade.cell(point) == Some(FloorCellKind::Door) {
            return false;
        }
        if room(point) {
            border.insert(point);
        }
    }
    let landing = flight.upper.point;
    let mut seen = HashSet::from([landing]);
    let mut pending = VecDeque::from([landing]);
    while let Some(point) = pending.pop_front() {
        border.remove(&point);
        if border.is_empty() {
            return true;
        }
        pending.extend(
            neighbors(point)
                .into_iter()
                .filter(|&next| room(next) && seen.insert(next)),
        );
    }
    false
}

fn neighbors(point: Point) -> [Point; 4] {
    DIRECTIONS.map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::{
        district::District,
        region::{Settlement, SettlementKind},
    };

    use super::*;

    #[test]
    fn rotated_cellars_have_connected_fixtures_and_independent_stores() {
        for (design, doors) in [(Design::UtilityStore, 1), (Design::SplitStores, 2)] {
            for direction in 0..4 {
                for side in [-1, 1] {
                    let module = Module {
                        origin: Point::new(-1, -24),
                        direction,
                        side,
                        design,
                    };
                    let floor = module.floor();
                    assert!(
                        floor
                            .cells
                            .iter()
                            .any(|cell| cell.point.chunk() != module.origin.chunk())
                    );
                    assert_eq!(check_cellar(&floor, module.origin), doors);
                    assert!(module.flight().treads.iter().all(|&point| {
                        floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Circulation))
                    }));
                }
            }
        }
    }

    #[test]
    fn fitted_cellars_keep_grade_rooms_and_upstairs_intact_across_signed_seams() {
        let mut proposals = [0, 0];
        let mut fittings = [0, 0];
        let mut sizes = [BTreeSet::new(), BTreeSet::new()];
        let mut layouts = BTreeSet::new();
        let mut spanning = false;
        let preserve = Point::new(0, 0);
        for seed in [42, 731, 20261117] {
            let district = District::new(
                seed,
                Settlement {
                    id: 3,
                    center: Point::new(-12, -52),
                    kind: SettlementKind::Metro,
                    radius: 4_000,
                },
            )
            .with_workshops(true)
            .with_urban_programs(Some(preserve));
            for y in -4..=4 {
                for x in -4..=4 {
                    let block = district.block(Point::new(x, y));
                    for lot in district.lots(block) {
                        let original = district.fit_detached_house(block, lot).plan();
                        let index = match original.kind {
                            BuildingKind::House if original.detached_family.is_some() => 0,
                            BuildingKind::Workshop if original.resolved_storeys.is_some() => 1,
                            _ => continue,
                        };
                        proposals[index] += 1;
                        let mut fitted = original.clone();
                        if !fit(seed, &mut fitted) {
                            assert_eq!(original, fitted);
                            continue;
                        }
                        fittings[index] += 1;
                        sizes[index].insert(dimensions(&original.tiles));
                        let (doors, crosses_seam) = check_fit(&original, &fitted);
                        layouts.insert(doors);
                        spanning |= crosses_seam;
                        let mut duplicate = original.clone();
                        assert!(fit(seed, &mut duplicate));
                        assert_eq!(duplicate, fitted);
                        assert!(!fit(seed, &mut duplicate));
                        assert_eq!(duplicate, fitted);
                    }
                }
            }
        }
        assert!(
            fittings.into_iter().all(|count| count >= 10),
            "{fittings:?}"
        );
        assert!(
            fittings
                .into_iter()
                .zip(proposals)
                .all(|(placed, proposed)| placed * 2 >= proposed)
        );
        for values in sizes {
            assert!(values.iter().any(|&(width, _)| width == 7));
            assert!(values.iter().any(|&(width, _)| width >= 13));
            assert!(values.iter().any(|&(_, depth)| depth == 11));
        }
        assert_eq!(layouts, BTreeSet::from([1, 2]));
        assert!(spanning);
    }

    fn dimensions(points: &[Point]) -> (i32, i32) {
        let width = points.iter().map(|point| point.x).max().unwrap()
            - points.iter().map(|point| point.x).min().unwrap()
            + 1;
        let depth = points.iter().map(|point| point.y).max().unwrap()
            - points.iter().map(|point| point.y).min().unwrap()
            + 1;
        (width, depth)
    }

    fn check_fit(original: &BuildingPlan, fitted: &BuildingPlan) -> (usize, bool) {
        let before = plan_building(original);
        let after = plan_building(fitted);
        let old_grade = before.floors.iter().find(|floor| floor.level == 0).unwrap();
        let grade = after.floors.iter().find(|floor| floor.level == 0).unwrap();
        let cellar = after.floors.iter().find(|floor| floor.level == -1).unwrap();
        let flight = after.stairs[0];
        let cellar_run = [
            flight.lower.point,
            flight.treads[0],
            flight.treads[1],
            flight.treads[2],
            flight.upper.point,
        ];
        assert_eq!(after.id, before.id);
        assert_eq!(fitted.tiles, original.tiles);
        assert_eq!(fitted.storeys, original.storeys);
        assert_eq!(fitted.supply, original.supply);
        assert_eq!(fitted.door, original.door);
        assert_eq!(fitted.props, original.props);
        assert_eq!(grade.props, old_grade.props);
        assert_eq!(after.stairs[1..], before.stairs);
        assert_eq!(after.floors[2..], before.floors[1..]);
        for upstairs in before.stairs {
            assert!(!cellar_run.contains(&upstairs.lower.point));
            assert!(!cellar_run.contains(&upstairs.upper.point));
            assert!(
                !upstairs
                    .treads
                    .iter()
                    .any(|point| cellar_run.contains(point))
            );
        }
        assert_eq!(grade.cells.len(), old_grade.cells.len());
        for (old, cell) in old_grade.cells.iter().zip(&grade.cells) {
            assert_eq!(old.point, cell.point);
            if flight.treads.contains(&cell.point) {
                assert!(matches!(old.kind, FloorCellKind::Room(_)));
                assert_eq!(cell.kind, FloorCellKind::Opening);
            } else {
                assert_eq!(old.kind, cell.kind);
            }
        }
        assert_eq!(
            grade
                .cells
                .iter()
                .filter(|cell| cell.kind == FloorCellKind::Opening)
                .count(),
            3
        );
        let expected_room_tiles: Vec<_> = original
            .room_tiles
            .iter()
            .copied()
            .filter(|(point, _)| !flight.treads.contains(point))
            .collect();
        assert_eq!(fitted.room_tiles, expected_room_tiles);
        for unit in &fitted.dwellings {
            assert!(
                unit.cells
                    .iter()
                    .all(|point| !flight.treads.contains(point))
            );
        }
        for door_open in [false, true] {
            let open = |door| door_open || door == fitted.door;
            let mut expected = walk(old_grade, fitted.door, open);
            expected.retain(|point| !flight.treads.contains(point));
            assert_eq!(walk(grade, fitted.door, open), expected);
        }
        assert_eq!(after.stair_at(flight.lower, true), Some(flight.upper));
        assert_eq!(after.stair_at(flight.upper, false), Some(flight.lower));
        assert!(walk(grade, fitted.door, |_| true).contains(&flight.upper.point));
        assert!(
            cellar
                .cells
                .iter()
                .all(|cell| fitted.tiles.contains(&cell.point))
        );
        let crosses_seam = cellar
            .cells
            .iter()
            .any(|cell| cell.point.chunk() != flight.lower.point.chunk());
        (check_cellar(cellar, flight.lower.point), crosses_seam)
    }

    fn check_cellar(floor: &FloorPlan, start: Point) -> usize {
        let closed = walk(floor, start, |_| false);
        assert!(closed.contains(&start));
        assert!(
            closed
                .iter()
                .all(|&point| floor.cell(point) != Some(FloorCellKind::Room(RoomKind::Storage)))
        );
        let reachable = walk(floor, start, |_| true);
        assert_eq!(
            reachable,
            floor
                .cells
                .iter()
                .filter_map(|cell| {
                    (cell.kind.walkable()
                        && floor.props.iter().all(|prop| prop.point != cell.point))
                    .then_some(cell.point)
                })
                .collect()
        );
        let mut doors = 0;
        let mut private_cells = HashSet::new();
        for door in floor
            .cells
            .iter()
            .filter(|cell| cell.kind == FloorCellKind::Door)
        {
            doors += 1;
            let open = walk(floor, start, |point| point == door.point);
            assert!(open.contains(&door.point));
            let mut size = 0;
            for &point in open
                .difference(&closed)
                .filter(|&&point| point != door.point)
            {
                assert_eq!(
                    floor.cell(point),
                    Some(FloorCellKind::Room(RoomKind::Storage))
                );
                assert!(private_cells.insert(point));
                size += 1;
            }
            assert!(size >= 3);
        }
        assert!(floor.props.iter().any(|prop| {
            prop.role == PropRole::Shelf
                && floor.cell(prop.point) == Some(FloorCellKind::Room(RoomKind::Storage))
        }));
        doors
    }

    fn walk(floor: &FloorPlan, start: Point, door_open: impl Fn(Point) -> bool) -> HashSet<Point> {
        let mut reached = HashSet::new();
        let mut pending = VecDeque::from([start]);
        while let Some(point) = pending.pop_front() {
            let supports = match floor.cell(point) {
                Some(FloorCellKind::Room(_)) => true,
                Some(FloorCellKind::Door) => door_open(point),
                _ => false,
            };
            if supports
                && floor.props.iter().all(|prop| prop.point != point)
                && reached.insert(point)
            {
                pending.extend(neighbors(point));
            }
        }
        reached
    }
}
