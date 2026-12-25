//! Public green spaces fitted to existing common land and inhabited street fronts.

use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, VecDeque};

use crate::{FixtureKind, FixtureSlot, Point, RoomKind, region::SettlementKind, sample};

use super::{TractParcel, TractParcelKind, TractTile};

mod pause_court;
mod planting;
pub use pause_court::{ParkPauseCourt, ParkPauseCourtSize, ParkPauseSeat};
pub use planting::{ParkPlant, ParkPlantKind};

const PARK_PROGRAM: u64 = 0x9e23_8194_a54d_d8b7;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ParkKind {
    VillageGreen,
    FormalGarden,
    NeighborhoodSquare,
}

#[derive(Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NeighborhoodPark {
    pub kind: ParkKind,
    /// A public walk in the center of the green.
    pub center: Point,
    /// Two distinct public sidewalk connections.
    pub entrances: [Point; 2],
    /// Nearest occupied thresholds reached on the adjoining pedestrian network.
    pub frontages: Vec<Point>,
    pub pavilion: Option<ParkPavilion>,
    pub min: Point,
    /// Exclusive upper bound including both entrance walks.
    pub max: Point,
    surfaces: BTreeMap<Point, TractTile>,
    planting: Option<BTreeMap<Point, ParkPlant>>,
    compact_birch: Option<Point>,
    pause_court: Option<ParkPauseCourt>,
}

impl std::fmt::Debug for NeighborhoodPark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut result = f.debug_struct("NeighborhoodPark");
        result
            .field("kind", &self.kind)
            .field("center", &self.center)
            .field("entrances", &self.entrances)
            .field("frontages", &self.frontages)
            .field("pavilion", &self.pavilion)
            .field("min", &self.min)
            .field("max", &self.max)
            .field("surfaces", &self.surfaces)
            .field("planting", &self.planting)
            .field("compact_birch", &self.compact_birch);
        if let Some(court) = &self.pause_court {
            result.field("pause_court", court);
        }
        result.finish()
    }
}

impl NeighborhoodPark {
    pub fn pause_court(&self) -> Option<&ParkPauseCourt> {
        self.pause_court.as_ref()
    }

    /// Walkable public park comfort-station anchor situated on an accessible park path
    /// beside the shelter pavilion or central green.
    pub fn comfort_station(&self) -> Option<Point> {
        let target = self.pavilion.map_or(self.center, |p| p.center);
        self.surfaces
            .iter()
            .filter_map(|(&pt, &tile)| (tile == TractTile::Path).then_some(pt))
            .min_by_key(|&pt| {
                (
                    pt.x.abs_diff(target.x) + pt.y.abs_diff(target.y),
                    pt.y,
                    pt.x,
                )
            })
    }

