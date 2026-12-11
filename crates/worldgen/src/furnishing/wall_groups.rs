//! Shallow wall groups keyed to the signed working side of an existing fixture.
use std::collections::BTreeSet;

use super::{
    domestic::DomesticRole,
    dressing::{DressingMount, room_dressings},
    kitchen::room::{Reservations, aperture},
};
use crate::{
    BuildingPlan, Point, PropRole, RoomKind,
    regional::{
        MEASURED_WALL_GROUP_REGION_GENERATOR_VERSION, ShopDisplayKind, TractCompound, TractShopKind,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallGroupKind {
    HardwarePier,
    Bedside,
}

impl WallGroupKind {
    fn lower_dm(self) -> u8 {
        // Authored maximum heights in millimetres, including the bedside lamp.
        let fixture_top_mm: u16 = match self {
            Self::HardwarePier => 1434,
            Self::Bedside => 871,
        };
        (fixture_top_mm + 150).div_ceil(100) as u8
    }

    fn room(self) -> RoomKind {
        match self {
            Self::HardwarePier => RoomKind::Retail,
            Self::Bedside => RoomKind::Rest,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallPlane {
    /// The partition is on the edge of the occupied cell.
    Edge,
    /// The partition is a wall cell immediately behind the occupied cell.
    Tile,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallBayRole {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WallBay {
    /// Inside cell next to the wall, for either plane.
    pub point: Point,
    pub plane: WallPlane,
    /// Left and right as seen from the fixture's working side.
    pub role: WallBayRole,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WallGroup {
    pub kind: WallGroupKind,
    pub anchor: Point,
    /// Clockwise quarter turns from north, toward the signed working side.
    pub facing: u8,
    pub working: Point,
    /// Lower edge of each mounted component in decimetres above the floor.
    pub lower_dm: u8,
    pub bays: Vec<WallBay>,
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn step(point: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

#[derive(Clone, Copy)]
struct SignedFixture {
    kind: WallGroupKind,
    point: Point,
    working: Point,
    facing: u8,
}

/// Fit at most one shallow module per clear bay of the fixture's supporting wall.
/// These mounts do not introduce floor footprints, stock or save fields.
pub fn fit(
    version: u32,
    seed: u64,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    compound: Option<&TractCompound>,
) -> Vec<WallGroup> {
    if version < MEASURED_WALL_GROUP_REGION_GENERATOR_VERSION {
        return Vec::new();
    }
    let Some(storeys) = plan.resolved_storeys.as_deref() else {
        return Vec::new();
    };
    let domestic: Vec<_> = plan
        .domestic_rooms(floor.level)
        .iter()
        .flat_map(|room| &room.fixtures)
        .collect();
    let hardware = compound.filter(|compound| {
        floor.level == 0 && compound.shop_kind(plan.id) == Some(TractShopKind::Hardware)
    });
    let candidates: Vec<_> = if let Some(compound) = hardware {
        compound
            .displays
            .iter()
            .filter(|d| {
                d.shop == plan.id
                    && d.kind == ShopDisplayKind::RepairPier
                    && floor.props.iter().any(|slot| {
                        slot.point == d.point
                            && slot.facing == d.facing
                            && slot.role == PropRole::Shelf
                    })
            })
            .map(|d| SignedFixture {
                kind: WallGroupKind::HardwarePier,
                point: d.point,
                working: d.approach,
                facing: d.facing,
            })
            .collect()
    } else if floor.level > 0 && plan.detached_family.is_some() {
        domestic
            .iter()
            .filter(|f| f.role == DomesticRole::Nightstand && f.footprint == [f.point])
            .filter_map(|f| {
                let &[working] = f.working.as_slice() else {
                    return None;
                };
                Some(SignedFixture {
                    kind: WallGroupKind::Bedside,
                    point: f.point,
                    working,
                    facing: f.facing,
                })
            })
            .collect()
    } else {
        return Vec::new();
    };
    if candidates.is_empty() {
        return Vec::new();
    }

    let mut reservations = Reservations::new(plan, storeys, floor);
    let mut mounts = BTreeSet::new();
    for fixture in domestic {
        reservations
            .occupied
            .extend(fixture.footprint.iter().copied());
        reservations
            .approaches
            .extend(fixture.working.iter().copied());
        if fixture.mount_height_dm.is_some() {
            mounts.insert((fixture.point, (fixture.facing + 2) % 4));
        }
    }
    if let Some(site) = hardware {
        reservations
            .approaches
            .extend([site.stationery.counter_side, site.stationery.stock_side]);
        reservations.approaches.extend(
            site.displays
                .iter()
                .filter(|d| d.shop == plan.id)
                .map(|d| d.approach),
        );
    }
    mounts.extend(
        room_dressings(seed, version, plan, floor)
            .into_iter()
            .filter_map(|mark| {
                (mark.mount == DressingMount::Wall).then_some((mark.anchor, mark.facing))
            }),
    );

    let mut fitter = Fit {
        seed,
        plan,
        floor,
        hardware,
        reservations,
        mounts,
    };
    candidates
        .into_iter()
        .filter_map(|fixture| fitter.group(fixture))
        .collect()
}

struct Fit<'a> {
    seed: u64,
    plan: &'a BuildingPlan,
    floor: &'a FloorPlan,
    hardware: Option<&'a TractCompound>,
    reservations: Reservations,
    mounts: BTreeSet<(Point, u8)>,
}

impl Fit<'_> {
    fn plane(&self, point: Point, outward: u8, room: FloorCellKind) -> Option<WallPlane> {
        if self.floor.cell(point) != Some(room)
            || self.reservations.protects_body(point)
            || self.mounts.contains(&(point, outward))
        {
            return None;
        }
        let back = SIDES[usize::from(outward)];
        let wall = step(point, back);
        if aperture(self.floor, self.seed, self.plan, point, back)
            || self.hardware.is_some_and(|compound| {
                compound
                    .shop_windows
                    .iter()
                    .any(|w| w.shop == self.plan.id && w.wall == wall)
            })
        {
            return None;
        }
        match self.floor.edge_between(point, wall).map(|edge| edge.kind) {
            Some(FloorEdgeKind::Wall) => Some(WallPlane::Edge),
            None if self.floor.cell(wall) == Some(FloorCellKind::Wall) => Some(WallPlane::Tile),
            _ => None,
        }
    }

    fn group(&mut self, fixture: SignedFixture) -> Option<WallGroup> {
        let room = FloorCellKind::Room(fixture.kind.room());
        let &(dx, dy) = SIDES.get(usize::from(fixture.facing))?;
        if step(fixture.point, (dx, dy)) != fixture.working
            || self.floor.cell(fixture.working) != Some(room)
            || self.reservations.occupied.contains(&fixture.working)
            || self
                .floor
                .edge_between(fixture.point, fixture.working)
                .is_some()
        {
            return None;
        }
        let outward = (fixture.facing + 2) % 4;
        let plane = self.plane(fixture.point, outward, room)?;
        let mut bays = Vec::with_capacity(3);
        for (role, point) in [
            (WallBayRole::Left, step(fixture.point, (-dy, dx))),
            (WallBayRole::Center, fixture.point),
            (WallBayRole::Right, step(fixture.point, (dy, -dx))),
        ] {
            if role == WallBayRole::Center
                || !self.reservations.occupied.contains(&point)
                    && self.floor.edge_between(fixture.point, point).is_none()
                    && self.plane(point, outward, room) == Some(plane)
            {
                self.mounts.insert((point, outward));
                bays.push(WallBay { point, plane, role });
            }
        }
        Some(WallGroup {
            kind: fixture.kind,
            anchor: fixture.point,
            facing: fixture.facing,
            working: fixture.working,
            lower_dm: fixture.kind.lower_dm(),
            bays,
        })
    }
}
