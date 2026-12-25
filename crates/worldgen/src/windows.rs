//! Shared facade sampling and fitted domestic window bays.
use crate::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

pub fn facade_sample(seed: u64, p: Point) -> u64 {
    let mut n = seed
        ^ (p.x as u64).wrapping_mul(0x95a5_68c5_05d9_b385)
        ^ (p.y as u64).wrapping_mul(0xb523_952a_06ca_481f);
    n = (n ^ (n >> 29)).wrapping_mul(0x17ad_e713_9e16_8771);
    n ^ (n >> 32)
}
pub fn window_cadence(seed: u64, entrance: Point) -> i32 {
    if facade_sample(seed, entrance) & 16 == 0 {
        2
    } else {
        3
    }
}

/// Finished office shell on non-corner, non-bathroom bays. Coordinate zero
/// is the entrance. Public center bays carry the wide reception sash.
pub fn office_window_bay(public: bool, rear: bool, lateral: i32, row: i32, phase: i32) -> bool {
    let along = if public || rear { lateral } else { row };
    public && lateral.abs() <= 3 || !rear && (along + phase).rem_euclid(4) < 2
}

/// Each straight exterior room span gets a centered opening, or two for a
/// wide living room. The supporting wall tiles and corners stay intact.
pub fn compact_window_bay(floor: &FloorPlan, point: Point, side: usize) -> Option<RoomKind> {
    let &(dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)].get(side)?;
    let tangent = |p: Point, n: i32| Point::new(p.x + n * dy, p.y - n * dx);
    let facing_room = |p: Point| {
        if floor.cell(p) != Some(FloorCellKind::Wall)
            || floor.cell(Point::new(p.x + dx, p.y + dy)).is_some()
            || floor.cell(tangent(p, -1)).is_none()
            || floor.cell(tangent(p, 1)).is_none()
        {
            return None;
        }
        match floor.cell(Point::new(p.x - dx, p.y - dy)) {
            Some(FloorCellKind::Room(
                room @ (RoomKind::Living
                | RoomKind::Rest
                | RoomKind::Kitchen
                | RoomKind::Bath
                | RoomKind::Workshop),
            )) => Some(room),
            _ => None,
        }
    };
    let room = facing_room(point)?;
    let before = (1..)
        .take_while(|&i| facing_room(tangent(point, -i)) == Some(room))
        .count();
    let after = (1..)
        .take_while(|&i| facing_room(tangent(point, i)) == Some(room))
        .count();
    let last = before + after;
    let selected = if room == RoomKind::Living && last >= 4 {
        before == last / 3 || before == last - last / 3
    } else {
        before == last / 2
    };
    selected.then_some(room)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CurtainBay {
    pub wall: StoreyPosition,
    pub inside: Point,
    pub outward: (i32, i32),
}

/// The owner's exterior aperture at a room-side square. An outer `None` leaves
/// a legacy or interior boundary to the ordinary floor rules. A managed,
/// opaque exterior wall is `Some(None)`.
pub fn upper_window_face(
    b: &BuildingPlan,
    level: i8,
    inside: Point,
    outward: (i32, i32),
) -> Option<Option<CurtainBay>> {
    let levels = b.resolved_storeys.as_ref()?;
    let room = levels
        .upper_home
        .get(&level)?
        .iter()
        .find(|r| r.cells.binary_search(&inside).is_ok())?;
    let bays = room.frontage.as_ref()?;
    let floor = levels.floor(level)?;
    exterior_face(floor, inside, outward)?;
    Some(
        bays.iter()
            .copied()
            .find(|b| b.inside == inside && b.outward == outward),
    )
}

pub(crate) fn exterior_face(
    f: &FloorPlan,
    inside: Point,
    outward: (i32, i32),
) -> Option<CurtainBay> {
    use crate::storeys::FloorEdgeKind;
    let (dx, dy) = outward;
    if !matches!(outward, (0, -1) | (1, 0) | (0, 1) | (-1, 0)) {
        return None;
    }
    let wall = Point::new(inside.x + dx, inside.y + dy);
    let exterior = match f.cell(wall) {
        None => matches!(
            f.edge_between(inside, wall).map(|e| e.kind),
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
        ),
        Some(FloorCellKind::Wall) => f.cell(Point::new(wall.x + dx, wall.y + dy)).is_none(),
        _ => false,
    };
    exterior.then_some(CurtainBay {
        inside,
        wall: StoreyPosition {
            point: wall,
            level: f.level,
        },
        outward,
    })
}
impl BuildingPlan {
    pub fn domestic_window_side(
        &self,
        seed: u64,
        floor: &FloorPlan,
        wall: Point,
    ) -> Option<(i32, i32)> {
        if self.kind != BuildingKind::House
            || floor.level != 0
            || floor.cell(wall) != Some(FloorCellKind::Wall)
        {
            return None;
        }
        let mut outside = [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .filter(|&(dx, dy)| floor.cell(Point::new(wall.x + dx, wall.y + dy)).is_none());
        let (dx, dy) = outside.next()?;
        if outside.next().is_some() {
            return None;
        }
        let along = if dx == 0 {
            wall.x - self.door.x
        } else {
            wall.y - self.door.y
        };
        (along.rem_euclid(window_cadence(seed, self.id)) == 0).then_some((dx, dy))
    }

    /// A fitted curtain requires an unobstructed room-side operating tile.
    pub fn curtain_bay(&self, seed: u64, floor: &FloorPlan, wall: Point) -> Option<CurtainBay> {
        let (dx, dy) = self.domestic_window_side(seed, floor, wall)?;
        let inside = Point::new(wall.x - dx, wall.y - dy);
        if floor.props.iter().any(|slot| slot.point == inside) {
            return None;
        }
        if !matches!(
            floor.cell(inside),
            Some(FloorCellKind::Room(
                RoomKind::Rest | RoomKind::Living | RoomKind::Kitchen
            ))
        ) {
            return None;
        }
        Some(CurtainBay {
            wall: StoreyPosition {
                point: wall,
                level: 0,
            },
            inside,
            outward: (dx, dy),
        })
    }
}
