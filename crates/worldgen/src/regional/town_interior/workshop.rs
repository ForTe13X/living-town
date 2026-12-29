//! Programme the industrial hall once the room, landings and all fittings
//! are fixed. The envelope works for any tenant. The nearest stores and
//! dispatch route are measured through the actual aisle graph.
use super::*;
use std::{cmp::Reverse, collections::VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BenchUse {
    Processing,
    Intake,
    Packing,
}

impl BenchUse {
    /// From a workbench centre, in millimetres, along its operator side.
    pub const DEPTH_MM: i32 = 700;
    /// Allow the worker to centre up on a left- or right-mounted panel.
    pub const SIDE_MM: i32 = 315;
}

impl TownFloor {
    pub fn bench_use(&self, p: Point) -> Option<BenchUse> {
        self.benches
            .binary_search_by_key(&p, |&(at, _)| at)
            .ok()
            .map(|i| self.benches[i].1)
    }
}

fn approach(f: &FixturePlacement, start: Local) -> FloorRect {
    let [x, z] = f.bounds.center();
    let [u, v] = rotate([0, BenchUse::DEPTH_MM], f.quarter_turns);
    let [w, d] = oriented_size([BenchUse::SIDE_MM, 0], f.quarter_turns);
    FloorRect {
        min: [start[0].min(x + u - w), start[1].min(z + v - d)],
        max: [start[0].max(x + u + w), start[1].max(z + v + d)],
    }
}

/// Each open edge is one carrying step. The destination may be any store
/// in the department. Upper floors receive supplies via the stair.
fn distances(paths: &[[usize; 4]], starts: &[usize]) -> Vec<usize> {
    let mut steps = vec![usize::MAX; paths.len()];
    let mut q = VecDeque::new();
    for &i in starts {
        q.push_back(i);
        steps[i] = 0;
    }
    while let Some(i) = q.pop_front() {
        for &j in &paths[i] {
            if j != usize::MAX && steps[j] == usize::MAX {
                steps[j] = steps[i] + 1;
                q.push_back(j);
            }
        }
    }
    steps
}

struct Candidate {
    point: Point,
    sweep: FloorRect,
    drift: i64,
    intake: usize,
    packing: usize,
}

pub(super) fn plan(survey: &Plate, floor: &TownFloor) -> Vec<(Point, BenchUse)> {
    use BenchUse::*;
    use NonGridBuildingRole::WorkshopIndustrial as Industrial;
    let mut paths = vec![[usize::MAX; 4]; survey.nodes.len()];
    for (i, j, d) in survey.edges() {
        if floor.exits[i] & (1 << d) != 0 {
            paths[i][d] = j;
            paths[j][d ^ 2] = i;
        }
    }
    let exit = if floor.start_level == 0 {
        survey.entry
    } else {
        survey.stair.expect("upper landing")
    };
    let mut stores: Vec<_> = floor
        .fixtures
        .iter()
        .filter(|f| {
            f.kind == NonGridFixtureKind::RetailShelf
                && floor.department(Industrial, f.room) == Some(TownDepartment::Stores)
        })
        .map(|f| survey.index(f.point))
        .collect();
    if stores.is_empty() {
        stores.push(exit);
    }
    let packing = distances(&paths, &[exit]);
    let intake = distances(&paths, &stores);
    let mut available = Vec::new();
    let mut support = Vec::new();
    for f in &floor.fixtures {
        if f.kind != NonGridFixtureKind::Workstation
            || floor.department(Industrial, f.room) != Some(TownDepartment::Workshop)
        {
            continue;
        }
        let i = survey.index(f.point);
        let start = survey.nodes[i].local;
        let sweep = approach(f, start);
        let [x, z] = f.bounds.center();
        let [u, v] = rotate([0, BenchUse::DEPTH_MM], f.quarter_turns);
        let bay = Candidate {
            point: f.point,
            sweep: sweep.expanded(WALK_CLEARANCE_MM),
            drift: dist2(start, [x + u, z + v]),
            intake: intake[i],
            packing: packing[i],
        };
        if bay.intake != usize::MAX
            && bay.packing != usize::MAX
            && floor
                .plate
                .encloses(sweep, OUTER_WALL_MM + WALK_CLEARANCE_MM)
            && floor
                .obstacles()
                .all(|r| !r.intersects(bay.sweep.expanded(1)))
        {
            available.push(bay);
        } else {
            support.push(bay);
        }
    }
    // A pair of machines shares an intake scale and a packing table.
    // Prefer the straightest approaches and keep short routes for porters.
    let wanted = (available.len() + support.len()).div_ceil(2);
    available.sort_unstable_by_key(|a| (a.drift, Reverse(a.intake.min(a.packing)), a.point));
    let mut used = Vec::new();
    let mut benches = Vec::new();
    for bay in available {
        if used.len() < wanted && !used.iter().any(|&r| bay.sweep.intersects(r)) {
            used.push(bay.sweep);
            benches.push((bay.point, Processing));
        } else {
            support.push(bay);
        }
    }
    // With fixed counts the minimum sum of walking distances is obtained
    // by sorting on the cost of intake relative to dispatch.
    support.sort_unstable_by_key(|b| (b.intake as i64 - b.packing as i64, b.point));
    let receiving = support.len().div_ceil(2);
    for (i, bay) in support.into_iter().enumerate() {
        benches.push((bay.point, if i < receiving { Intake } else { Packing }));
    }
    benches.sort_unstable_by_key(|&(p, _)| p);
    benches
}

#[cfg(test)]
mod tests;
