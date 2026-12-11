//! Metal inspection deck and second stair beside a working saw line.
use super::{FactoryMachine, FactoryMachineKind, FactorySector, IndustrialSite};
use crate::{
    Point, PropRole, PropSlot, RoomKind,
    storeys::{
        FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan, StairFlight, StoreyPosition,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MillGallery {
    site: IndustrialSite,
}

impl IndustrialSite {
    pub fn mill_gallery(self) -> Option<MillGallery> {
        self.has_mill_gallery.then_some(MillGallery { site: self })
    }

    pub(in crate::regional) fn fit_mill_gallery(&mut self) {
        // Keep the rear stockroom clear of the saw deck and leave the original
        // transfer opening through the partition that supports its transverse beams.
        if self.factory != Some(FactorySector::WoodProducts) || self.stock_front - self.front <= 14
        {
            return;
        }
        let gallery = MillGallery { site: *self };
        let first = gallery.stairs()[0];
        let clear = |p| {
            let (x, y) = self.local(p);
            self.grade(x, y).walkable()
                && self.grade_slot(x, y).is_none()
                && self.machines().all(|m| m.operator != p)
        };
        self.has_mill_gallery = clear(first.lower.point)
            && first.treads.into_iter().all(clear)
            && clear(first.upper.point);
    }
}

impl MillGallery {
    fn at(self, x: i32, row: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: self.site.world(x, self.site.front + row),
            level,
        }
    }

    fn local(self, point: Point) -> (i32, i32) {
        let (x, y) = self.site.local(point);
        (x, y - self.site.front)
    }

    /// The two real flights turn on the inspection deck. On each flight the
    /// three tread squares have headroom cut out of the destination storey.
    pub fn stairs(self) -> [StairFlight; 2] {
        [
            StairFlight {
                lower: self.at(0, 9, 0),
                upper: self.at(-4, 9, 1),
                treads: [-1, -2, -3].map(|x| self.at(x, 9, 0).point),
            },
            StairFlight {
                lower: self.at(-6, 11, 1),
                upper: self.at(-6, 7, 2),
                treads: [10, 9, 8].map(|row| self.at(-6, row, 1).point),
            },
        ]
    }

    pub fn overlook(self) -> StoreyPosition {
        self.at(-9, 4, 1)
    }

    /// Each pair is one contiguous wooden worktable with two usable surfaces.
    pub fn tables(self) -> [[Point; 2]; 2] {
        [-8, -6].map(|start| [start, start + 1].map(|x| self.at(x, 5, 1).point))
    }

    /// The two stock-bearing bays of the steel rack share a frame.
    pub fn rack(self) -> [Point; 2] {
        [12, 13].map(|row| self.at(-4, row, 1).point)
    }

    fn fixture(self, at: StoreyPosition) -> Option<PropSlot> {
        if at.level != 1 {
            return None;
        }
        let back = match self.site.forward {
            [0, 1] => 0,
            [-1, 0] => 1,
            [0, -1] => 2,
            _ => 3,
        };
        let (role, facing) = if self.rack().contains(&at.point) {
            (PropRole::Shelf, (back + 3) % 4)
        } else if self.tables().iter().any(|pair| pair.contains(&at.point)) {
            (PropRole::Table, (back + 2) % 4)
        } else {
            // Two seats share the worktables; the other pair looks through the
            // open long rail toward timber entering the saw below.
            let facing = match self.local(at.point) {
                (-7, 6) => (back + 1) % 4,
                (-6, 6) => back,
                (-9, 8 | 10) => (back + 3) % 4,
                _ => return None,
            };
            (PropRole::Chair, facing)
        };
        Some(PropSlot {
            point: at.point,
            role,
            facing,
        })
    }

    pub fn machine_below(self) -> FactoryMachine {
        self.site
            .machines()
            .find(|m| m.kind == FactoryMachineKind::HeadSaw)
            .expect("a fitted wood-products gallery overlooks its head saw")
    }

    /// Membership of the room volume is independent of whether a square carries a floor.
    pub fn in_room(self, at: StoreyPosition) -> bool {
        let (x, y) = self.site.local(at.point);
        match at.level {
            0 => x.abs() < self.site.half_width && y > self.site.front && y < self.site.back,
            1 => x.abs() < self.site.half_width && y > self.site.front && y < self.site.stock_front,
            2 => (-8..=-6).contains(&x) && (6..=10).contains(&(y - self.site.front)),
            _ => false,
        }
    }

    fn has_wall(self, at: StoreyPosition, to: StoreyPosition) -> bool {
        match at.level {
            // Extend an existing stockroom partition where it backs the inspection deck.
            1 => {
                self.supports(at)
                    && !self.supports(to)
                    && self.site.tile(to.point) == Some(super::IndustryTile::Wall)
            }
            2 => {
                self.in_room(at) && !self.in_room(to) && {
                    let stair = self.stairs()[1];
                    !(at.point == stair.treads[0] && to.point == stair.lower.point)
                }
            }
            _ => false,
        }
    }

    /// Neighbor beyond each structural wall, including the small landing's enclosure.
    pub fn wall_neighbors(self, at: StoreyPosition) -> impl Iterator<Item = Point> {
        [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter_map(move |(dx, dy)| {
                let point = Point::new(at.point.x + dx, at.point.y + dy);
                self.has_wall(
                    at,
                    StoreyPosition {
                        point,
                        level: at.level,
                    },
                )
                .then_some(point)
            })
    }

    /// Each supported square carries grating on +1 or concrete on +2.
    pub fn supports(self, at: StoreyPosition) -> bool {
        let (x, row) = self.local(at.point);
        match at.level {
            1 => (-9..=-4).contains(&x) && (4..=14).contains(&row),
            2 => (-8..=-6).contains(&x) && (6..=10).contains(&row) && !(x == -6 && row >= 8),
            _ => false,
        }
    }

    /// Unfloored air inside the grade shell, including holes for stair treads.
    pub fn is_opening(self, at: StoreyPosition) -> bool {
        let (x, y) = self.site.local(at.point);
        (1..=2).contains(&at.level)
            && x.abs() < self.site.half_width
            && y > self.site.front
            && y < self.site.back
            && !self.supports(at)
    }

    /// Neighbor across each exposed edge. The head of each flight has a passable gate.
    pub fn rail_neighbors(self, at: StoreyPosition) -> impl Iterator<Item = Point> {
        let stairs = self.stairs();
        let supported = self.supports(at);
        [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter_map(move |(dx, dy)| {
                let point = Point::new(at.point.x + dx, at.point.y + dy);
                (supported
                    && self.is_opening(StoreyPosition {
                        point,
                        level: at.level,
                    })
                    && !self.has_wall(
                        at,
                        StoreyPosition {
                            point,
                            level: at.level,
                        },
                    )
                    && !stairs.iter().any(|s| s.upper == at && s.treads[2] == point))
                .then_some(point)
            })
    }

    pub(super) fn floor(self, level: i8) -> FloorPlan {
        let mut cells = vec![];
        let mut props = vec![];
        // The upper warehouse room describes the machine bay's air as well as
        // its deck. The level-two room covers only a landing and its three treads.
        let (left, right, front, back) = if level == 1 {
            (
                1 - self.site.half_width,
                self.site.half_width - 1,
                1,
                self.site.stock_front - self.site.front - 1,
            )
        } else {
            (-8, -6, 6, 10)
        };
        for row in front..=back {
            for x in left..=right {
                let at = self.at(x, row, level);
                let kind = if self.supports(at) {
                    let fixture = self.fixture(at);
                    props.extend(fixture);
                    FloorCellKind::Room(if fixture.is_some_and(|s| s.role == PropRole::Shelf) {
                        RoomKind::Storage
                    } else if level == 2
                        || self.stairs().iter().any(|s| s.lower == at || s.upper == at)
                    {
                        RoomKind::Circulation
                    } else {
                        RoomKind::Workshop
                    })
                } else {
                    FloorCellKind::Opening
                };
                cells.push(FloorCell {
                    point: at.point,
                    kind,
                });
            }
        }
        let mut edges: Vec<_> = cells
            .iter()
            .flat_map(|c| {
                let p = c.point;
                self.wall_neighbors(StoreyPosition { point: p, level })
                    .map(move |q| FloorEdge::new(p, q, FloorEdgeKind::Wall))
            })
            .collect();
        edges.sort_unstable();
        cells.sort_unstable_by_key(|c| c.point);
        props.sort_unstable_by_key(|p| p.point);
        FloorPlan {
            level,
            cells,
            props,
            edges,
        }
    }
}
