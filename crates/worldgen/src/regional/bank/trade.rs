//! Subdivide vacant street frontage without moving a dwelling, its driveway or a public green.
use super::{BankBranch, BankProgram, RegionalWorld, plan::Frame};
use crate::{
    Point, RoomKind,
    regional::{
        EstateBuilding, EstateBuildingKind, SettlementTract, ShopGoods, TractParcel,
        TractParcelKind, TractTile, neighborhood_shop, tract::site::within,
    },
    sample,
};
use std::collections::HashSet;

struct ShopSite {
    frame: Frame,
    width: i32,
    depth: i32,
    public_walk: Vec<Point>,
    min: Point,
    max: Point,
    gap: u32,
    goods: ShopGoods,
    rank: u64,
}
impl ShopSite {
    fn parcel(self, seed: u64, version: u32) -> TractParcel {
        let f = self.frame;
        let mut plan = EstateBuilding::new(
            EstateBuildingKind::Office,
            f.at(-self.width / 2, 0),
            f.inward,
            self.width,
            self.depth,
            false,
        )
        .plan();
        neighborhood_shop::refit(&mut plan, f.inward, seed, version);
        let b = f.at(0, -1);
        let a = self.public_walk.first().copied().unwrap_or(b);
        TractParcel {
            id: plan.id,
            kind: TractParcelKind::Service,
            donor: None,
            approach: b,
            forward: f.inward,
            min: self.min,
            max: self.max,
            compact: None,
            plan: Some(plan),
            donor_lot: None,
            path: (
                Point::new(a.x.min(b.x), a.y.min(b.y)),
                Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
            ),
        }
    }
}
fn fit(w: &RegionalWorld, d: &SettlementTract, b: &BankBranch) -> Vec<TractParcel> {
    use ShopGoods::{Books, Clothing, Groceries};
    let targets: &[(u32, ShopGoods)] = match b.program {
        BankProgram::OfficeBonsai => &[(3, Clothing), (14, Books), (24, Groceries), (35, Books)],
        BankProgram::TellerTerminal => &[(25, Groceries), (40, Clothing)],
        BankProgram::Compact => return Vec::new(),
    };
    let Some(parcel) = d.parcels.iter().find(|p| p.id == b.entrance) else {
        return Vec::new();
    };
    let Some(plan) = parcel.plan_ref() else {
        return Vec::new();
    };
    let rooms: Vec<_> = plan
        .room_tiles
        .iter()
        .filter(|(_, k)| *k != RoomKind::Circulation)
        .map(|(p, _)| *p)
        .collect();
    let Some(&street_door) = b.street_to_door.first() else {
        return Vec::new();
    };
    let base = Frame {
        door: street_door,
        inward: parcel.forward,
    };
    let mut free: HashSet<_> = d
        .tiles()
        .filter_map(|(p, t)| {
            (matches!(t, TractTile::Lawn | TractTile::Meadow)
                && !w.parking_pavement_at(p)
                && !d
                    .parcels
                    .iter()
                    .any(|q| q.kind == TractParcelKind::Commons && within(p, q.min, q.max)))
            .then_some(p)
        })
        .collect();
    // Preserve side yards and rear exits even when a neighboring lawn is subdivided.
    for other in d.parcels.iter().filter_map(TractParcel::plan_ref) {
        for &q in &other.tiles {
            for x in -2..=2 {
                for y in -2..=2 {
                    free.remove(&Point::new(q.x + x, q.y + y));
                }
            }
        }
    }
    let mut fronts = Vec::new();
    for sign in [-1, 1] {
        for across in -95..=95 {
            // Each site needs its own connected street face. The opposite sign
            // searches the far edge of the same real carriageway.
            let Some(curb) = (-12..=2).map(|j| base.at(across, j)).find(|&q| {
                d.tile(q) == Some(TractTile::Street)
                    && d.tile(Point::new(
                        q.x + sign * base.inward[0],
                        q.y + sign * base.inward[1],
                    )) == Some(TractTile::Sidewalk)
            }) else {
                continue;
            };
            fronts.push(Frame {
                door: curb,
                inward: [sign * base.inward[0], sign * base.inward[1]],
            });
        }
    }
    // The transverse public footpath between block rows also has real street access.
    // Private entry paths and the public green cannot become shopping passages.
    for (anchor, tile) in d.tiles() {
        if tile != TractTile::Path
            || d.park.as_ref().is_some_and(|p| p.tile(anchor).is_some())
            || d.parcels.iter().any(|p| within(anchor, p.path.0, p.path.1))
        {
            continue;
        }
        for inward in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            let f = Frame {
                door: anchor,
                inward,
            };
            if free.contains(&f.at(0, 1)) {
                fronts.push(f);
            }
        }
    }
    let mut options = Vec::new();
    for curb_frame in fronts {
        for setback in [2, 3, 5, 7, 10, 14, 18, 22] {
            let f = Frame {
                door: curb_frame.at(0, setback),
                inward: curb_frame.inward,
            };
            let public_walk: Vec<_> = (1..setback).map(|y| curb_frame.at(0, y)).collect();
            if !public_walk
                .iter()
                .all(|p| d.tile(*p) == Some(TractTile::Sidewalk) || free.contains(p))
            {
                continue;
            }
            for (width, depth) in [(12, 11), (10, 9), (8, 9)] {
                let l = -width / 2;
                let r = l + width - 1;
                let a = f.at(l, 1 - setback);
                let z = f.at(r, depth - 1);
                let min = Point::new(a.x.min(z.x), a.y.min(z.y));
                let max = Point::new(a.x.max(z.x) + 1, a.y.max(z.y) + 1);
                if !(l..=r).all(|x| (0..depth).all(|y| free.contains(&f.at(x, y)))) {
                    continue;
                }
                // Claim a narrow front walk plus actual building. Any part of the
                // bounding strip in a prior lawn must also be clear of paths or stock.
                if !(l..=r).all(|x| {
                    (1 - setback..0).all(|y| {
                        free.contains(&f.at(x, y))
                            || d.tile(f.at(x, y)) == Some(TractTile::Sidewalk)
                    })
                }) {
                    continue;
                }
                let inner_a = f.at(l + 1, 1);
                let inner_z = f.at(r - 1, depth - 2);
                let gap = rooms
                    .iter()
                    .map(|q| {
                        let u = (inner_a.x.min(inner_z.x) - q.x - 1)
                            .max(q.x - inner_a.x.max(inner_z.x) - 1)
                            .max(0) as u32;
                        let v = (inner_a.y.min(inner_z.y) - q.y - 1)
                            .max(q.y - inner_a.y.max(inner_z.y) - 1)
                            .max(0) as u32;
                        u * u + v * v
                    })
                    .min()
                    .unwrap_or(u32::MAX);
                if gap > 50 * 50 {
                    continue;
                }
                options.push(ShopSite {
                    frame: f,
                    width,
                    depth,
                    public_walk: public_walk.clone(),
                    min,
                    max,
                    gap,
                    goods: ShopGoods::at_version(w.seed(), f.door, w.version()),
                    rank: sample(w.seed(), 0x5262_ff12, f.door.x, f.door.y),
                });
            }
        }
    }
    let mut result: Vec<TractParcel> = Vec::new();
    for &(distance, goods) in targets {
        let acceptable = |s: &ShopSite| {
            !result.iter().any(|p| {
                s.min.x < p.max.x + 1
                    && p.min.x < s.max.x + 1
                    && s.min.y < p.max.y + 1
                    && p.min.y < s.max.y + 1
            })
        };
        let Some(i) = options
            .iter()
            .enumerate()
            .filter(|(_, s)| acceptable(s))
            .min_by_key(|(_, s)| {
                (
                    s.gap.abs_diff(distance * distance) / 32,
                    s.goods != goods,
                    s.gap.abs_diff(distance * distance),
                    s.rank,
                    s.frame.door,
                )
            })
            .map(|(i, _)| i)
        else {
            continue;
        };
        result.push(options.swap_remove(i).parcel(w.seed(), w.version()));
    }
    result
}

impl RegionalWorld {
    pub(in crate::regional) fn fit_bank_frontages(&mut self) {
        let shops: Vec<_> = self
            .bank_branches()
            .filter_map(|b| {
                let d = self.settlement_tract_at(b.entrance)?;
                Some((d.id, fit(self, d, b)))
            })
            .collect();
        for (id, parcels) in shops {
            self.tracts.infill_shops(id, parcels);
        }
    }
}
