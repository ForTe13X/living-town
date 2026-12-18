//! Reuse serviced ground-floor plots in inhabited blocks for small local shops.
use super::{RegionalWorld, ShopGoods, TractParcel, TractParcelKind, distance_squared};
use crate::storeys::FloorCellKind;
use crate::{BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample};
use std::collections::{BTreeMap, BTreeSet};

const STREET_TRADE: u64 = 0x921d_c2a7_b123_9968;

/// Grade footprint centre, using doubled metre coordinates to keep half tiles exact.
fn center(plan: &BuildingPlan) -> Point {
    let (lo, hi) = plan.tiles.iter().fold((plan.id, plan.id), |(a, b), p| {
        (
            Point::new(a.x.min(p.x), a.y.min(p.y)),
            Point::new(b.x.max(p.x), b.y.max(p.y)),
        )
    });
    Point::new(lo.x + hi.x, lo.y + hi.y)
}

impl RegionalWorld {
    pub(super) fn fit_neighborhood_shops(&mut self) {
        let districts = || {
            self.settlement_tracts()
                .iter()
                .map(|s| (s.tier, &s.parcels))
                .chain(self.urban_districts().iter().map(|s| (s.tier, &s.parcels)))
        };
        const HOME_BIN_M: i32 = 256;
        let mut home_bins: rustc_hash::FxHashMap<(i32, i32), Vec<Point>> =
            rustc_hash::FxHashMap::default();
        for h in districts()
            .flat_map(|(_, ps)| ps.iter())
            .filter_map(TractParcel::plan_ref)
            .filter(|b| {
                !b.dwellings.is_empty()
                    || matches!(b.kind, BuildingKind::House | BuildingKind::Apartment)
            })
            .map(center)
        {
            home_bins
                .entry((h.x.div_euclid(HOME_BIN_M), h.y.div_euclid(HOME_BIN_M)))
                .or_default()
                .push(h);
        }
        let mut bands = BTreeMap::new();
        for (tier, parcels) in districts() {
            for b in parcels
                .iter()
                .filter(|p| p.kind == TractParcelKind::Service)
                .filter_map(TractParcel::plan_ref)
                .filter(|b| b.kind == BuildingKind::Civic)
            {
                let p = center(b);
                let bx = p.x.div_euclid(HOME_BIN_M);
                let by = p.y.div_euclid(HOME_BIN_M);
                let mut neighbors = 0_usize;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(bucket) = home_bins.get(&(bx + dx, by + dy)) {
                            neighbors += bucket
                                .iter()
                                .filter(|&&h| distance_squared(p, h) <= 200 * 200)
                                .count();
                        }
                    }
                }
                bands.entry(tier).or_insert_with(Vec::new).push((
                    std::cmp::Reverse(neighbors),
                    sample(self.seed, STREET_TRADE, b.id.x, b.id.y),
                    b.id,
                ));
            }
        }
        let mut chosen = BTreeSet::new();
        for band in bands.values_mut() {
            band.sort_unstable();
            // Leave at least half the offices in each municipal tier in their civic use.
            for &(std::cmp::Reverse(n), _, id) in band.iter().take(band.len() / 2) {
                if n >= 4 {
                    chosen.insert(id);
                }
            }
        }
        let seed = self.seed;
        let version = self.version;
        for parcel in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if chosen.contains(&parcel.id) {
                let forward = parcel.forward;
                refit(
                    parcel.plan.as_mut().expect("eligible serviced plan"),
                    forward,
                    seed,
                    version,
                );
            }
        }
    }

    pub fn neighborhood_shops(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.settlement_tracts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(self.urban_districts().iter().flat_map(|s| &s.parcels))
            .filter(|p| p.kind == TractParcelKind::Service)
            .filter_map(TractParcel::plan_ref)
            .filter(|b| b.kind == BuildingKind::Shop && !b.is_pottery_shop())
    }
}

pub(super) fn refit(plan: &mut BuildingPlan, [dx, dy]: [i32; 2], seed: u64, version: u32) {
    use FloorCellKind::{Door, Room, Wall};
    use PropRole::{Counter, Shelf, Table};
    use RoomKind::{Bath, Retail, Storage};
    let origin = plan.door;
    let local = |p: Point| {
        (
            (p.x - origin.x) * dy - (p.y - origin.y) * dx,
            (p.x - origin.x) * dx + (p.y - origin.y) * dy,
        )
    };
    let world = |x, y| Point::new(origin.x + x * dy + y * dx, origin.y - x * dx + y * dy);
    let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
    let left = floor.cells.iter().map(|c| local(c.point).0).min().unwrap();
    let right = floor.cells.iter().map(|c| local(c.point).0).max().unwrap();
    let back = floor.cells.iter().map(|c| local(c.point).1).max().unwrap();
    let split = back - 3;
    let goods = ShopGoods::at_version(seed, plan.id, version);
    let mirror = sample(seed, STREET_TRADE + 1, origin.x, origin.y) % 2 == 1;
    let across = |u: i32| if mirror { right - u } else { left + u };
    let bath_wall = across(4);
    let on_bath_side = |x: i32| if mirror { x > bath_wall } else { x < bath_wall };
    for c in &mut floor.cells {
        let (x, y) = local(c.point);
        c.kind = if c.point == origin {
            Door
        } else if x == left || x == right || y == 0 || y == back {
            Wall
        } else if y == split {
            if x == across(2) || x == across(right - left - 2) {
                Door
            } else {
                Wall
            }
        } else if y < split {
            Room(Retail)
        } else if x == bath_wall {
            Wall
        } else if on_bath_side(x) {
            Room(Bath)
        } else {
            Room(Storage)
        };
    }
    floor.props.clear();
    let mut place = |x: i32, y: i32, role, fx: i32, fy: i32| {
        let a = world(x, y);
        let b = world(x + fx, y + fy);
        let facing = match (b.x - a.x, b.y - a.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => unreachable!(),
        };
        floor.props.push(PropSlot {
            point: a,
            role,
            facing,
        });
    };
    // Customers approach wall displays from the side aisles. A central island
    // leaves the entrance line and the cross-aisle to both rear doors clear.
    for y in 2..split - 1 {
        place(left + 1, y, Shelf, 1, 0);
        place(right - 1, y, if y == 2 { Counter } else { Shelf }, -1, 0);
    }
    for y in (2..split - 1).step_by(2) {
        place(
            across(4),
            y,
            if goods == ShopGoods::Clothing {
                Table
            } else {
                Shelf
            },
            0,
            1,
        );
    }
    for u in 6..right - left - 2 {
        place(across(u), back - 1, Shelf, 0, -1);
    }
    if right - left < 9 {
        place(across(right - left - 1), back - 1, Shelf, 0, -1);
    }
    place(across(1), back - 1, Counter, 0, -1);
    floor.props.sort_unstable_by_key(|p| p.point);
    plan.kind = BuildingKind::Shop;
    plan.props = floor.props.clone();
    plan.room_tiles = floor
        .cells
        .iter()
        .filter_map(|c| match c.kind {
            Room(k) => Some((c.point, k)),
            Door => Some((c.point, RoomKind::Circulation)),
            _ => None,
        })
        .collect();
    plan.room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
}