    /// Accessible public comfort-station restroom fixtures (`Toilet` + `Vanity`) for this park.
    pub fn restroom_fixtures(&self) -> Vec<FixtureSlot> {
        let Some(base) = self.comfort_station() else {
            return Vec::new();
        };
        let vanity_pt = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| Point::new(base.x + dx, base.y + dy))
            .find(|&p| self.tile(p) == Some(TractTile::Path))
            .unwrap_or(base);
        vec![
            FixtureSlot {
                point: base,
                kind: FixtureKind::Toilet,
                facing: 0,
                room: RoomKind::Bath,
            },
            FixtureSlot {
                point: vanity_pt,
                kind: FixtureKind::Vanity,
                facing: 0,
                room: RoomKind::Bath,
            },
        ]
    }

    pub fn tile(&self, point: Point) -> Option<TractTile> {
        if !(self.min.x..self.max.x).contains(&point.x)
            || !(self.min.y..self.max.y).contains(&point.y)
        {
            return None;
        }
        self.surfaces.get(&point).copied()
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, TractTile)> + '_ {
        self.surfaces.iter().map(|(&p, &role)| (p, role))
    }

    /// A complete site's managed plants. Older generator versions use their
    /// original ground dressing and have no placement records.
    pub fn plants(&self) -> impl Iterator<Item = &ParkPlant> {
        self.planting.iter().flat_map(|plants| plants.values())
    }

    pub fn plant_at(&self, point: Point) -> Option<&ParkPlant> {
        self.planting.as_ref()?.get(&point)
    }

    /// The compact birch admitted to a supplemental pocket, when it fits.
    pub fn compact_birch(&self) -> Option<&ParkPlant> {
        self.plant_at(self.compact_birch?)
    }

    pub fn has_managed_planting(&self) -> bool {
        self.planting.is_some()
    }

    /// Shortest signed walks from the sidewalk mouths to the center path.
    pub fn entrance_steps(&self) -> [Option<u16>; 2] {
        self.entrances.map(|gate| {
            public_distances([gate], &|p| self.tile(p))
                .get(&self.center)
                .copied()
        })
    }

    /// A compound can move one frontage while the park's gates and surfaces
    /// stay fixed. Admit the change only when every listed threshold still has
    /// a route on the public pedestrian network.
    pub(in crate::regional) fn compound_frontages(
        &self,
        former: Point,
        new_public_doors: [Point; 2],
        tile: impl Fn(Point) -> Option<TractTile>,
    ) -> Option<Vec<Point>> {
        let distances = public_distances(self.entrances, &tile);
        let distance = |door: Point| -> Option<u16> {
            if tile(door) != Some(TractTile::Door) {
                return None;
            }
            [(0, 1), (1, 0), (0, -1), (-1, 0)]
                .into_iter()
                .filter_map(|(dx, dy)| distances.get(&Point::new(door.x + dx, door.y + dy)))
                .copied()
                .min()
        };
        self.frontages
            .iter()
            .map(|&door| {
                if door != former {
                    return distance(door).map(|_| door);
                }
                if new_public_doors.contains(&door) && distance(door).is_some() {
                    return Some(door);
                }
                new_public_doors
                    .into_iter()
                    .filter_map(|new| distance(new).map(|steps| (steps, new)))
                    .min()
                    .map(|(_, new)| new)
            })
            .collect()
    }

    pub(super) fn fit(
        seed: u64,
        version: u32,
        tier: SettlementKind,
        parcels: &[TractParcel],
        base: impl Fn(Point) -> Option<TractTile>,
    ) -> Option<Self> {
        let commons = parcels
            .iter()
            .find(|p| p.kind == TractParcelKind::Commons)?;
        Self::fit_commons(
            seed,
            version,
            tier,
            parcels,
            commons,
            base,
            None::<fn(Point) -> bool>,
        )
    }

    pub(super) fn fit_commons(
        seed: u64,
        version: u32,
        tier: SettlementKind,
        parcels: &[TractParcel],
        commons: &TractParcel,
        base: impl Fn(Point) -> Option<TractTile>,
        pocket_sightline: Option<impl Fn(Point) -> bool>,
    ) -> Option<Self> {
        let frame = ParkFrame::new(commons);
        if frame.width < 8 || frame.depth < 6 {
            return None;
        }
        let dwellings: usize = parcels
            .iter()
            .filter_map(TractParcel::plan_ref)
            .map(|plan| plan.dwellings.len())
            .sum();
        let draw = sample(seed, PARK_PROGRAM, commons.id.x, commons.id.y);
        let kind = match tier {
            SettlementKind::Village => ParkKind::VillageGreen,
            _ if dwellings >= 8 || tier == SettlementKind::Metro => ParkKind::NeighborhoodSquare,
            SettlementKind::Town if draw.is_multiple_of(2) => ParkKind::VillageGreen,
            _ => ParkKind::FormalGarden,
        };
        let is_pocket = pocket_sightline.is_some();
        let keep_open = |p| pocket_sightline.as_ref().is_some_and(|open| open(p));

        let gates = [frame.width / 4, frame.width - 1 - frame.width / 4];
        let mut entrances = [commons.id; 2];
        let mut surfaces = BTreeMap::new();
        for u in 0..frame.width {
            for v in 0..frame.depth {
                let point = frame.at(u, v);
                let tile = match base(point)? {
                    TractTile::Path => TractTile::Path,
                    TractTile::Lawn | TractTile::Meadow | TractTile::Planting => {
                        if is_pocket {
                            frame.pocket_surface(u, v, gates)
                        } else {
                            frame.surface(u, v, gates, kind)
                        }
                    }
                    _ => return None,
                };
                surfaces.insert(
                    point,
                    if tile == TractTile::Planting && keep_open(point) {
                        TractTile::Lawn
                    } else {
                        tile
                    },
                );
            }
        }
        for (index, u) in gates.into_iter().enumerate() {
            let gate = (1..=12).find_map(|outside| {
                let point = frame.at(u, -outside);
                (base(point) == Some(TractTile::Sidewalk)).then_some((point, outside))
            })?;
            for outside in 1..gate.1 {
                let point = frame.at(u, -outside);
                if !matches!(
                    base(point),
                    Some(TractTile::Meadow | TractTile::Lawn | TractTile::Path)
                ) {
                    return None;
                }
                surfaces.insert(point, TractTile::Path);
            }
            entrances[index] = gate.0;
        }
        let frontages = public_frontages(entrances, parcels, &base);
        if frontages.len() < 2 {
            return None;
        }
        let pavilion = frame.fit_pavilion(&mut surfaces, &keep_open);
        place_benches(seed, kind, &mut surfaces, &keep_open);
        let mut min = commons.min;
        let mut max = commons.max;
        for gate in entrances {
            min.x = min.x.min(gate.x);
            min.y = min.y.min(gate.y);
            max.x = max.x.max(gate.x + 1);
            max.y = max.y.max(gate.y + 1);
        }
        let center = frame.at(frame.width / 2, frame.depth / 2);
        let mut compact_birch = None;
        let planting = (version >= super::MANAGED_PARK_REGION_GENERATOR_VERSION).then(|| {
            // Existing planting rules already keep both roots and the full
            // envelopes away from paths. Guard the sightline in that same
            // placement mask and restore the actual bare lawn afterward.
            let lawn: Vec<_> = surfaces
                .iter_mut()
                .filter_map(|(&p, role)| {
                    (*role == TractTile::Lawn && keep_open(p)).then(|| {
                        *role = TractTile::Path;
                        p
                    })
                })
                .collect();
            let plants = if is_pocket
                && version >= super::POCKET_BIRCH_REGION_GENERATOR_VERSION
                && let Some((at, planting)) =
                    planting::compact_birch(seed, center, kind, entrances, pavilion, &mut surfaces)
            {
                compact_birch = Some(at);
                planting
            } else {
                planting::fit(
                    seed,
                    version,
                    center,
                    kind,
                    entrances,
                    pavilion,
                    &mut surfaces,
                )
            };
            for p in lawn {
                surfaces.insert(p, TractTile::Lawn);
            }
            plants
        });
        let pause_court = if version >= super::PARK_PAUSE_COURT_REGION_GENERATOR_VERSION {
            planting.as_ref().and_then(|plants| {
                pause_court::fit(
                    center,
                    entrances,
                    pavilion,
                    plants,
                    &keep_open,
                    &mut surfaces,
                )
            })
        } else {
            None
        };
        Some(Self {
            kind,
            center,
            entrances,
            frontages,
            pavilion,
            min,
            max,
            surfaces,
            planting,
            compact_birch,
            pause_court,
        })
    }
}

