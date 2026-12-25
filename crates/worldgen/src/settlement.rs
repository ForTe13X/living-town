use crate::{Feature, Point, Terrain, Tile, WORLD_LIMIT, ease, sample};

pub(crate) mod assembly;

const ROAD_SPACING: i32 = 104;
const ROAD_HALF_WIDTH: i32 = 1;
const ROAD_X: u64 = 0xb927_7b27_5985_6cc7;
const ROAD_Y: u64 = 0xd091_baa8_015e_da57;
const PLOT_CHANCE: u64 = 0x2c8a_915f_3278_18a9;
const PLOT_LAYOUT: u64 = 0xdcc0_fbf7_6bce_d5c3;
const RELAY_X: i32 = 88;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum OutpostKind {
    Storehouse,
    FieldStation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Outpost {
    pub kind: OutpostKind,
    pub door: Point,
    pub supply: Point,
}

pub(crate) struct RoadPosition {
    pub(crate) sector_x: i32,
    pub(crate) row: i32,
    horizontal_y: i32,
    vertical_x: i32,
}

impl RoadPosition {
    pub(crate) fn at(seed: u64, point: Point) -> Self {
        let row = nearest_road(point.y);
        let column = nearest_road(point.x);
        Self {
            row,
            sector_x: point.x.div_euclid(ROAD_SPACING),
            horizontal_y: centerline(seed, ROAD_Y, point.x, row),
            vertical_x: centerline(seed, ROAD_X, point.y, column),
        }
    }

    pub(crate) fn is_road(&self, point: Point) -> bool {
        (self.horizontal_y - point.y).abs() <= ROAD_HALF_WIDTH
            || (self.vertical_x - point.x).abs() <= ROAD_HALF_WIDTH
    }
}

fn nearest_road(axis: i32) -> i32 {
    (axis + ROAD_SPACING / 2).div_euclid(ROAD_SPACING)
}

fn centerline(seed: u64, salt: u64, along: i32, road: i32) -> i32 {
    let section = along.div_euclid(ROAD_SPACING);
    let progress = along.rem_euclid(ROAD_SPACING);
    let id = sample(seed, salt, section, road);
    let crest = 38 + (id % 29) as i32;
    let bend = ((id >> 8) % 33) as i32 - 16;
    let offset = if progress <= crest {
        ease(0, bend, progress, crest)
    } else {
        ease(bend, 0, progress - crest, ROAD_SPACING - crest)
    };
    // Both axes hit their exact lattice coordinate at each junction. Each
    // bend travels at most one tile laterally per tile along, so all lane
    // strips share at least two cardinally adjacent cells.
    road * ROAD_SPACING + offset
}

pub(crate) fn relay(seed: u64) -> Point {
    Point::new(RELAY_X, centerline(seed, ROAD_Y, RELAY_X, 0))
}

#[derive(Clone, Copy)]
pub(crate) struct Plot {
    center_x: i32,
    road_y: i32,
    frontage_y: i32,
    facing: i32,
    half_width: i32,
    depth: i32,
    wing: i32,
    kind: OutpostKind,
}

impl Plot {
    pub(crate) fn first(seed: u64) -> Self {
        Self::create(seed, 0, 0)
    }

    pub(crate) fn in_sector(seed: u64, x: i32, row: i32) -> Option<Self> {
        let limit = WORLD_LIMIT / ROAD_SPACING + 1;
        if !(-limit..=limit).contains(&x) || !(-limit..=limit).contains(&row) {
            return None;
        }
        if (row == 0 && (x == 0 || x == 1)) || sample(seed, PLOT_CHANCE, x, row) % 100 < 42 {
            Some(Self::create(seed, x, row))
        } else {
            None
        }
    }

    fn create(seed: u64, x: i32, row: i32) -> Self {
        let layout = sample(seed, PLOT_LAYOUT, x, row);
        let center_x = x * ROAD_SPACING + 40 + (layout % 23) as i32;
        let road_y = centerline(seed, ROAD_Y, center_x, row);
        let facing = if layout & 0x100 != 0 { -1 } else { 1 };
        let base_kind = sample(seed, PLOT_LAYOUT, 0, 0) & 0x200 != 0;
        let is_station = if row == 0 && x == 1 {
            !base_kind
        } else {
            layout & 0x200 != 0
        };
        let (kind, half_width, depth) = if is_station {
            (
                OutpostKind::FieldStation,
                4,
                8 + ((layout >> 11) % 3) as i32,
            )
        } else {
            (
                OutpostKind::Storehouse,
                5 + ((layout >> 13) % 3) as i32,
                7 + ((layout >> 17) % 3) as i32,
            )
        };
        Self {
            center_x,
            road_y,
            frontage_y: road_y + facing * 12,
            facing,
            half_width,
            depth,
            wing: if layout & 0x4000 != 0 { -1 } else { 1 },
            kind,
        }
    }

    pub(crate) fn door(self) -> Point {
        Point::new(self.center_x, self.frontage_y)
    }

    pub(crate) fn supply(self) -> Point {
        let side = if self.kind == OutpostKind::FieldStation {
            self.wing * 4
        } else {
            self.wing * 3
        };
        Point::new(self.center_x + side, self.frontage_y + self.facing * 4)
    }

    pub(crate) fn outpost(self) -> Outpost {
        Outpost {
            kind: self.kind,
            door: self.door(),
            supply: self.supply(),
        }
    }

    fn contains(self, x: i32, depth: i32) -> bool {
        let main_room = x.abs() <= self.half_width && (0..=self.depth).contains(&depth);
        let station_wing = self.kind == OutpostKind::FieldStation
            && (3..=7).contains(&(x * self.wing))
            && (2..=self.depth - 2).contains(&depth);
        main_room || station_wing
    }

    pub(crate) fn tile(self, point: Point) -> Option<Tile> {
        let x = point.x - self.center_x;
        let depth = (point.y - self.frontage_y) * self.facing;
        if x.abs() <= 1 && (point.y - self.road_y) * self.facing >= -1 && depth < 0 {
            return Some(Tile {
                terrain: Terrain::Road,
                feature: None,
                elevation: 128,
            });
        }
        if !self.contains(x, depth) {
            return None;
        }
        let feature = if point == self.door() {
            Some(Feature::Door)
        } else if point == self.supply() {
            Some(Feature::Supply)
        } else if [
            (x - 1, depth),
            (x + 1, depth),
            (x, depth - 1),
            (x, depth + 1),
        ]
        .into_iter()
        .any(|(x, depth)| !self.contains(x, depth))
        {
            Some(Feature::Wall)
        } else {
            None
        };
        Some(Tile {
            terrain: Terrain::Floor,
            feature,
            elevation: 128,
        })
    }
}
