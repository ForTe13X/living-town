//! Domestic plants on the exact living-room floor or a fitted work surface.
use super::dressing::{DressingKind, room_dressings};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::{
        HOUSEPLANT_REGION_GENERATOR_VERSION as SINCE,
        POTTERY_SALES_REGION_GENERATOR_VERSION as ARCHIVE,
    },
    sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlantSpecies {
    SnakePlant,
    ChineseEvergreen,
    DragonTree,
    CastIronPlant,
    Ficus,
    Bonsai,
    VioletFlowers,
    VenusFlytrap,
    Roses,
    OrangePlant,
    Cactus,
}

impl PlantSpecies {
    pub fn floor_standing(self) -> bool {
        matches!(
            self,
            Self::SnakePlant
                | Self::ChineseEvergreen
                | Self::DragonTree
                | Self::CastIronPlant
                | Self::Ficus
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlantMount {
    Floor,
    Surface(PropSlot),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Houseplant {
    pub building: Point,
    pub level: i8,
    pub species: PlantSpecies,
    pub variant: u8,
    pub anchor: Point,
    pub approach: Point,
    /// A surface keeps its registered working direction. A floor pot faces into the room.
    pub facing: u8,
    pub mount: PlantMount,
    /// Outward normal from the planter's square to a real glazing bay.
    pub window_facing: Option<u8>,
}

pub(super) fn domestic(b: &BuildingPlan, f: &FloorPlan) -> bool {
    f.level >= 0
        && (matches!(b.kind, BuildingKind::House | BuildingKind::Apartment)
            || b.kind == BuildingKind::Shop && f.level > 0 && !b.dwellings.is_empty())
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn step(p: Point, side: u8) -> Point {
    let (x, y) = SIDES[usize::from(side % 4)];
    Point::new(p.x + x, p.y + y)
}

#[derive(Clone, Copy)]
struct Layout {
    painting: bool,
    floor: usize,
    surface: usize,
}

// Each weight counts observed rooms with the same wall-art and mounting pattern.
// The final two bins group multiple floor pots or tabletop plants in a small room.
type Pattern = (bool, usize, usize, u16);
const HOUSE: &[Pattern] = &[
    (false, 0, 0, 94),
    (false, 0, 1, 1),
    (false, 1, 0, 29),
    (false, 1, 1, 5),
    (false, 2, 0, 6),
    (true, 0, 0, 140),
    (true, 0, 1, 19),
    (true, 1, 0, 167),
    (true, 1, 1, 14),
    (true, 2, 0, 26),
    (true, 2, 1, 8),
];
const UNIT_GRADE: &[Pattern] = &[(false, 0, 0, 213), (true, 1, 0, 2)];
const UNIT_UPPER: &[Pattern] = &[
    (false, 0, 0, 320),
    (false, 1, 0, 7),
    (false, 1, 1, 1),
    (false, 2, 0, 1),
    (true, 0, 0, 9),
    (true, 0, 1, 2),
    (true, 1, 0, 24),
    (true, 1, 1, 1),
    (true, 2, 0, 9),
    (true, 2, 1, 4),
];
fn room_rank(seed: u64, b: &BuildingPlan, f: &FloorPlan, anchor: Point, salt: u64) -> u64 {
    sample(
        sample(seed, 0x6500_6581, b.id.x, b.id.y),
        salt ^ u64::from(f.level as u8),
        anchor.x,
        anchor.y,
    )
}
fn layout(seed: u64, version: u32, b: &BuildingPlan, f: &FloorPlan, anchor: Point) -> Layout {
    if version >= crate::regional::UPPER_HOME_REGION_GENERATOR_VERSION {
        match super::upper_home::program(b, f.level, anchor) {
            Some(
                super::upper_home::UpperProgram::StairLanding
                | super::upper_home::UpperProgram::ShopStudy,
            ) => {
                return Layout {
                    painting: false,
                    floor: 0,
                    surface: 0,
                };
            }
            Some(super::upper_home::UpperProgram::ShopSitting) => {
                // A property shares a program. Individual private rooms retain different occupants' arrangements.
                let household = sample(seed, 0x66a1_a87b, b.id.x, b.id.y);
                let draw = room_rank(seed, b, f, anchor, 0x66ce_7071);
                let planted = match household % 6 {
                    0 => draw % 5 < 4,
                    1 => draw % 20 < 17,
                    _ => true,
                };
                return Layout {
                    painting: (draw >> 32) % 41 < 30,
                    floor: usize::from(planted),
                    surface: 0,
                };
            }
            None => (),
        }
    }
    let choices = if b.kind == BuildingKind::House {
        HOUSE
    } else if f.level == 0 {
        UNIT_GRADE
    } else {
        UNIT_UPPER
    };
    let mut draw = room_rank(seed, b, f, anchor, 0xb635_b039)
        % choices.iter().map(|p| u64::from(p.3)).sum::<u64>();
    for &(painting, floor, surface, count) in choices {
        if draw < u64::from(count) {
            return Layout {
                painting,
                floor,
                surface,
            };
        }
        draw -= u64::from(count);
    }
    unreachable!()
}
pub(super) fn paint_room(
    seed: u64,
    version: u32,
    b: &BuildingPlan,
    f: &FloorPlan,
    anchor: Point,
) -> bool {
    layout(seed, version, b, f, anchor).painting
}

fn foliage(draw: u64, unit: bool, level: i8) -> PlantSpecies {
    use PlantSpecies::*;
    if unit && level == 0 {
        if draw.is_multiple_of(2) {
            SnakePlant
        } else {
            ChineseEvergreen
        }
    } else if unit {
        match draw % 66 {
            0..=16 => CastIronPlant,
            17..=33 => DragonTree,
            34..=48 => ChineseEvergreen,
            49..=58 => SnakePlant,
            _ => Ficus,
        }
    } else {
        match draw % 300 {
            0..=75 => ChineseEvergreen,
            76..=146 => SnakePlant,
            147..=211 => DragonTree,
            212..=269 => CastIronPlant,
            _ => Ficus,
        }
    }
}
fn tabletop(draw: u64, unit: bool) -> PlantSpecies {
    use PlantSpecies::*;
    if unit {
        match draw % 9 {
            0..=4 => VenusFlytrap,
            5 => Bonsai,
            6 => VioletFlowers,
            7 => Roses,
            _ => OrangePlant,
        }
    } else {
        match draw % 55 {
            0..=19 => VenusFlytrap,
            20..=34 => Bonsai,
            35..=48 => VioletFlowers,
            49..=50 => Roses,
            51..=52 => OrangePlant,
            _ => Cactus,
        }
    }
}

struct Fit<'a> {
    seed: u64,
    version: u32,
    building: &'a BuildingPlan,
    floor: &'a FloorPlan,
    slots: BTreeMap<Point, PropSlot>,
    reached: BTreeSet<Point>,
    floor_reserved: BTreeSet<Point>,
    surface_reserved: BTreeSet<Point>,
}
impl<'a> Fit<'a> {
    fn new(seed: u64, version: u32, b: &'a BuildingPlan, f: &'a FloorPlan) -> Option<Self> {
        if version < SINCE
            || !domestic(b, f)
            || !f
                .cells
                .iter()
                .any(|c| c.kind == FloorCellKind::Room(RoomKind::Living))
        {
            return None;
        }
        if let Some(expected) = b.resolved_storeys.as_deref() {
            if expected
                .floor(f.level)
                .is_none_or(|actual| !std::ptr::eq(actual, f) && actual.cells != f.cells)
            {
                return None;
            }
        } else if !f.cells.iter().any(|c| b.tiles.contains(&c.point)) {
            return None;
        }
        let slots: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, *s)).collect();
        let mut floor_reserved = BTreeSet::new();
        let mut starts = BTreeSet::new();
        if f.level == 0 {
            starts.insert(b.door);
        }
        for c in &f.cells {
            if c.kind == FloorCellKind::Door {
                for i in 0..4 {
                    let q = step(c.point, i);
                    floor_reserved.insert(q);
                    if f.cell(q).is_none() {
                        starts.insert(c.point);
                    }
                }
            }
        }
        for e in &f.edges {
            if matches!(e.kind, FloorEdgeKind::Door { .. }) {
                floor_reserved.extend([e.a, e.b]);
                if f.cell(e.a).is_none() {
                    starts.insert(e.b);
                }
                if f.cell(e.b).is_none() {
                    starts.insert(e.a);
                }
            }
        }
        if let Some(s) = b.resolved_storeys.as_deref() {
            for stair in &s.stairs {
                for end in [stair.lower, stair.upper] {
                    if end.level == f.level {
                        starts.insert(end.point);
                        floor_reserved.insert(end.point);
                        floor_reserved.extend(stair.treads);
                    }
                }
            }
        }
        let open = |p| {
            f.cell(p).is_some_and(|c| c.walkable())
                && !slots.contains_key(&p)
                && !b.domestic_blocks_at(f.level, p)
        };
        let mut reached: BTreeSet<_> = starts.into_iter().filter(|&p| open(p)).collect();
        let mut queue: VecDeque<_> = reached.iter().copied().collect();
        while let Some(p) = queue.pop_front() {
            for i in 0..4 {
                let q = step(p, i);
                if open(q)
                    && f.edge_between(p, q)
                        .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                    && reached.insert(q)
                {
                    queue.push_back(q);
                }
            }
        }
        for s in &f.props {
            floor_reserved.insert(step(s.point, s.facing));
        }
        if version >= crate::regional::UPPER_HOME_REGION_GENERATOR_VERSION
            && let Some(levels) = b.resolved_storeys.as_ref()
            && let Some(rooms) = levels.upper_home.get(&f.level)
        {
            for shelf in rooms.iter().flat_map(|r| &r.shelves) {
                floor_reserved.extend([shelf.anchor, shelf.approach]);
            }
            if version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION {
                floor_reserved.extend(
                    rooms
                        .iter()
                        .filter_map(|r| r.frontage.as_ref())
                        .flatten()
                        .map(|bay| bay.inside),
                );
            }
        }
        for fixture in b
            .domestic_rooms(f.level)
            .iter()
            .flat_map(|room| &room.fixtures)
        {
            floor_reserved.extend(fixture.working.iter().copied());
        }
        let mut surface_reserved = BTreeSet::new();
        for group in super::seating::seating_groups(seed, version, b, f) {
            if version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
                && super::upper_home::program(b, f.level, group.seats[0])
                    == Some(super::upper_home::UpperProgram::ShopSitting)
            {
                floor_reserved.extend(group.viewing_lane());
            }
            floor_reserved.extend(group.seats);
            surface_reserved.extend(group.television.map(|s| s.point));
            surface_reserved.extend(group.coffee_table.map(|s| s.point));
        }
        // Version 64 supplies the existing books, earthenware and paperwork on
        // this same physical plan. Those sockets keep their contents when a pot moves.
        surface_reserved.extend(
            room_dressings(seed, ARCHIVE, b, f)
                .into_iter()
                .filter(|m| !matches!(m.kind, DressingKind::Painting | DressingKind::Bonsai))
                .map(|m| m.anchor),
        );
        Some(Self {
            seed,
            version,
            building: b,
            floor: f,
            slots,
            reached,
            floor_reserved,
            surface_reserved,
        })
    }
    fn window(&self, p: Point, i: u8) -> bool {
        if self.version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            && let Some(bay) = crate::windows::upper_window_face(
                self.building,
                self.floor.level,
                p,
                SIDES[usize::from(i)],
            )
        {
            return bay.is_some();
        }
        let wall = step(p, i);
        if self
            .floor
            .edge_between(p, wall)
            .is_some_and(|e| e.kind == FloorEdgeKind::Window)
        {
            return true;
        }
        self.floor.cell(wall) == Some(FloorCellKind::Wall)
            && (self
                .building
                .domestic_window_side(self.seed, self.floor, wall)
                == Some(SIDES[usize::from(i)])
                || self.building.resolved_storeys.is_some()
                    && crate::windows::compact_window_bay(self.floor, wall, usize::from(i))
                        == Some(RoomKind::Living))
    }
    fn candidate(
        &self,
        p: Point,
        species: PlantSpecies,
        variant: u8,
        carried: bool,
    ) -> Option<Houseplant> {
        let f = self.floor;
        if f.cell(p) != Some(FloorCellKind::Room(RoomKind::Living)) {
            return None;
        }
        let window_facing = (0..4).find(|&i| self.window(p, i));
        let (mount, facing) = if species.floor_standing() || carried && !self.slots.contains_key(&p)
        {
            if !self.reached.contains(&p) || self.floor_reserved.contains(&p) {
                return None;
            }
            let side = window_facing
                .or_else(|| {
                    (0..4).find(|&i| {
                        let q = step(p, i);
                        f.cell(q) == Some(FloorCellKind::Wall)
                            || f.edge_between(p, q)
                                .is_some_and(|e| e.kind == FloorEdgeKind::Wall)
                    })
                })
                .or_else(|| carried.then_some(0))?;
            (PlantMount::Floor, (side + 2) % 4)
        } else {
            let s = *self.slots.get(&p)?;
            if !matches!(s.role, PropRole::Table | PropRole::Counter)
                || self.surface_reserved.contains(&p)
            {
                return None;
            }
            (PlantMount::Surface(s), s.facing)
        };
        let approach = [facing, (facing + 1) % 4, (facing + 3) % 4, (facing + 2) % 4]
            .into_iter()
            .map(|i| step(p, i))
            .find(|&q| {
                self.reached.contains(&q)
                    && f.cell(q) == Some(FloorCellKind::Room(RoomKind::Living))
                    && f.edge_between(p, q).is_none()
            })?;
        Some(Houseplant {
            building: self.building.id,
            level: f.level,
            species,
            variant,
            anchor: p,
            approach,
            facing,
            mount,
            window_facing,
        })
    }
}

/// Refit a carried specimen on the destination building and signed floor.
/// The caller owns live occupancy; existing furnishings and approaches are checked here.
pub fn placement(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
    template: &Houseplant,
    anchor: Point,
) -> Option<Houseplant> {
    if super::activity::activity_groups(building, floor.level)
        .flat_map(|g| &g.fixtures)
        .any(|s| s.point == anchor || s.approach == anchor)
        || super::activity::kitchen_cupboards(building, floor.level)
            .any(|s| s.point == anchor || s.approach == anchor)
    {
        return None;
    }
    Fit::new(seed, version, building, floor)?.candidate(
        anchor,
        template.species,
        template.variant,
        true,
    )
}

/// Registered initial placements. Each connected living room samples independently.
pub fn houseplants(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> Vec<Houseplant> {
    let primary = super::activity::primary_floor(building, floor);
    let floor = primary.as_ref();
    let Some(fit) = Fit::new(seed, version, building, floor) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut plants = Vec::new();
    for cell in &floor.cells {
        if cell.kind != FloorCellKind::Room(RoomKind::Living) || seen.contains(&cell.point) {
            continue;
        }
        let cells = floor.room_region(cell.point, |_| true);
        let Some(&key) = cells.first() else {
            continue;
        };
        let choice = layout(seed, version, building, floor, key);
        seen.extend(cells.iter().copied());
        for i in 0..choice.floor + choice.surface {
            let draw = room_rank(seed, building, floor, key, 0x656c_1234 + i as u64);
            let unit = building.kind != BuildingKind::House;
            let species = if i < choice.floor {
                foliage(draw, unit, floor.level)
            } else {
                tabletop(draw, unit)
            };
            let variant = ((draw >> 32) % 8) as u8;
            // Glazing is one possible setting. Most observed pots stand against an opaque wall.
            let (at_window, total) = match (unit, floor.level, species.floor_standing()) {
                (false, _, true) => (31, 300),
                (false, _, false) => (10, 55),
                (true, 0, _) => (1, 2),
                (true, _, true) => (5, 66),
                (true, _, false) => (1, 9),
            };
            let prefer_window =
                room_rank(seed, building, floor, key, 0x6500_9432 + i as u64) % total < at_window;
            let best = cells
                .iter()
                .filter(|&&q| !plants.iter().any(|p: &Houseplant| p.anchor == q))
                .filter_map(|&p| fit.candidate(p, species, variant, false))
                .max_by_key(|p| {
                    (
                        p.window_facing.is_some() == prefer_window,
                        room_rank(seed, building, floor, p.anchor, 0x6500_2389 + i as u64),
                        p.anchor,
                    )
                });
            if let Some(p) = best {
                plants.push(p);
            }
        }
    }
    plants.sort_by_key(|p| p.anchor);
    plants
}
