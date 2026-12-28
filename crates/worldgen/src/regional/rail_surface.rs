//! P3.5 Surface freight/passenger rail network & industrial spurs.

mod alignment;
mod crossings;
mod plan;
mod platform;
mod profile;
mod reservation;
mod stations;
#[cfg(test)]
mod tests;
mod track;
pub use alignment::{PassengerService, RailPosition};
pub use profile::{RailFinish, RailPatch, RailPlate};
pub use stations::StationAccess;

use rustc_hash::FxHashMap;

use crate::{
    CHUNK_SIZE, ChunkCoord, FixtureKind, FixtureSlot, Point, RoomKind, Terrain, Tile,
    geom::{distance_squared, in_corridor},
    region::{RegionAtlas, SettlementKind},
};

const RAIL_BIN_M: i32 = 2_048;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RailLineKind {
    Mainline,
    FreightSpur,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RailSegment {
    pub from: Point,
    pub to: Point,
    pub kind: RailLineKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RailStation {
    pub id: Point,
    pub settlement_id: u32,
    pub platform_min: Point,
    pub platform_max: Point,
}

impl RailStation {
    /// Accessible public comfort-station tile on the station platform (strictly off the track).
    pub const fn comfort_station_tile(self) -> Point {
        if self.vertical() {
            return self.at(-17, -3);
        }
        let x = self.platform_min.x + 2;
        let y = if self.platform_min.y != self.id.y {
            self.platform_min.y
        } else {
            self.platform_max.y - 1
        };
        Point::new(x, y)
    }

    /// Public restroom (`Toilet` + `Vanity`) fixture anchors on this rail station platform.
    pub const fn restroom_fixtures(self) -> [FixtureSlot; 2] {
        let base = self.comfort_station_tile();
        [
            FixtureSlot {
                point: base,
                kind: FixtureKind::Toilet,
                facing: 2,
                room: RoomKind::Bath,
            },
            FixtureSlot {
                point: if self.vertical() {
                    Point::new(base.x, base.y + 1)
                } else {
                    Point::new(base.x + 1, base.y)
                },
                kind: FixtureKind::Vanity,
                facing: 2,
                room: RoomKind::Bath,
            },
        ]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RailTileKind {
    Ballast,
    Track,
    Platform,
    BridgeDeck,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct SurfaceRailNetwork {
    segments: Vec<RailSegment>,
    stations: Vec<RailStation>,
    bins: FxHashMap<Point, Vec<usize>>,
    // Derived after siting, including on warm loads. Never serialize a
    // fitted path as the demand network for the next projection.
    #[serde(skip)]
    fitted: Option<Box<plan::Railway>>,
}

impl SurfaceRailNetwork {
    pub(crate) fn build(
        atlas: &RegionAtlas,
        grain_sites: &[Point],
        feed_mills: &[Point],
        industry_sites: &[Point],
    ) -> Self {
        let mut hubs: Vec<_> = atlas
            .settlements()
            .iter()
            .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
            .copied()
            .collect();
        if hubs.is_empty() {
            return Self::default();
        }
        hubs.sort_unstable_by_key(|s| (s.center.y, s.center.x, s.id));

        let mut stations = Vec::with_capacity(hubs.len());
        for hub in &hubs {
            // Place surface rail depot outside core blocks on the southern/western shoulder.
            let offset_x = (hub.radius / 3).clamp(160, 420);
            let station_pt = Point::new(hub.center.x - offset_x, hub.center.y + 48);
            stations.push(RailStation {
                id: station_pt,
                settlement_id: hub.id,
                platform_min: Point::new(station_pt.x - 32, station_pt.y - 3),
                platform_max: Point::new(station_pt.x + 33, station_pt.y + 4),
            });
        }

        // Minimum spanning chain across hubs for continuous regional mainline.
        let mut segments = Vec::new();
        let mut connected = vec![stations[0].id];
        let mut remaining: Vec<Point> = stations[1..].iter().map(|s| s.id).collect();
        while !remaining.is_empty() {
            let mut best: Option<(i64, usize, Point)> = None;
            for (idx, &cand) in remaining.iter().enumerate() {
                if let Some(&anchor) = connected.iter().min_by_key(|&&c| distance_squared(c, cand))
                {
                    let d2 = distance_squared(anchor, cand);
                    if best.is_none_or(|(bd, _, _)| d2 < bd) {
                        best = Some((d2, idx, anchor));
                    }
                }
            }
            if let Some((_, idx, anchor)) = best {
                let target = remaining.swap_remove(idx);
                segments.push(RailSegment {
                    from: anchor,
                    to: target,
                    kind: RailLineKind::Mainline,
                });
                connected.push(target);
            } else {
                break;
            }
        }

        // Connect industrial spurs to grain elevators, feed mills, and industrial works.
        for &site in grain_sites.iter().chain(feed_mills).chain(industry_sites) {
            if let Some(nearest) = connected
                .iter()
                .copied()
                .min_by_key(|&c| distance_squared(c, site))
                && distance_squared(nearest, site) <= 32_000i64 * 32_000
            {
                // Spur joins from a midpoint/junction on the nearest mainline node.
                segments.push(RailSegment {
                    from: nearest,
                    to: site,
                    kind: RailLineKind::FreightSpur,
                });
            }
        }

        let mut bins: FxHashMap<Point, Vec<usize>> = FxHashMap::default();
        for (idx, seg) in segments.iter().enumerate() {
            let margin = 4;
            let min = bin_at(Point::new(
                seg.from.x.min(seg.to.x) - margin,
                seg.from.y.min(seg.to.y) - margin,
            ));
            let max = bin_at(Point::new(
                seg.from.x.max(seg.to.x) + margin,
                seg.from.y.max(seg.to.y) + margin,
            ));
            for by in min.y..=max.y {
                for bx in min.x..=max.x {
                    bins.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        }

        Self {
            segments,
            stations,
            bins,
            fitted: None,
        }
    }

    pub fn segments(&self) -> &[RailSegment] {
        self.fitted.as_ref().map_or(&self.segments, |f| &f.links)
    }

    pub fn stations(&self) -> &[RailStation] {
        self.fitted.as_ref().map_or(&self.stations, |f| &f.stations)
    }

    pub fn segments_in_chunk(&self, coord: ChunkCoord) -> Vec<RailSegment> {
        if let Some(fitted) = &self.fitted {
            return fitted.in_chunk(coord);
        }
        let origin = coord.origin();
        let min = bin_at(Point::new(origin.x - 4, origin.y - 4));
        let max = bin_at(Point::new(
            origin.x + CHUNK_SIZE + 4,
            origin.y + CHUNK_SIZE + 4,
        ));
        let mut indices = Vec::new();
        for by in min.y..=max.y {
            for bx in min.x..=max.x {
                if let Some(list) = self.bins.get(&Point::new(bx, by)) {
                    indices.extend_from_slice(list);
                }
            }
        }
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .map(|i| self.segments[i])
            .filter(|seg| {
                seg.from.x.min(seg.to.x) - 4 <= origin.x + CHUNK_SIZE
                    && seg.from.x.max(seg.to.x) + 4 >= origin.x
                    && seg.from.y.min(seg.to.y) - 4 <= origin.y + CHUNK_SIZE
                    && seg.from.y.max(seg.to.y) + 4 >= origin.y
            })
            .collect()
    }

    pub fn role_at(&self, point: Point) -> Option<RailTileKind> {
        if let Some(fitted) = &self.fitted {
            return fitted.role(point);
        }
        for station in &self.stations {
            if point.x >= station.platform_min.x
                && point.x < station.platform_max.x
                && point.y >= station.platform_min.y
                && point.y < station.platform_max.y
            {
                if point.y == station.id.y {
                    return Some(RailTileKind::Track);
                }
                return Some(RailTileKind::Platform);
            }
        }
        let bin = self.bins.get(&bin_at(point))?;
        for &idx in bin {
            let seg = self.segments[idx];
            if in_corridor(point, seg.from, seg.to, 1) {
                return Some(RailTileKind::Track);
            }
            if in_corridor(point, seg.from, seg.to, 2) {
                return Some(RailTileKind::Ballast);
            }
        }
        None
    }

    pub fn tile_at(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let role = self.role_at(point)?;
        let terrain = match role {
            RailTileKind::Platform | RailTileKind::Ballast => Terrain::Pavement,
            RailTileKind::Track => Terrain::Road,
            RailTileKind::BridgeDeck => Terrain::Bridge,
        };
        Some(Tile {
            terrain,
            feature: None,
            elevation: elevation_m.min(255) as u8,
        })
    }

    pub fn blocks_ground(&self, _point: Point) -> bool {
        false
    }
}

fn bin_at(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(RAIL_BIN_M),
        point.y.div_euclid(RAIL_BIN_M),
    )
}
