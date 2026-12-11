//! Original room dressing fitted to actual walls, working surfaces and storage.
//! The resulting objects occupy no new floor cells. A bookcase dresses its
//! original usable shelf, including its container and operating side.
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::ROOM_DRESSING_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DressingKind {
    Painting,
    Bonsai,
    Earthenware,
    Bookcase,
    Computer,
    Paperwork,
    Register,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DressingMount {
    /// From the interior anchor, facing points toward the supporting wall.
    Wall,
    /// Tenths of a tile, measured right and forward from the fixture's center.
    Furniture { lateral: i8, depth: i8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoomDressing {
    pub kind: DressingKind,
    pub anchor: Point,
    /// N, E, S, W. Furniture inherits the operating side of its actual slot.
    pub facing: u8,
    pub mount: DressingMount,
    pub variant: u8,
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn step(p: Point, side: u8) -> Point {
    let (dx, dy) = SIDES[usize::from(side)];
    Point::new(p.x + dx, p.y + dy)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

struct Fit<'a> {
    seed: u64,
    world_seed: u64,
    version: u32,
    office_inward: Option<u8>,
    floor: &'a FloorPlan,
    building: &'a BuildingPlan,
    slots: BTreeMap<Point, &'a PropSlot>,
    seating: Vec<super::seating::SeatingGroup>,
    objects: Vec<RoomDressing>,
}

impl<'a> Fit<'a> {
    fn rank(&self, p: Point, kind: DressingKind) -> u64 {
        crate::sample(self.seed, 0xd964_5770 + kind as u64, p.x, p.y)
    }

    fn surface(&mut self, s: &PropSlot, kind: DressingKind) {
        use DressingKind::*;
        let (lateral, depth) = match kind {
            Computer | Register | Earthenware => (-1, -1),
            Paperwork => (2, -1),
            Bonsai => (-2, -1),
            Bookcase => (0, 0),
            Painting => unreachable!("paintings mount on walls"),
        };
        self.objects.push(RoomDressing {
            anchor: s.point,
            facing: s.facing,
            mount: DressingMount::Furniture { lateral, depth },
            variant: (self.rank(s.point, kind) % 8) as u8,
            kind,
        });
    }

    fn accessible(&self, p: Point) -> bool {
        (0..4).any(|side| {
            let n = step(p, side);
            self.floor.cell(n).is_some_and(|c| c.walkable())
                && !self.slots.contains_key(&n)
                && self
                    .floor
                    .edge_between(p, n)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
        })
    }

    fn opaque_perimeter(&self, wall: Point, facing: u8) -> bool {
        use crate::windows::{facade_sample, office_window_bay};
        if let Some(inward) = self.office_inward {
            let (dx, dy) = SIDES[usize::from(inward)];
            let x = wall.x - self.building.door.x;
            let y = wall.y - self.building.door.y;
            let phase = (facade_sample(self.world_seed, self.building.door) % 3) as i32;
            return !office_window_bay(
                facing == (inward + 2) % 4,
                facing == inward,
                x * dy - y * dx,
                x * dx + y * dy,
                phase,
            );
        }
        self.building.kind == BuildingKind::House
            && self.floor.level == 0
            // Resolved compact/attached dwellings use centered room-span
            // glazing in addition to any operational domestic curtain bay.
            && (self.building.resolved_storeys.is_none()
                || crate::windows::compact_window_bay(self.floor,wall,usize::from(facing)).is_none())
            && self
                .building
                .domestic_window_side(self.world_seed, self.floor, wall)
                .is_none()
    }

    /// Return whether a solid supporting bay is on the exterior. Edge-based
    /// apartments store their facade on the boundary of the occupied tile.
    fn wall(&self, p: Point, facing: u8) -> Option<bool> {
        if self.version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            && let Some(bay) = crate::windows::upper_window_face(
                self.building,
                self.floor.level,
                p,
                SIDES[usize::from(facing)],
            )
        {
            return bay.is_none().then_some(true);
        }
        let wall = step(p, facing);
        match self.floor.edge_between(p, wall).map(|e| e.kind) {
            Some(FloorEdgeKind::Wall) => Some(self.floor.cell(wall).is_none()),
            Some(_) => None,
            None if self.floor.cell(wall) == Some(FloorCellKind::Wall) => {
                let exterior = self.floor.cell(step(wall, facing)).is_none();
                (!exterior || self.opaque_perimeter(wall, facing)).then_some(exterior)
            }
            None => None,
        }
    }

    fn upper_sitting(&self, cells: &BTreeSet<Point>) -> Option<&'a super::upper_home::UpperRoom> {
        if self.version < crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION {
            return None;
        }
        self.building
            .resolved_storeys
            .as_ref()?
            .upper_home
            .get(&self.floor.level)?
            .iter()
            .find(|r| {
                r.program == super::upper_home::UpperProgram::ShopSitting
                    && r.frontage.is_some()
                    && cells.contains(&r.cells[0])
            })
    }

    /// In a dwelling, first look for a retained opaque exterior face. An
    /// interior painting needs a continuous partition instead of a single bay.
    fn painting(&self, cells: &BTreeSet<Point>) -> Option<RoomDressing> {
        if let Some(room) = self.upper_sitting(cells) {
            return self.sitting_painting(cells, room, None);
        }
        let mut selected = None;
        let domestic = matches!(
            self.building.kind,
            BuildingKind::House | BuildingKind::Apartment
        );
        for &p in cells {
            let seat = self.seating.iter().find(|g| {
                (g.side_table.is_some() || g.television.is_some() || g.coffee_table.is_some())
                    && g.seats.contains(&p)
            });
            for facing in 0..4 {
                let above_seat = seat.is_some_and(|g| (g.facing + 2) % 4 == facing);
                if self.slots.contains_key(&p) && !above_seat {
                    continue;
                }
                let Some(exterior) = self.wall(p, facing) else {
                    continue;
                };
                let continuity = if domestic {
                    [1, 3]
                        .into_iter()
                        .filter(|turn| {
                            let q = step(p, (facing + turn) % 4);
                            cells.contains(&q) && self.wall(q, facing) == Some(exterior)
                        })
                        .count()
                } else {
                    0
                };
                if domestic && !exterior && continuity == 0 {
                    continue;
                }
                let beside_door = (0..4).any(|s| {
                    self.floor.cell(step(p, s)) == Some(FloorCellKind::Door)
                        || self
                            .floor
                            .edge_between(p, step(p, s))
                            .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                });
                // The far wall faces the player entering from the public door.
                // Favor a face that opens into the room and can be seen from
                // more than the adjacent tile.
                let inward = (facing + 2) % 4;
                let view = (1..=3)
                    .scan(p, |v, _| {
                        *v = step(*v, inward);
                        Some(*v)
                    })
                    .take_while(|v| self.floor.cell(*v).is_some_and(|c| c.walkable()))
                    .count();
                let (dx, dy) = SIDES[usize::from(facing)];
                let entry_facing =
                    dx * (p.x - self.building.door.x) + dy * (p.y - self.building.door.y) > 0;
                let score = (
                    // These walls remain visible from the ordinary isometric view.
                    matches!(facing, 0 | 3),
                    above_seat
                        && seat.is_some_and(|g| {
                            g.seats
                                .iter()
                                .all(|q| self.wall(*q, facing) == Some(exterior))
                        }),
                    if domestic {
                        exterior
                    } else {
                        !exterior || self.floor.edge_between(p, step(p, facing)).is_some()
                    },
                    !beside_door,
                    continuity,
                    view,
                    entry_facing,
                    std::cmp::Reverse(distance(p, self.building.door)),
                    self.rank(p, DressingKind::Painting),
                    facing,
                );
                if selected.as_ref().is_none_or(|(s, _, _)| score > *s) {
                    selected = Some((score, p, facing));
                }
            }
        }
        selected.map(|(_, anchor, facing)| self.print_at(anchor, facing))
    }

    fn print_at(&self, anchor: Point, facing: u8) -> RoomDressing {
        RoomDressing {
            kind: DressingKind::Painting,
            anchor,
            facing,
            mount: DressingMount::Wall,
            variant: (self.rank(anchor, DressingKind::Painting) % 8) as u8,
        }
    }

    /// A cabinet can take a family picture above its screen when the window
    /// group frames that wall. Other homes display art along their sitting
    /// wall or a return, with space between separate picture groups.
    fn sitting_painting(
        &self,
        cells: &BTreeSet<Point>,
        room: &super::upper_home::UpperRoom,
        first: Option<RoomDressing>,
    ) -> Option<RoomDressing> {
        let group = self
            .seating
            .iter()
            .filter(|g| cells.contains(&g.seats[0]))
            .max_by_key(|g| (g.television.is_some(), g.seats.len()))?;
        let bays = room.frontage.as_deref()?;
        let entry = room.entrance.point;
        let screen_display = group.television.is_some_and(|tv| {
            let normal = SIDES[usize::from((tv.facing + 2) % 4)];
            // In the observed upper rooms, TV and paintings share a plane
            // in seven of 25 rooms containing both. Five share a square.
            let framed = bays.len() >= 4
                && bays.iter().any(|b| {
                    b.outward == normal
                        && (b.inside.x - tv.point.x) * normal.0
                            + (b.inside.y - tv.point.y) * normal.1
                            == 0
                });
            framed || !bays.is_empty() && self.rank(entry, DressingKind::Painting).is_multiple_of(4)
        });
        let mut selected = None;
        for &p in cells {
            for outward in 0..4 {
                let Some(exterior) = self.wall(p, outward) else {
                    continue;
                };
                let (dx, dy) = SIDES[usize::from(outward)];
                let on_screen_wall = group.television.is_some_and(|tv| {
                    (tv.facing + 2) % 4 == outward
                        && (tv.point.x - p.x) * dx + (tv.point.y - p.y) * dy == 0
                });
                let above_tv = on_screen_wall && group.television.is_some_and(|tv| tv.point == p);
                let above_sofa = (group.facing + 2) % 4 == outward && group.seats.contains(&p);
                if self.slots.contains_key(&p) && !(above_tv || above_sofa) {
                    continue;
                }
                let seat = group.seats[0];
                let faces_seat = (p.x - seat.x) * dx + (p.y - seat.y) * dy > 0;
                let enters_view = (p.x - entry.x) * dx + (p.y - entry.y) * dy > 0;
                if let Some(first) = first {
                    let separation = if first.facing == outward { 4 } else { 3 };
                    if distance(p, first.anchor) < separation || !faces_seat || !enters_view {
                        continue;
                    }
                }
                let score = (
                    on_screen_wall == screen_display,
                    matches!(outward, 0 | 3),
                    above_tv && screen_display,
                    !screen_display
                        && [1, 3].into_iter().all(|side| {
                            let next = step(p, (outward + side) % 4);
                            cells.contains(&next) && self.wall(next, outward) == Some(exterior)
                        }),
                    above_sofa || faces_seat,
                    enters_view,
                    exterior,
                    std::cmp::Reverse(group.television.map_or(0, |tv| distance(p, tv.point))),
                    self.rank(p, DressingKind::Painting),
                    outward,
                );
                if selected.as_ref().is_none_or(|(s, _, _)| score > *s) {
                    selected = Some((score, p, outward));
                }
            }
        }
        selected.map(|(_, p, facing)| self.print_at(p, facing))
    }
}

/// Fit each connected room separately. A reception desk's terminal and its
/// neighboring plant are selected across the public counter as a whole, even
/// when the central entrance aisle splits the reception floor into two zones.
pub fn room_dressings(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> Vec<RoomDressing> {
    if version < ROOM_DRESSING_REGION_GENERATOR_VERSION {
        return Vec::new();
    }
    let primary = super::activity::primary_floor(building, floor);
    let floor = primary.as_ref();
    use DressingKind::*;
    use PropRole::{Counter, Shelf, Table};
    use RoomKind::{Kitchen, Living, Meeting, Reading, Reception, Retail, Staff, Storage};
    let mut fit = Fit {
        world_seed: seed,
        version,
        office_inward: None,
        seed: crate::sample(
            seed,
            floor.level as i64 as u64 ^ 0x0005_4a12,
            building.id.x,
            building.id.y,
        ),
        floor,
        building,
        slots: floor.props.iter().map(|s| (s.point, s)).collect(),
        seating: super::seating::seating_groups(seed, version, building, floor),
        objects: Vec::new(),
    };
    if version >= crate::regional::BANK_BRANCH_REGION_GENERATOR_VERSION
        && building.civic_venue() == Some(crate::regional::CivicVenue::Bank)
        && floor.level == 0
    {
        // Bank equipment, the planted desk end and pictures use signed branch
        // sockets. Its office case still participates in the shared book stock.
        for shelf in floor
            .props
            .iter()
            .filter(|s| s.role == Shelf && floor.cell(s.point) == Some(FloorCellKind::Room(Staff)))
        {
            fit.surface(shelf, Bookcase);
        }
        return fit.objects;
    }
    if building.kind == BuildingKind::Hospital
        && version >= crate::regional::CLINICAL_ALCOVE_REGION_GENERATOR_VERSION
    {
        // The oak bookcase, where fitted, stands against the same wall at the
        // end of the two-place waiting sofa. Its shelf is a real stock container.
        let cases: Vec<_> = fit
            .seating
            .iter()
            .filter(|g| g.form == super::seating::SeatForm::Sofa)
            .filter_map(|g| {
                let [a, b] = g.seats.as_slice() else {
                    return None;
                };
                let p = Point::new(2 * a.x - b.x, 2 * a.y - b.y);
                fit.slots.get(&p).copied().filter(|s| {
                    s.role == Shelf
                        && s.facing == g.facing
                        && floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation))
                })
            })
            .collect();
        for case in cases {
            fit.surface(case, Bookcase);
        }
    }
    let reception: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Room(Reception))
        .map(|c| c.point)
        .collect();
    let office = building.kind == BuildingKind::Civic
        && !reception.is_empty()
        && floor
            .cells
            .iter()
            .any(|c| c.kind == FloorCellKind::Room(Reading));
    if office && floor.level == 0 && building.storeys == 1 {
        fit.office_inward = (0..4).find(|&side| {
            matches!(
                floor.cell(step(building.door, side)),
                Some(FloorCellKind::Room(
                    RoomKind::Reception | RoomKind::Circulation
                ))
            )
        });
    }
    let fitted_home = version >= crate::regional::HOUSEPLANT_REGION_GENERATOR_VERSION
        && super::houseplants::domestic(building, floor);
    let household_plants = if fitted_home {
        super::houseplants::houseplants(seed, version, building, floor)
    } else {
        Vec::new()
    };
    let mut visited = BTreeSet::new();
    for cell in &floor.cells {
        let FloorCellKind::Room(
            room @ (Kitchen | Living | Meeting | Reading | Reception | Retail | Staff | Storage),
        ) = cell.kind
        else {
            continue;
        };
        if visited.contains(&cell.point) {
            continue;
        }
        let cells = if room == Reception {
            reception.clone()
        } else {
            floor.room_region(cell.point, |_| true)
        };
        visited.extend(cells.iter().copied());
        // Older lodging plans label the check-in lobby as a meeting room.
        // Only the room reached directly through the main door gets a terminal.
        let arrival_counter = version
            >= crate::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION
            && floor.level == 0
            && matches!(building.kind, BuildingKind::Motel | BuildingKind::Hotel)
            && room == Meeting
            && (cells.contains(&building.door)
                || (0..4).any(|d| {
                    let inside = step(building.door, d);
                    cells.contains(&inside) && floor.edge_between(building.door, inside).is_none()
                }))
            && cells
                .iter()
                .any(|p| fit.slots.get(p).is_some_and(|s| s.role == Counter));
        let gallery_reception = arrival_counter
            && building.kind == BuildingKind::Motel
            && building.storeys == 2
            && version >= crate::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION;
        let room = if arrival_counter { Reception } else { room };
        let mut slots: Vec<_> = cells
            .iter()
            .filter_map(|p| fit.slots.get(p).copied())
            .filter(|s| matches!(s.role, Table | Shelf | Counter) && fit.accessible(s.point))
            .collect();
        slots.sort_unstable_by_key(|s| (fit.rank(s.point, Paperwork), s.point));
        if (matches!(room, Reception | Living | Retail | Meeting)
            || room == Reading && reception.is_empty())
            && (!fitted_home
                || room != Living
                || super::houseplants::paint_room(
                    seed,
                    version,
                    building,
                    floor,
                    *cells.first().unwrap(),
                ))
            && let Some(picture) = fit.painting(&cells)
        {
            fit.objects.push(picture);
            if let Some(r) = fit.upper_sitting(&cells)
                && let Some(bays) = &r.frontage
                && (bays.iter().any(|b| b.outward.0 != 0) && bays.iter().any(|b| b.outward.1 != 0)
                    || r.cells.len() >= 18 && !picture.variant.is_multiple_of(4))
                && let Some(detail) = fit.sitting_painting(&cells, r, Some(picture))
            {
                fit.objects.push(detail);
            }
            if gallery_reception
                && let Some(second) = fit.painting(
                    &cells
                        .iter()
                        .copied()
                        .filter(|p| distance(*p, picture.anchor) >= 3)
                        .collect(),
                )
            {
                fit.objects.push(second);
            }
        }
        if let Some(shelf) = slots
            .iter()
            .copied()
            .filter(|s| s.role == Shelf)
            .min_by_key(|s| {
                (
                    s.point == building.supply,
                    fit.rank(s.point, Bookcase),
                    s.point,
                )
            })
            && (matches!(room, Reading | Living | Meeting)
                || room == Storage && office
                || gallery_reception)
        {
            fit.surface(shelf, Bookcase);
        }
        let tops: Vec<_> = slots
            .iter()
            .copied()
            .filter(|s| {
                matches!(s.role, Table | Counter)
                    && !fit.seating.iter().any(|g| {
                        g.television.is_some_and(|t| t.point == s.point)
                            || g.coffee_table.is_some_and(|t| t.point == s.point)
                    })
            })
            .collect();
        match room {
            Reception => {
                // The terminal anchors service; the paired counter end takes the larger plant.
                let mut tops = tops;
                tops.sort_unstable_by_key(|s| {
                    (s.role != Counter, distance(s.point, building.door), s.point)
                });
                let desk_computer = gallery_reception
                    && crate::motel::GalleryReception::select(seed, building.id)
                        == crate::motel::GalleryReception::DeskComputer;
                if let Some(counter) = tops.first() {
                    fit.surface(
                        counter,
                        if gallery_reception {
                            Register
                        } else {
                            Computer
                        },
                    );
                    if !desk_computer {
                        fit.surface(counter, Paperwork);
                    }
                }
                let end = if gallery_reception {
                    tops.iter().find(|s| s.role == Table)
                } else {
                    tops.get(1)
                };
                if let Some(end) = end {
                    if desk_computer {
                        fit.surface(end, Computer);
                        fit.surface(end, Paperwork);
                    } else {
                        let vessel =
                            gallery_reception && fit.rank(end.point, Earthenware).is_multiple_of(3);
                        fit.surface(end, if vessel { Earthenware } else { Bonsai });
                    }
                }
            }
            Reading => {
                for (i, desk) in tops.iter().enumerate() {
                    // One writing station in each group stays available for ledgers.
                    if i % 4 != 3 {
                        fit.surface(desk, Computer);
                    }
                    if i % 3 != 2 || i % 4 == 3 {
                        fit.surface(desk, Paperwork);
                    }
                }
            }
            Kitchen | Staff => {
                if let Some(s) = tops.iter().find(|s| s.role == Counter).or(tops.first()) {
                    fit.surface(s, Earthenware);
                }
            }
            Living | Meeting => {
                let mut tops = tops;
                if room == Living && !fit.seating.is_empty() {
                    tops.sort_by_key(|s| {
                        !fit.seating
                            .iter()
                            .any(|group| group.side_table == Some(s.point))
                    });
                }
                if fitted_home && room == Living {
                    for p in household_plants.iter().filter(|p| {
                        p.species == super::houseplants::PlantSpecies::Bonsai
                            && cells.contains(&p.anchor)
                    }) {
                        if let super::houseplants::PlantMount::Surface(s) = p.mount {
                            fit.surface(&s, Bonsai);
                        }
                    }
                } else if let Some(s) = tops.first() {
                    fit.surface(s, if room == Living { Bonsai } else { Paperwork });
                }
                if let Some(s) = tops.get(1) {
                    fit.surface(s, if room == Living { Earthenware } else { Bonsai });
                }
            }
            Retail => {
                // Use wood display tables, leaving checkouts and shelf stock undisturbed.
                let tables: Vec<_> = tops.iter().filter(|s| s.role == Table).collect();
                if let Some(s) = tables.first() {
                    fit.surface(s, Earthenware);
                }
                if let Some(s) = tables.get(1) {
                    fit.surface(s, Bonsai);
                }
            }
            _ => {}
        }
    }
    if version >= crate::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION {
        for shelf in super::lodging::guest_rooms(building, floor.level)
            .iter()
            .filter_map(|room| room.bookshelf)
        {
            fit.surface(&shelf, Bookcase);
        }
    }
    fit.objects
        .sort_unstable_by_key(|d| (d.anchor, d.kind, d.facing));
    fit.objects
}