/// A five-by-three metre open shelter. Every roof cell is owned by its ground chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkPavilion {
    pub center: Point,
    pub forward: [i32; 2],
}

impl ParkPavilion {
    pub fn roof_cell(self, point: Point) -> Option<(i32, i32)> {
        let x = point.x - self.center.x;
        let y = point.y - self.center.y;
        let [dx, dy] = self.forward;
        let (u, v) = (dy * x - dx * y, dx * x + dy * y);
        (u.abs() <= 2 && v.abs() <= 1).then_some((u, v))
    }
}

/// Measure the frontage parallel to its street, with depth extending into its parcel.
struct ParkFrame {
    corner: Point,
    forward: [i32; 2],
    width: i32,
    depth: i32,
}

impl ParkFrame {
    fn new(parcel: &TractParcel) -> Self {
        let [dx, dy] = parcel.forward;
        let corner = Point::new(
            if dx + dy > 0 {
                parcel.min.x
            } else {
                parcel.max.x - 1
            },
            if dy - dx > 0 {
                parcel.min.y
            } else {
                parcel.max.y - 1
            },
        );
        let (w, h) = (parcel.max.x - parcel.min.x, parcel.max.y - parcel.min.y);
        Self {
            corner,
            forward: parcel.forward,
            width: w * dy.abs() + h * dx.abs(),
            depth: w * dx.abs() + h * dy.abs(),
        }
    }

    fn at(&self, u: i32, v: i32) -> Point {
        let [dx, dy] = self.forward;
        Point::new(
            self.corner.x + dy * u + dx * v,
            self.corner.y - dx * u + dy * v,
        )
    }

    fn fit_pavilion(
        &self,
        surfaces: &mut BTreeMap<Point, TractTile>,
        keep_open: &impl Fn(Point) -> bool,
    ) -> Option<ParkPavilion> {
        // Span a public walk. Each of the four piers must land in open ground,
        // and the shelter may not consume a previously paved route.
        for v in (2..self.depth - 2).rev() {
            for u in 3..self.width - 3 {
                let center = self.at(u, v);
                if surfaces.get(&center) != Some(&TractTile::Path) {
                    continue;
                }
                if (u - 2..=u + 2).any(|x| (v - 1..=v + 1).any(|y| keep_open(self.at(x, y)))) {
                    continue;
                }
                let piers =
                    [(-2, -1), (2, -1), (-2, 1), (2, 1)].map(|(x, y)| self.at(u + x, v + y));
                if piers
                    .iter()
                    .all(|p| surfaces.get(p) == Some(&TractTile::Lawn))
                {
                    for p in piers {
                        surfaces.insert(p, TractTile::PavilionPost);
                    }
                    return Some(ParkPavilion {
                        center,
                        forward: self.forward,
                    });
                }
            }
        }
        None
    }

