//! Public east–west passages within a city block.

use crate::{Point, sample};

use super::{Block, District, Rect};

const COURT_SITE: u64 = 0xc612_1f9e_9149_15a7;
const COURT_FABRIC: u64 = 0x9d17_e90b_5c24_c34f;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CourtKind {
    Garden,
    Market,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CourtTile {
    Walk,
    Lawn,
    Planter,
    Bench,
    Stall,
}

impl CourtTile {
    pub const fn solid(self) -> bool {
        matches!(self, Self::Planter | Self::Bench | Self::Stall)
    }
}

/// One independently accessible public space. The bounds are half-open
/// and enclose the approach paths as well as the widened courtyard.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PublicCourt {
    /// Stable site ID at the center of the widened area.
    pub id: Point,
    pub min: Point,
    pub max: Point,
    /// Centers of the west and east entrances, on the block's sidewalks.
    pub entrances: [Point; 2],
    pub kind: CourtKind,
    half_width: u8,
}

impl PublicCourt {
    pub fn tile(self, point: Point) -> Option<CourtTile> {
        if !(Rect {
            min: self.min,
            max: self.max,
        })
        .contains(point)
        {
            return None;
        }
        let x = (point.x - self.id.x).abs();
        let y = (point.y - self.id.y).abs();
        if y <= 1 {
            return Some(CourtTile::Walk);
        }

        let width = i32::from(self.half_width);
        let depth = self.id.y - self.min.y;
        match self.kind {
            CourtKind::Garden => {
                let bevel = width + depth - 2;
                if x > width || x + y > bevel {
                    return None;
                }
                Some(match (x, y) {
                    (7, 3) => CourtTile::Planter,
                    (4, 2) => CourtTile::Bench,
                    _ if x <= 2 || x == width || y == depth || x + y == bevel => CourtTile::Walk,
                    _ => CourtTile::Lawn,
                })
            }
            CourtKind::Market => {
                let edge = if y >= depth - 1 { width - 3 } else { width };
                if x > edge {
                    return None;
                }
                Some(match (x, y) {
                    (2 | 7, 3) => CourtTile::Stall,
                    (5, 4) => CourtTile::Bench,
                    (9, 2) => CourtTile::Planter,
                    _ => CourtTile::Walk,
                })
            }
        }
    }

    pub fn tiles(self) -> impl Iterator<Item = (Point, CourtTile)> {
        (self.min.y..self.max.y).flat_map(move |y| {
            (self.min.x..self.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.tile(point).map(|tile| (point, tile))
            })
        })
    }
}

