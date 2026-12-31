//! Immutable post-siting rail projection. Keep the source tree for cache
//! compatibility. The fitted network owns the operating routes, freight
//! branches, station footprints and the spatial index of real track.
use super::{alignment::*, stations::*, *};
use crate::{ChunkCoord, regional::RegionalWorld};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

const BIN: i32 = 128;
fn bin(p: Point) -> Point {
    Point::new(p.x.div_euclid(BIN), p.y.div_euclid(BIN))
}

#[derive(Default)]
pub(super) struct Railway {
    pub(super) services: Vec<PassengerService>,
    pub(super) accesses: Vec<StationAccess>,
    pub(super) stations: Vec<RailStation>,
    pub(super) links: Vec<RailSegment>,
    pub(super) segments: Vec<RailSegment>,
    bins: FxHashMap<Point, Vec<usize>>,
    boarding: FxHashMap<Point, Vec<usize>>,
    pub(super) bridges: crate::regional::bridges::BridgeIndex,
}

impl Railway {
    pub(super) fn build(world: &RegionalWorld) -> Self {
        let raw = &world.surface_rail;
        let accesses: Vec<_> = raw.stations.par_iter().map(|s| site(world, *s)).collect();
        let stations: Vec<_> = accesses.iter().map(|p| p.station).collect();
        let mut network = Self {
            stations,
            accesses,
            ..Self::default()
        };
        let mut tracks = track::TrackBuilder::default();
        for s in &network.stations {
            // A terminating carriage occupies both sides of its centre.
            tracks.add(&[s.at(-24, 0), s.id, s.at(24, 0)], RailLineKind::Mainline);
        }
        let relocate: FxHashMap<_, _> = raw
            .stations
            .iter()
            .zip(network.stations.iter())
            .map(|(a, b)| (a.id, *b))
            .collect();
        let blocks: Vec<_> = world
            .non_grid_towns()
            .iter()
            .map(|t| Reserve {
                center: at(t.center),
                radius: t.actual_graph_radius_m() + 3.,
            })
            .collect();
        // A rooted tree introduces exactly one new destination at each
        // edge. A departure station shared by several trains cannot serve
        // as their identity. The first route retains its old root key.
        for seg in raw
            .segments
            .iter()
            .filter(|s| s.kind == RailLineKind::Mainline)
        {
            let from = relocate[&seg.from];
            let to = relocate[&seg.to];
            let id = if network.services.is_empty() {
                seg.from
            } else {
                seg.to
            };
            let line = route(from.id, to.id, Some(from), Some(to), &blocks);
            tracks.add(&line, seg.kind);
            network.links.push(RailSegment {
                from: from.id,
                to: to.id,
                kind: seg.kind,
            });
            network
                .services
                .push(PassengerService::new(id, [seg.from, seg.to], line));
        }
        // Grow a tree of sidings at each hub. Adjacent grain elevators
        // can share a long freight lead before diverging at the industry.
        for raw_station in &raw.stations {
            let station = relocate[&raw_station.id];
            let mut ends: Vec<_> = raw
                .segments
                .iter()
                .filter(|s| s.kind == RailLineKind::FreightSpur && s.from == raw_station.id)
                .map(|s| s.to)
                .collect();
            ends.sort_unstable();
            ends.dedup();
            let mut yards = vec![station.id];
            while !ends.is_empty() {
                let Some((_, from, to)) = yards
                    .iter()
                    .flat_map(|&a| ends.iter().map(move |&b| (distance_squared(a, b), a, b)))
                    .min()
                else {
                    break;
                };
                let source = (from == station.id).then_some(station);
                let line = route(from, to, source, None, &blocks);
                tracks.add(&line, RailLineKind::FreightSpur);
                network.links.push(RailSegment {
                    from,
                    to,
                    kind: RailLineKind::FreightSpur,
                });
                ends.retain(|&p| p != to);
                yards.push(to);
            }
        }
        for (i, a) in network.accesses.iter().enumerate() {
            let station = bin(a.station.id);
            let street = bin(a.street);
            for z in station.y.min(street.y) - 1..=station.y.max(street.y) + 1 {
                for x in station.x.min(street.x) - 1..=station.x.max(street.x) + 1 {
                    network
                        .boarding
                        .entry(Point::new(x, z))
                        .or_default()
                        .push(i);
                }
            }
        }
        for segment in tracks.finish() {
            network.index(segment);
        }
        network
    }

    fn index(&mut self, seg: RailSegment) {
        let idx = self.segments.len();
        self.segments.push(seg);
        let n = (seg
            .from
            .x
            .abs_diff(seg.to.x)
            .max(seg.from.y.abs_diff(seg.to.y)))
        .div_ceil(BIN as u32)
        .max(1);
        let a = at(seg.from);
        let d = delta(at(seg.to), a);
        for i in 0..=n {
            let p = bin(grid(add(a, d, f64::from(i) / f64::from(n))));
            for z in p.y - 1..=p.y + 1 {
                for x in p.x - 1..=p.x + 1 {
                    let key = Point::new(x, z);
                    let list = self.bins.entry(key).or_default();
                    if list.last() != Some(&idx) {
                        list.push(idx);
                    }
                }
            }
        }
    }

    pub(super) fn accesses_near(&self, p: Point) -> impl Iterator<Item = StationAccess> + '_ {
        self.boarding
            .get(&bin(p))
            .into_iter()
            .flatten()
            .map(|&i| self.accesses[i])
    }

    pub(super) fn segments_near(&self, p: Point) -> impl Iterator<Item = RailSegment> + '_ {
        self.bins
            .get(&bin(p))
            .into_iter()
            .flatten()
            .map(|i| self.segments[*i])
    }

    pub(super) fn in_chunk(&self, c: ChunkCoord) -> Vec<RailSegment> {
        let o = c.origin();
        let p = Point::new(o.x + CHUNK_SIZE / 2, o.y + CHUNK_SIZE / 2);
        self.segments_near(p)
            .filter(|s| in_corridor(p, s.from, s.to, 23))
            .collect()
    }

    pub(super) fn role(&self, p: Point) -> Option<RailTileKind> {
        if let Some(station) = self
            .accesses_near(p)
            .map(|a| a.station)
            .find(|st| st.contains(p, 0))
        {
            return Some(if station.local(p)[1].abs() <= 1 {
                RailTileKind::Track
            } else {
                RailTileKind::Platform
            });
        }
        let mut role = None;
        for s in self.segments_near(p) {
            if in_corridor(p, s.from, s.to, 1) {
                return Some(RailTileKind::Track);
            }
            if in_corridor(p, s.from, s.to, 2) {
                role = Some(RailTileKind::Ballast);
            }
        }
        role
    }
}

impl RegionalWorld {
    pub(in crate::regional) fn fit_railway(&mut self) {
        self.surface_rail.fitted = Some(Box::new(Railway::build(self)));
        self.transit_hooks = Default::default();
    }

    pub fn passenger_services(&self) -> &[PassengerService] {
        self.surface_rail
            .fitted
            .as_ref()
            .map_or(&[], |r| r.services.as_slice())
    }

    pub fn station_accesses(&self) -> &[StationAccess] {
        self.surface_rail
            .fitted
            .as_ref()
            .map_or(&[], |r| r.accesses.as_slice())
    }

    pub fn passenger_service(&self, id: Point) -> Option<&PassengerService> {
        let routes = self.passenger_services();
        routes.iter().find(|s| s.id == id).or_else(|| {
            routes
                .iter()
                .find(|s| s.stops.contains(&id) || s.original.contains(&id))
        })
    }
}