    fn surface(&self, u: i32, v: i32, [left, right]: [i32; 2], kind: ParkKind) -> TractTile {
        let half = self.depth / 2;
        let across = (u - self.width / 2).abs();
        let along = (v - half).abs();
        let end = self.depth - 2;
        let gate_walk = (u == left || u == right) && v <= half;
        let ring = ((u == 1 || u == self.width - 2) && (2..=end).contains(&v))
            || ((v == 2 || v == end) && (1..self.width - 1).contains(&u));
        let main_walk = along <= i32::from(kind == ParkKind::NeighborhoodSquare);
        let paved = match kind {
            ParkKind::VillageGreen => ring || (across == 0 && v >= half && v <= end),
            ParkKind::FormalGarden => ring || (across == 0 && (2..=end).contains(&v)),
            ParkKind::NeighborhoodSquare => {
                ring || (across <= self.width / 5 && along <= self.depth / 4)
            }
        };
        if gate_walk || main_walk || paved {
            return TractTile::Path;
        }
        let planted = match kind {
            ParkKind::VillageGreen => v == end - 2 && u % 6 == 3,
            ParkKind::FormalGarden => {
                (across == left.saturating_sub(2).max(2) || across == left)
                    && along >= 3
                    && v >= 4
                    && v < end - 1
                    && v % 5 != 0
            }
            ParkKind::NeighborhoodSquare => (u == 3 || u == self.width - 4) && v % 5 == 3,
        };
        if planted {
            TractTile::Planting
        } else {
            TractTile::Lawn
        }
    }

    fn pocket_surface(&self, u: i32, v: i32, [left, right]: [i32; 2]) -> TractTile {
        let middle = self.depth / 2;
        let join = middle - 1;
        if ((u == left || u == right) && v < join)
            || (v == join && (left..=right).contains(&u))
            || (v == middle && u == self.width / 2)
        {
            TractTile::Path
        } else if v >= self.depth - 2 {
            TractTile::Planting
        } else {
            TractTile::Lawn
        }
    }
}

fn place_benches(
    seed: u64,
    kind: ParkKind,
    surfaces: &mut BTreeMap<Point, TractTile>,
    keep_open: &impl Fn(Point) -> bool,
) {
    let mut sites = Vec::new();
    for (&point, &tile) in surfaces.iter() {
        if tile != TractTile::Lawn || keep_open(point) {
            continue;
        }
        if let Some(facing) = [[1, 0], [0, 1], [-1, 0], [0, -1]]
            .into_iter()
            .find(|[dx, dy]| {
                surfaces.get(&Point::new(point.x + dx, point.y + dy)) == Some(&TractTile::Path)
            })
        {
            sites.push((
                sample(seed, PARK_PROGRAM.rotate_left(21), point.x, point.y),
                point,
                facing,
            ));
        }
    }
    sites.sort_unstable();
    let count = match kind {
        ParkKind::VillageGreen => 3,
        ParkKind::FormalGarden => 5,
        ParkKind::NeighborhoodSquare => 6,
    };
    let mut seats: Vec<Point> = Vec::new();
    for (_, point, facing) in sites {
        if seats
            .iter()
            .any(|p| p.x.abs_diff(point.x) + p.y.abs_diff(point.y) < 4)
        {
            continue;
        }
        surfaces.insert(point, TractTile::ParkBench { facing });
        seats.push(point);
        if seats.len() == count {
            break;
        }
    }
}

/// Only existing public paths and sidewalks may serve front doors. Do not cross
/// a road, private lawn, planted bed or building to count a nearby address.
fn public_frontages(
    gates: [Point; 2],
    parcels: &[TractParcel],
    base: &impl Fn(Point) -> Option<TractTile>,
) -> Vec<Point> {
    let distance = public_distances(gates, base);
    let mut fronts: Vec<_> = parcels
        .iter()
        .filter(|p| {
            p.plan_ref().is_some()
                && p.approach.x.abs_diff(p.id.x) + p.approach.y.abs_diff(p.id.y) == 1
        })
        .filter_map(|p| distance.get(&p.approach).map(|&steps| (steps, p.id)))
        .collect();
    fronts.sort_unstable();
    fronts.into_iter().take(4).map(|(_, id)| id).collect()
}

fn public_distances<const N: usize>(
    gates: [Point; N],
    base: &impl Fn(Point) -> Option<TractTile>,
) -> FxHashMap<Point, u16> {
    let mut distance: FxHashMap<_, _> = gates.into_iter().map(|p| (p, 0_u16)).collect();
    let mut queue = VecDeque::from(gates);
    while let Some(p) = queue.pop_front() {
        let length = distance[&p] + 1;
        if length > 160 {
            continue;
        }
        for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if let std::collections::hash_map::Entry::Vacant(entry) = distance.entry(next)
                && matches!(base(next), Some(TractTile::Path | TractTile::Sidewalk))
            {
                entry.insert(length);
                queue.push_back(next);
            }
        }
    }
    distance
}
