//! Working aprons in the surplus paving of admitted frontage yards.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

use crate::{ChunkCoord, Point, Terrain, district::Ground, sample};

use super::{Block, District, FrontageYard, FrontageYardKind, RegionalWorld, Settlement, Zoning};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const POSITION: u64 = 0x632d_f80a_e616_676a;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontageOperationKind {
    ServiceBench,
    ShopCounter,
}

/// One fitted ground fixture and its signed working strip outside the parking envelope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrontageOperation {
    pub yard: FrontageYard,
    pub kind: FrontageOperationKind,
    pub fixture: Point,
    /// Larger strips have a pallet or second display section alongside the working fixture.
    pub auxiliary: Option<Point>,
    pub approach: Point,
    /// Direction from the fixture to its working side (north, east, south, west).
    pub facing: u8,
    /// Last cell on the original driveway centreline before the signed turn into the apron.
    pub join: Point,
    pub apron: Vec<Point>,
    /// The working fixture is first, followed by the optional auxiliary fixture.
    pub blocked: Vec<Point>,
    /// Signed pavement path from the driveway junction to the working side, inclusive.
    pub route: Vec<Point>,
}

impl FrontageOperation {
    pub fn blocks(&self, point: Point) -> bool {
        self.blocked.contains(&point)
    }
}

pub(super) type OperationBlock = Arc<[Arc<FrontageOperation>]>;

impl Zoning {
    fn operations(
        &self,
        world: &RegionalWorld,
        district: District,
        anchor: Settlement,
        block: Block,
    ) -> Option<OperationBlock> {
        self.operations.as_ref()?.fit((anchor.id, block.key), || {
            let yards = self.yards(world, district, anchor, block)?;
            let operations: Vec<_> = yards
                .iter()
                .copied()
                .filter(|yard| !world.highstreet.retires_yard(yard.entrance))
                .filter_map(|yard| fit(world, district, anchor, yard).map(Arc::new))
                .collect();
            (!operations.is_empty()).then(|| operations.into())
        })
    }
}

impl RegionalWorld {
    /// Enable fitting only after existing roads, facilities and lot overlays are final.
    pub(in crate::regional) fn enable_frontage_operations(&mut self) {
        if let Some(zoning) = &mut self.zoning {
            zoning.operations = Some(Default::default());
        }
    }

    pub fn frontage_operation(&self, yard: FrontageYard) -> Option<Arc<FrontageOperation>> {
        self.operations_on(yard.entrance)?
            .iter()
            .find(|operation| operation.yard == yard)
            .cloned()
    }

    /// Find a fitted apron at the exact signed cell.
    pub fn frontage_operation_at(&self, point: Point) -> Option<Arc<FrontageOperation>> {
        self.operations_on(point)?
            .iter()
            .find(|operation| operation.apron.contains(&point))
            .cloned()
    }

    pub fn frontage_operation_blocks_at(&self, point: Point) -> bool {
        self.operations_on(point)
            .is_some_and(|fits| fits.iter().any(|op| op.blocks(point)))
    }

    pub fn frontage_operations_in_chunk(&self, coord: ChunkCoord) -> Vec<Arc<FrontageOperation>> {
        if self
            .zoning
            .as_ref()
            .and_then(|z| z.operations.as_ref())
            .is_none()
        {
            return Vec::new();
        }
        self.frontage_yards_in_chunk(coord)
            .into_iter()
            .filter_map(|yard| self.frontage_operation(yard))
            .filter(|op| op.apron.iter().any(|p| p.chunk() == coord))
            .collect()
    }

    fn operations_on(&self, point: Point) -> Option<OperationBlock> {
        let zoning = self.zoning.as_ref()?;
        zoning.operations.as_ref()?;
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        if district.ground(block, point) != Ground::Yard {
            return None;
        }
        zoning.operations(self, district, anchor, block)
    }
}

