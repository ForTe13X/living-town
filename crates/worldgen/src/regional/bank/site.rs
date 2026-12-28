use super::{
    BankBranch, BankProgram, RegionalWorld,
    plan::{self, Frame},
};
use crate::{
    BuildingKind, BuildingPlan, Point,
    regional::{CivicVenue, TractParcel, TractTile, tract::site::within},
    sample,
};
use std::collections::BTreeMap;

struct Candidate {
    old: Point,
    plan: BuildingPlan,
    branch: BankBranch,
    min: Point,
    max: Point,
    path: (Point, Point),
    neighbors: usize,
    was_bank: bool,
}

fn bounds(points: impl IntoIterator<Item = Point>) -> (Point, Point) {
    let mut min = Point::new(i32::MAX, i32::MAX);
    let mut max = Point::new(i32::MIN, i32::MIN);
    for q in points {
        min.x = min.x.min(q.x);
        min.y = min.y.min(q.y);
        max.x = max.x.max(q.x + 1);
        max.y = max.y.max(q.y + 1);
    }
    (min, max)
}
fn overlaps(a: Point, b: Point, c: Point, d: Point) -> bool {
    a.x < d.x && c.x < b.x && a.y < d.y && c.y < b.y
}

fn proposal(
    seed: u64,
    washrooms: bool,
    p: &TractParcel,
    parcels: &[TractParcel],
    surface: &impl Fn(Point) -> Option<TractTile>,
    program: BankProgram,
    park_frontages: &[Point],
) -> Option<Candidate> {
    let old = p.plan_ref()?;
    let frame = Frame {
        door: p.id,
        inward: p.forward,
    };
    let curb = (1..=24).find(|d| surface(frame.at(0, -d)) == Some(TractTile::Street))?;
    // Distances compare the union of room-square edges to the street union.
    // A boundary wall is one square thick in this generator.
    let setback = match program {
        BankProgram::OfficeBonsai => 3,
        BankProgram::TellerTerminal => 10,
        BankProgram::Compact => curb,
    };
    let nearby: Vec<_> = parcels.iter().filter(|q| q.id != p.id).collect();
    let neighbors = nearby
        .iter()
        .filter(|q| {
            q.plan.is_some() && (q.id.x - p.id.x).abs() <= 50 && (q.id.y - p.id.y).abs() <= 50
        })
        .count();
    let keep_door = park_frontages.contains(&p.id);
    let lateral: &[i32] = if program == BankProgram::Compact || keep_door {
        &[0]
    } else {
        &[0, 2, -2, 4, -4, 6, -6, 8, -8, 10, -10, 12, -12, 14, -14]
    };
    for &offset in lateral {
        let f = Frame {
            door: frame.at(offset, setback - curb),
            inward: frame.inward,
        };
        let street_to_door: Vec<_> = (0..=setback).rev().map(|n| f.at(0, -n)).collect();
        if surface(street_to_door[0]) != Some(TractTile::Street) {
            continue;
        }
        let (mut plan, mut branch) = plan::build(seed, f, program, street_to_door, washrooms);
        // The new parcel registers a real walk across the existing district strip.
        // Street and pavement retain precedence over the paved section in both atlases.
        let mut walk = vec![f.at(-1, -setback + 1), f.at(1, -1)];
        if keep_door && f.door != p.id {
            walk.extend(super::park_access::retain(
                &mut plan,
                &mut branch,
                f,
                curb - setback,
            )?);
        }
        let (walk_min, walk_max) = bounds(walk);
        let (min, max) = bounds(plan.tiles.iter().copied().chain([
            p.min,
            Point::new(p.max.x - 1, p.max.y - 1),
            f.at(0, -1),
        ]));
        if nearby.iter().any(|q| overlaps(min, max, q.min, q.max)) {
            continue;
        }
        let suitable = |q: Point| {
            p.floor_cell(q).is_some()
                || matches!(surface(q), Some(TractTile::Lawn | TractTile::Meadow))
                || within(q, p.path.0, p.path.1) && surface(q) == Some(TractTile::Path)
        };
        if !plan.tiles.iter().copied().all(suitable)
            || !branch.street_to_door[1..].iter().all(|&q| {
                suitable(q) || matches!(surface(q), Some(TractTile::Sidewalk | TractTile::Path))
            })
        {
            continue;
        }
        return Some(Candidate {
            old: p.id,
            plan,
            branch,
            min,
            max,
            path: (walk_min, walk_max),
            neighbors,
            was_bank: old.civic_venue() == Some(CivicVenue::Bank),
        });
    }
    None
}

impl RegionalWorld {
    pub(in crate::regional) fn fit_bank_branches(&mut self) {
        let mut options = Vec::new();
        let mut inspect = |parcels: &[TractParcel],
                           surface: &dyn Fn(Point) -> Option<TractTile>,
                           frontages: &[Point]| {
            for p in parcels {
                let Some(old) = p.plan_ref() else {
                    continue;
                };
                if old.kind != BuildingKind::Civic || old.civic_venue() == Some(CivicVenue::Cinema)
                {
                    continue;
                }
                for program in [
                    BankProgram::OfficeBonsai,
                    BankProgram::TellerTerminal,
                    BankProgram::Compact,
                ] {
                    options.extend(proposal(
                        self.seed,
                        super::super::fitted_public_washrooms(self.version),
                        p,
                        parcels,
                        &surface,
                        program,
                        frontages,
                    ));
                }
            }
        };
        for d in self.settlement_tracts() {
            inspect(
                &d.parcels,
                &|p| d.tile(p),
                d.park
                    .as_ref()
                    .map_or(&[], |park| park.frontages.as_slice()),
            );
        }
        for d in self.urban_districts() {
            inspect(
                &d.parcels,
                &|p| d.tile(p),
                d.park
                    .as_ref()
                    .map_or(&[], |park| park.frontages.as_slice()),
            );
        }
        let mut selected = BTreeMap::new();
        // Larger civic service parcels can host one of each specialized branch.
        // Prior banks on space-constrained sites retain a smaller service program.
        for (program, density) in [
            (BankProgram::OfficeBonsai, 10),
            (BankProgram::TellerTerminal, 4),
        ] {
            let best = options
                .iter()
                .enumerate()
                .filter(|(_, c)| c.branch.program == program && !selected.contains_key(&c.old))
                .min_by_key(|(_, c)| {
                    (
                        c.neighbors.abs_diff(density),
                        !c.was_bank,
                        sample(self.seed, 0x38b6, c.old.x, c.old.y),
                        c.old,
                    )
                })
                .map(|(i, _)| i);
            if let Some(i) = best {
                let c = options.swap_remove(i);
                selected.insert(c.old, c);
            }
        }
        for c in options
            .into_iter()
            .filter(|c| c.branch.program == BankProgram::Compact && c.was_bank)
        {
            selected.entry(c.old).or_insert(c);
        }
        for p in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if let Some(c) = selected.remove(&p.id) {
                p.id = c.branch.entrance;
                p.approach = Frame {
                    door: p.id,
                    inward: p.forward,
                }
                .at(0, -1);
                p.path = c.path;
                p.min = c.min;
                p.max = c.max;
                p.plan = Some(c.plan);
                self.bank_branches.insert(p.id, c.branch);
            }
        }
    }
}