impl District {
    /// Proposes a court without inspecting buildings, water or arterial
    /// overlays. A caller admits the footprint after resolving those layers.
    pub(crate) fn court_candidate(self, block: Block) -> Option<PublicCourt> {
        let roll = sample(self.seed, COURT_SITE, block.key.x, block.key.y);
        if roll % 100 >= 32 {
            return None;
        }

        let fabric = sample(
            self.seed,
            COURT_FABRIC,
            block.key.x.div_euclid(3),
            block.key.y.div_euclid(3),
        );
        let (kind, width, depth) = if fabric % 100 < 36 {
            (CourtKind::Market, 11, 4)
        } else {
            (CourtKind::Garden, 9, 5)
        };
        let half_width = width + ((roll >> 8) % 3) as u8;
        let half_depth = depth + ((roll >> 16) & 1) as i32;
        let rect = block.rect;
        let id = Point::new(
            rect.min.x + (rect.max.x - rect.min.x) / 2,
            rect.min.y + (rect.max.y - rect.min.y) / 2,
        );
        let west = rect.min.x + self.half_street;
        let east = rect.max.x - self.half_street;
        let shoulder = i32::from(half_width) + 3;
        let clearance = half_depth + self.half_street + 2;
        if west > id.x - shoulder
            || east < id.x + shoulder
            || id.y - rect.min.y < clearance
            || rect.max.y - id.y < clearance
        {
            return None;
        }

        Some(PublicCourt {
            id,
            min: Point::new(west, id.y - half_depth),
            max: Point::new(east + 1, id.y + half_depth + 1),
            entrances: [Point::new(west, id.y), Point::new(east, id.y)],
            kind,
            half_width,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    use crate::{
        district::Ground,
        region::{Settlement, SettlementKind},
    };

    use super::*;

    #[test]
    fn courts_connect_signed_sidewalks_and_keep_furnishings_off_the_through_path() {
        let district = District::new(
            731,
            Settlement {
                id: 43,
                center: Point::new(-12, -52),
                kind: SettlementKind::Metro,
                radius: 1_000,
            },
        );
        let mut fabrics = BTreeMap::new();
        let mut gardens = 0;
        let mut markets = 0;
        for y in -5_i32..=5 {
            for x in -5_i32..=5 {
                let block = district.block(Point::new(x, y));
                let Some(court) = district.court_candidate(block) else {
                    continue;
                };
                assert_eq!(district.court_candidate(block), Some(court));
                let fabric = (x.div_euclid(3), y.div_euclid(3));
                let previous = fabrics.entry(fabric).or_insert(court.kind);
                assert_eq!(*previous, court.kind);
                let [west, east] = court.entrances;
                assert_ne!(west.chunk(), east.chunk());
                assert_eq!(west.x, court.min.x);
                assert_eq!(east.x + 1, court.max.x);
                assert_eq!(west.y, east.y);
                for point in [west, east] {
                    assert!(district.ground(block, point) == Ground::Sidewalk);
                    assert_eq!(court.tile(point), Some(CourtTile::Walk));
                    for offset in [-2, 2] {
                        let beside = Point::new(point.x, point.y + offset);
                        assert!(district.ground(block, beside) == Ground::Sidewalk);
                        assert_eq!(court.tile(beside), None);
                    }
                }
                assert_eq!(court.tile(court.max), None);
                for x in west.x..=east.x {
                    for y in west.y - 1..=west.y + 1 {
                        assert_eq!(court.tile(Point::new(x, y)), Some(CourtTile::Walk));
                    }
                }

                let walkable = reachable(court, west);
                assert!(walkable.contains(&east));
                let mut visits = BTreeSet::new();
                let mut lawn = 0;
                let mut stalls = 0;
                let mut benches = 0;
                let mut planters = 0;
                for (point, tile) in court.tiles() {
                    assert!(visits.insert(point));
                    assert_eq!(court.tile(point), Some(tile));
                    assert_eq!(district.block_at(point).key, block.key);
                    assert!(district.ground(block, point) != Ground::Street);
                    assert_eq!(walkable.contains(&point), !tile.solid());
                    if tile.solid() {
                        assert!(
                            neighbours(point)
                                .into_iter()
                                .any(|next| walkable.contains(&next))
                        );
                    }
                    match tile {
                        CourtTile::Lawn => lawn += 1,
                        CourtTile::Stall => stalls += 1,
                        CourtTile::Bench => benches += 1,
                        CourtTile::Planter => planters += 1,
                        CourtTile::Walk => {}
                    }
                }
                assert_eq!(walkable.len() + stalls + benches + planters, visits.len());
                assert_eq!((benches, planters), (4, 4));
                match court.kind {
                    CourtKind::Garden => {
                        gardens += 1;
                        assert!(lawn >= 40 && stalls == 0);
                    }
                    CourtKind::Market => {
                        markets += 1;
                        assert_eq!((lawn, stalls), (0, 8));
                    }
                }
            }
        }
        assert!(gardens > 5 && markets > 5);
        assert!((22..=46).contains(&(gardens + markets)));
    }

    fn reachable(court: PublicCourt, start: Point) -> BTreeSet<Point> {
        let mut frontier = VecDeque::from([start]);
        let mut seen = BTreeSet::new();
        while let Some(point) = frontier.pop_front() {
            if court.tile(point).is_some_and(|tile| !tile.solid()) && seen.insert(point) {
                frontier.extend(neighbours(point));
            }
        }
        seen
    }

    fn neighbours(point: Point) -> [Point; 4] {
        [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
    }
}
