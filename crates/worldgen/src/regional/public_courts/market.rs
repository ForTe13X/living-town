//! Paired market bays around a retained public passage.
use crate::{CourtTile, Feature, Point, PublicCourt, Terrain, Tile};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketPavilionKind {
    Compact,
    Extended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketStallKind {
    Produce,
    Pantry,
    Craft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketStall {
    /// Middle of the three-metre sales counter.
    pub point: Point,
    pub stand: Point,
    pub back: Point,
    /// From the counter to the signed customer contact.
    pub facing: u8,
    pub kind: MarketStallKind,
}

impl MarketStall {
    pub fn front(self) -> [Point; 3] {
        [-1, 0, 1].map(|x| Point::new(self.point.x + x, self.point.y))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketPavilionTile {
    Walk,
    Lawn,
    Planter,
    Bench,
    Stall,
    Post,
}

impl From<CourtTile> for MarketPavilionTile {
    fn from(tile: CourtTile) -> Self {
        match tile {
            CourtTile::Walk => Self::Walk,
            CourtTile::Lawn => Self::Lawn,
            CourtTile::Planter => Self::Planter,
            CourtTile::Bench => Self::Bench,
            CourtTile::Stall => Self::Stall,
        }
    }
}

impl MarketPavilionTile {
    pub const fn solid(self) -> bool {
        matches!(self, Self::Planter | Self::Bench | Self::Stall | Self::Post)
    }

    pub(super) fn project(self, elevation_m: u16) -> Tile {
        let terrain = match self {
            Self::Lawn | Self::Planter => Terrain::Grass,
            _ => Terrain::Pavement,
        };
        Tile {
            terrain,
            feature: self.solid().then_some(Feature::Wall),
            elevation: elevation_m.min(255) as u8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketPavilion {
    pub court: PublicCourt,
    pub kind: MarketPavilionKind,
    /// Half-open bounds of the roof and its level deck.
    pub min: Point,
    pub max: Point,
    pub deck_elevation_m: u16,
    pub posts: Vec<Point>,
    pub stalls: Vec<MarketStall>,
    benches: [Point; 2],
}

impl MarketPavilion {
    pub(super) fn fit(
        court: PublicCourt,
        mut supported_elevation: impl FnMut(Point) -> Option<u16>,
    ) -> Option<Self> {
        let deck_elevation_m = supported_elevation(court.id)?;
        for kind in [MarketPavilionKind::Extended, MarketPavilionKind::Compact] {
            let (half_width, half_depth, counter_row, bays): (_, _, _, &[i32]) = match kind {
                MarketPavilionKind::Compact => (8, 4, 2, &[-5, 0, 5]),
                MarketPavilionKind::Extended => (10, 5, 3, &[-7, -2, 2, 7]),
            };
            let at = |x, y| Point::new(court.id.x + x, court.id.y + y);
            let min = at(-half_width, -half_depth);
            let max = at(half_width + 1, half_depth + 1);
            if !cells(min, max).all(|point| court.tile(point).is_some())
                || !cells(min, max)
                    .all(|point| supported_elevation(point) == Some(deck_elevation_m))
                || ![-half_width - 1, half_width + 1].into_iter().all(|x| {
                    (-1..=1).all(|y| {
                        supported_elevation(at(x, y))
                            .is_some_and(|grade| deck_elevation_m.abs_diff(grade) <= 1)
                    })
                })
            {
                continue;
            }
            let mut stalls = Vec::with_capacity(2 * bays.len());
            let mut posts = Vec::with_capacity(6);
            for (side, facing) in [(-1, 2), (1, 0)] {
                for (index, &x) in bays.iter().enumerate() {
                    let from_end = if side < 0 {
                        index
                    } else {
                        bays.len() - 1 - index
                    };
                    stalls.push(MarketStall {
                        point: at(x, side * counter_row),
                        stand: at(x, side * (counter_row - 1)),
                        back: at(x, side * (counter_row + 1)),
                        facing,
                        kind: match from_end {
                            0 => MarketStallKind::Produce,
                            1 => MarketStallKind::Pantry,
                            _ => MarketStallKind::Craft,
                        },
                    });
                }
                posts.extend([-half_width, 0, half_width].map(|x| at(x, side * half_depth)));
            }
            return Some(Self {
                court,
                kind,
                min,
                max,
                deck_elevation_m,
                posts,
                stalls,
                benches: [at(-5, half_depth), at(5, -half_depth)],
            });
        }
        None
    }

    pub fn contains_roof(&self, point: Point) -> bool {
        (self.min.x..self.max.x).contains(&point.x) && (self.min.y..self.max.y).contains(&point.y)
    }

    /// A fixture is addressable from its counter or signed public contact.
    pub fn stall_at(&self, point: Point) -> Option<&MarketStall> {
        self.stalls
            .iter()
            .find(|stall| stall.point == point || stall.stand == point)
    }

    pub fn stall_front_at(&self, point: Point) -> Option<&MarketStall> {
        self.stalls
            .iter()
            .find(|stall| stall.point.y == point.y && stall.point.x.abs_diff(point.x) <= 1)
    }

    pub fn tile(&self, point: Point) -> Option<MarketPavilionTile> {
        use MarketPavilionTile::*;
        if !self.contains_roof(point) {
            return self.court.tile(point).map(MarketPavilionTile::from);
        }
        Some(if self.stall_front_at(point).is_some() {
            Stall
        } else if self.posts.contains(&point) {
            Post
        } else if self.benches.contains(&point) {
            Bench
        } else {
            Walk
        })
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, MarketPavilionTile)> + '_ {
        cells(self.court.min, self.court.max)
            .filter_map(|point| self.tile(point).map(|role| (point, role)))
    }
}

fn cells(min: Point, max: Point) -> impl Iterator<Item = Point> {
    (min.y..max.y).flat_map(move |y| (min.x..max.x).map(move |x| Point::new(x, y)))
}
