//! Set out a small paved pause off an existing public park walk.
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{Point, regional::landscape::envelope_clear};

use super::{ParkPavilion, ParkPlant, TractTile, public_distances};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const BENCH_GAP: u32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParkPauseCourtSize {
    Single,
    Paired,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkPauseSeat {
    pub bench: Point,
    /// From the bench toward the paved working side.
    pub facing: [i32; 2],
    pub stand: Point,
    /// Ordered walk from the existing join to the bench's clear standing side.
    pub approach: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkPauseCourt {
    pub size: ParkPauseCourtSize,
    pub join: Point,
    /// Complete new surface, including the solid bench cells.
    pub cells: Vec<Point>,
    pub seats: Vec<ParkPauseSeat>,
}

impl ParkPauseCourt {
    fn tile(&self, p: Point) -> Option<TractTile> {
        if !self.cells.contains(&p) {
            return None;
        }
        Some(
            self.seats
                .iter()
                .find(|seat| seat.bench == p)
                .map_or(TractTile::Path, |seat| TractTile::ParkBench {
                    facing: seat.facing,
                }),
        )
    }
}

pub(super) fn fit(
    center: Point,
    entrances: [Point; 2],
    pavilion: Option<ParkPavilion>,
    plants: &BTreeMap<Point, ParkPlant>,
    keep_open: &impl Fn(Point) -> bool,
    surfaces: &mut BTreeMap<Point, TractTile>,
) -> Option<ParkPauseCourt> {
    let mut paths: Vec<_> = surfaces
        .iter()
        .filter_map(|(&p, &tile)| (tile == TractTile::Path).then_some(p))
        .collect();
    paths.sort_unstable_by_key(|&p| (distance(p, center), p));
    let existing_benches: Vec<_> = surfaces
        .iter()
        .filter_map(|(&p, &tile)| matches!(tile, TractTile::ParkBench { .. }).then_some(p))
        .collect();
    let before = entrances.map(|gate| public_distances([gate], &|p| surfaces.get(&p).copied()));
    if before.iter().any(|walk| !walk.contains_key(&center)) {
        return None;
    }

    let form = |cells: &[Point]| {
        cells.iter().all(|&p| {
            entrances.into_iter().all(|gate| distance(gate, p) > 1)
                && pavilion.is_none_or(|roof| roof.roof_cell(p).is_none())
        }) && plants.values().all(|plant| {
            envelope_clear(plant.at, i32::from(plant.radius_dm), |p| {
                !cells.contains(&p)
            })
        })
    };
    let may_place = |p| {
        !keep_open(p)
            && existing_benches
                .iter()
                .all(|&bench| distance(bench, p) >= BENCH_GAP)
    };
    let retains_walks = |court: &ParkPauseCourt| {
        entrances.into_iter().zip(&before).all(|(gate, old)| {
            let now = public_distances([gate], &|p| {
                court.tile(p).or_else(|| surfaces.get(&p).copied())
            });
            paths.iter().all(|p| old.get(p) == now.get(p))
        })
    };

    for (size, reuse) in [
        (ParkPauseCourtSize::Paired, false),
        (ParkPauseCourtSize::Single, false),
        (ParkPauseCourtSize::Single, true),
    ] {
        let width = if size == ParkPauseCourtSize::Paired {
            3
        } else {
            2
        };
        for &join in &paths {
            for inward in SIDES {
                for shift in 0..width {
                    let pad = Pad {
                        join,
                        inward,
                        width,
                        shift,
                    };
                    let cells = pad.cells();
                    if !cells.iter().all(|p| {
                        matches!(
                            surfaces.get(p),
                            Some(TractTile::Lawn | TractTile::ParkBench { .. })
                        )
                    }) || !form(&cells)
                    {
                        continue;
                    }
                    let old_seats: Vec<_> = cells
                        .iter()
                        .copied()
                        .filter(|p| existing_benches.contains(p))
                        .collect();
                    let court = match (reuse, old_seats.as_slice(), size) {
                        (false, [], ParkPauseCourtSize::Paired) => {
                            let positions = [pad.at(0, 2), pad.at(width - 1, 2)];
                            positions
                                .into_iter()
                                .all(may_place)
                                .then(|| pad.court(size, &positions.map(|p| (p, pad.outward()))))
                                .flatten()
                        }
                        (false, [], ParkPauseCourtSize::Single) => {
                            [pad.at(0, 2), pad.at(width - 1, 2)]
                                .into_iter()
                                .filter(|&p| may_place(p))
                                .find_map(|p| pad.court(size, &[(p, pad.outward())]))
                        }
                        (true, [bench], _) if !keep_open(*bench) => SIDES
                            .into_iter()
                            .find_map(|face| pad.court(size, &[(*bench, face)])),
                        _ => None,
                    };
                    let Some(court) = court.filter(&retains_walks) else {
                        continue;
                    };
                    for &p in &court.cells {
                        if let Some(tile) = court.tile(p) {
                            surfaces.insert(p, tile);
                        }
                    }
                    return Some(court);
                }
            }
        }
    }
    None
}

struct Pad {
    join: Point,
    inward: [i32; 2],
    width: i32,
    shift: i32,
}

impl Pad {
    fn outward(&self) -> [i32; 2] {
        let [dx, dy] = self.inward;
        [-dx, -dy]
    }

    fn at(&self, u: i32, v: i32) -> Point {
        let [dx, dy] = self.inward;
        let lateral = u - self.shift;
        step(self.join, [dx * v + dy * lateral, dy * v - dx * lateral])
    }

    fn cells(&self) -> Vec<Point> {
        (0..self.width)
            .flat_map(|u| (1..=2).map(move |v| self.at(u, v)))
            .collect()
    }

    fn court(
        &self,
        size: ParkPauseCourtSize,
        benches: &[(Point, [i32; 2])],
    ) -> Option<ParkPauseCourt> {
        let mut cells = self.cells();
        cells.sort_unstable();
        let solids: BTreeSet<_> = benches.iter().map(|&(p, _)| p).collect();
        let graph = public_distances([self.join], &|p| {
            (cells.contains(&p) && !solids.contains(&p)).then_some(TractTile::Path)
        });
        if graph.len() != cells.len() + 1 - benches.len() {
            return None;
        }
        let seats = benches
            .iter()
            .map(|&(bench, facing)| {
                let stand = step(bench, facing);
                if !cells.contains(&stand) {
                    return None;
                }
                Some(ParkPauseSeat {
                    bench,
                    facing,
                    stand,
                    approach: route(self.join, stand, &graph)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ParkPauseCourt {
            size,
            join: self.join,
            cells,
            seats,
        })
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn step(p: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn route(join: Point, mut p: Point, graph: &FxHashMap<Point, u16>) -> Option<Vec<Point>> {
    let mut length = *graph.get(&p)?;
    let mut path = vec![p];
    while length > 0 {
        length -= 1;
        p = SIDES
            .into_iter()
            .map(|side| step(p, side))
            .find(|prior| graph.get(prior) == Some(&length))?;
        path.push(p);
    }
    if p != join {
        return None;
    }
    path.reverse();
    Some(path)
}