fn fit(
    world: &RegionalWorld,
    district: District,
    anchor: Settlement,
    yard: FrontageYard,
) -> Option<FrontageOperation> {
    let forward = (yard.entrance.y - yard.street.y).signum();
    let front = if forward > 0 {
        yard.min.y
    } else {
        yard.max.y - 1
    };
    let parking = crate::regional::parking::YardParking::fit(yard);
    let bays = world.yard_parking(yard);
    let in_stall = |point: Point| {
        bays.iter().any(|b| {
            let [fx, fy] = b.forward;
            let (dx, dy) = (point.x - b.center.x, point.y - b.center.y);
            (dx * fx + dy * fy).abs() <= 2 && (dx * fy - dy * fx).abs() <= 1
        })
    };
    let mut paving = BTreeMap::new();
    let mut surplus = BTreeSet::new();
    for x in yard.min.x..yard.max.x {
        for y in yard.min.y.min(yard.curb.y)..yard.max.y.max(yard.curb.y + 1) {
            let point = Point::new(x, y);
            let yard_paving = yard.surface(point) == Some(Terrain::Pavement);
            let parking_paving = parking.as_ref().is_some_and(|p| p.paved(point));
            if !(yard_paving || parking_paving) || in_stall(point) {
                continue;
            }
            let Some(s) = world.atlas.sample(point) else {
                continue;
            };
            if s.water
                || s.settlement.map(|s| s.id) != Some(anchor.id)
                || world.projected_site_tile(point, s.elevation_m).is_some()
            {
                continue;
            }
            let base = world.compose(point, s, None);
            if !base.walkable()
                || matches!(
                    base.terrain,
                    Terrain::Floor | Terrain::Road | Terrain::Bridge
                )
                || world.driveway_tile(point, s, base).is_some()
                || world.commercial_pavement(point, s)
            {
                continue;
            }
            paving.insert(point, s.elevation_m);
            // Work surfaces leave the full drive and frontage transition clear even
            // where parking has no marked aisle of its own.
            if yard_paving
                && !parking_paving
                && x.abs_diff(yard.entrance.x) >= 2
                && (yard.min.y..yard.max.y).contains(&y)
                && y != front
                && district.ground(district.block_at(point), point) == Ground::Yard
            {
                surplus.insert(point);
            }
        }
    }
    let original = Paths::from(&paving, yard.curb, &[]);
    let mut candidates = Vec::new();
    for &fixture in &surplus {
        for (facing, side @ [dx, dy]) in SIDES.into_iter().enumerate() {
            let approach = step(fixture, side);
            let strip = [fixture, approach, step(approach, side)];
            for lateral in [Some([dy, -dx]), Some([-dy, dx]), None] {
                let auxiliary = lateral.map(|shift| step(fixture, shift));
                let apron: Vec<_> = strip
                    .into_iter()
                    .chain(
                        lateral
                            .into_iter()
                            .flat_map(|shift| strip.map(|p| step(p, shift))),
                    )
                    .collect();
                if !apron
                    .iter()
                    .all(|p| surplus.contains(p) && original.parents.contains_key(p))
                {
                    continue;
                }
                let heights = apron.iter().map(|p| paving[p]);
                if heights.clone().max()? - heights.min()? > 1 {
                    continue;
                }
                let rank = (
                    auxiliary.is_none(),
                    original.route(approach)?.len(),
                    sample(world.seed(), POSITION ^ facing as u64, fixture.x, fixture.y),
                    fixture,
                );
                candidates.push((rank, apron, approach, facing as u8, auxiliary));
            }
        }
    }
    candidates.sort_unstable_by_key(|(priority, ..)| *priority);
    for ((_, _, _, fixture), apron, approach, facing, auxiliary) in candidates {
        let blocked: Vec<_> = std::iter::once(fixture).chain(auxiliary).collect();
        let paths = Paths::from(&paving, yard.curb, &blocked);
        // A station cannot sever any of the already connected, unobstructed paving.
        if paths.parents.len() + blocked.len() != original.parents.len() {
            continue;
        }
        let route = paths.route(approach)?;
        let join_index = route.iter().rposition(|p| p.x == yard.entrance.x)?;
        let route = route[join_index..].to_vec();
        return Some(FrontageOperation {
            yard,
            kind: match yard.kind {
                FrontageYardKind::ServiceYard => FrontageOperationKind::ServiceBench,
                FrontageYardKind::ShopCourt => FrontageOperationKind::ShopCounter,
            },
            fixture,
            auxiliary,
            approach,
            facing,
            join: route[0],
            apron,
            blocked,
            route,
        });
    }
    None
}

struct Paths {
    parents: BTreeMap<Point, Option<Point>>,
}

impl Paths {
    fn from(paving: &BTreeMap<Point, u16>, start: Point, blocked: &[Point]) -> Self {
        let mut parents = BTreeMap::new();
        let mut pending = VecDeque::new();
        if paving.contains_key(&start) {
            parents.insert(start, None);
            pending.push_back(start);
        }
        while let Some(point) = pending.pop_front() {
            for side in SIDES {
                let next = step(point, side);
                if !blocked.contains(&next)
                    && paving
                        .get(&next)
                        .is_some_and(|h| h.abs_diff(paving[&point]) <= 1)
                    && let std::collections::btree_map::Entry::Vacant(entry) = parents.entry(next)
                {
                    entry.insert(Some(point));
                    pending.push_back(next);
                }
            }
        }
        Self { parents }
    }

    fn route(&self, end: Point) -> Option<Vec<Point>> {
        let mut route = vec![end];
        while let Some(previous) = *self.parents.get(route.last()?)? {
            route.push(previous);
        }
        route.reverse();
        Some(route)
    }
}

fn step(point: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(point.x + dx, point.y + dy)
}
