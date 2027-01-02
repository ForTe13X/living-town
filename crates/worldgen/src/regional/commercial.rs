//! Commercial blocks follow existing shop doors and the public roads serving them.
mod office;
pub use office::OfficeStaffAccess;
use office::{StaffAccesses, StaffSite};

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
use super::{
    Block, BuildingLot, CommercialUse, District, FrontageZone,
    RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION, RegionalWorld, Settlement, ShopGoods,
    block_cache::BlockCache, distance_squared,
};
use crate::{
    BuildingKind, Point, Terrain,
    district::{Ground, Rect},
    region::RegionSample,
    sample,
};
use std::{cell::LazyCell, cmp::Reverse, collections::BinaryHeap, sync::Arc};

const REACH: i32 = 100;
const SERVICE: u64 = 0x6a52_8648_754d_6561;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommercialService {
    pub purpose: CommercialUse,
    pub entrance: Point,
    pub shop: Point,
    pub court_min: Point,
    pub court_max: Point,
    /// Centerline intersections in walking order from the service to the shop.
    pub road_route: [Point; 4],
    /// Court-facing threshold when the office geometry admits a staff entrance.
    pub staff_access: Option<OfficeStaffAccess>,
}

pub(super) struct ServiceSite {
    pub(super) lot: BuildingLot,
    detail: CommercialService,
    court: Rect,
}
impl ServiceSite {
    pub(super) fn paved(&self, p: Point) -> bool {
        let door = self.lot.door;
        let front = self.lot.outward_from_door(1);
        let street = self.detail.road_route[0];
        // Drive from the street straight into the side court. A crosswalk
        // immediately outside the front door leads from the court into the premises.
        let axis = (self.court.min.x + self.court.max.x - 1) / 2;
        let in_approach =
            p.x.abs_diff(axis) <= 1 && (street.y.min(door.y)..=street.y.max(door.y)).contains(&p.y);
        let entrance = p.y == front.y && (axis.min(door.x)..=axis.max(door.x)).contains(&p.x);
        if self.court.contains(p) {
            if self.detail.purpose == CommercialUse::ReceivingDepot {
                return true;
            }
            return p.x.abs_diff(axis) <= 1 || p.y.abs_diff(door.y) < 3;
        }
        in_approach || entrance
    }

    fn riparian_ground_fits(&self, world: &RegionalWorld, district: District) -> bool {
        let door = self.lot.door;
        let street = self.detail.road_route[0];
        let min = Point::new(self.court.min.x.min(door.x), self.court.min.y.min(street.y));
        let max = Point::new(
            self.court.max.x.max(door.x + 1),
            self.court.max.y.max(street.y + 1),
        );
        // A service court owns all its ground, including the space available
        // for an office's side entrance. The driveway uses the public curb.
        world.riparian_private_ground_fits(min, max, |point| {
            self.court.contains(point)
                || self.paved(point)
                    && district.ground(district.block_at(point), point) == Ground::Yard
        })
    }
}

#[derive(Default)]
pub(super) struct CommercialBlocks {
    blocks: BlockCache<Arc<Vec<ServiceSite>>>,
    staff: Option<StaffAccesses>,
}

impl CommercialBlocks {
    pub(super) fn clear_plans(&mut self) {
        self.blocks.clear();
        if self.staff.is_some() {
            self.enable_staff_access();
        }
    }

    pub(super) fn enable_staff_access(&mut self) {
        self.staff = Some(StaffAccesses::default());
    }

    pub(super) fn block(
        &self,
        world: &RegionalWorld,
        district: District,
        block: Block,
        town: Settlement,
    ) -> Option<Arc<Vec<ServiceSite>>> {
        self.blocks.fit((town.id, block.key), || {
            let prior = world.side_streets.as_ref()?;
            let originals = prior.original_frontages(world, district, block, town);
            // Share frontage surveys across the courts of one block.
            // Most courts find a connected shop before we need the
            // outer blocks of the service area.
            let neighbours = LazyCell::new(|| {
                let lo = district
                    .block_at(Point::new(
                        block.rect.min.x - REACH,
                        block.rect.min.y - REACH,
                    ))
                    .key;
                let hi = district
                    .block_at(Point::new(
                        block.rect.max.x + REACH,
                        block.rect.max.y + REACH,
                    ))
                    .key;
                let mut blocks = Vec::new();
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let nearby = district.block(Point::new(x, y));
                        blocks.push((
                            nearby,
                            LazyCell::new(move || shops_in(world, prior, district, nearby, town)),
                        ));
                    }
                }
                blocks
            });
            let mut sites = Vec::new();
            for &home in originals.iter() {
                if home.frontage_kind() != BuildingKind::House
                    || home.door == world.objective.door
                    || !home.may_become_frontage_yard()
                {
                    continue;
                }
                let zone = world.frontage_zone_at(home.door);
                if matches!(zone, Some(FrontageZone::Works | FrontageZone::Civic)) {
                    continue;
                }
                let use_ =
                    if sample(world.seed, SERVICE, home.door.x, home.door.y).is_multiple_of(2) {
                        CommercialUse::ReceivingDepot
                    } else {
                        CommercialUse::ServiceOffice
                    };
                let Some((lot, court)) = home.service_front(use_) else {
                    continue;
                };
                if !world.riparian_frontage_fits(district, lot) {
                    continue;
                }
                let from = street(block, home, home.door);
                for (shop, to) in by_distance(home.door, &neighbours) {
                    let cross = [block.rect.min.x, block.rect.max.x]
                        .into_iter()
                        .min_by_key(|&x| from.x.abs_diff(x) + to.x.abs_diff(x))
                        .unwrap_or(block.rect.min.x);
                    let road_route = if from.y == to.y {
                        [from, from, to, to]
                    } else {
                        [from, Point::new(cross, from.y), Point::new(cross, to.y), to]
                    };
                    if !connected(world, town, home.door, shop, road_route, court) {
                        continue;
                    }
                    let site = ServiceSite {
                        lot,
                        court,
                        detail: CommercialService {
                            purpose: use_,
                            entrance: lot.door,
                            shop,
                            court_min: court.min,
                            court_max: court.max,
                            road_route,
                            staff_access: None,
                        },
                    };
                    // The private approach depends on the donor and court.
                    // Choosing another shop cannot fix this fit.
                    if !site.riparian_ground_fits(world, district) {
                        break;
                    }
                    sites.push(site);
                    break;
                }
            }
            (!sites.is_empty()).then(|| Arc::new(sites))
        })
    }
}

/// Door, maximum service distance and its public street connection.
type Shop = (Point, i32, Point);
type Neighbour<F> = (Block, LazyCell<Vec<Shop>, F>);

fn shops_in(
    world: &RegionalWorld,
    prior: &super::side_street::SideStreets,
    district: District,
    nearby: Block,
    town: Settlement,
) -> Vec<Shop> {
    let mut shops = Vec::new();

    for &lot in prior
        .original_frontages(world, district, nearby, town)
        .iter()
    {
        if lot.frontage_kind() == BuildingKind::Shop && lot.has_operating_frontage()
            || lot.storefront().is_some()
        {
            let lot = world.riparian_refit(
                district,
                lot,
                super::side_street::commercial_floor(prior, world.seed, district, lot),
            );
            let high_street = world.frontage_zone_at(lot.door) == Some(FrontageZone::HighStreet);
            let reach = if lot.dwelling_count() > 0 {
                34
            } else if ShopGoods::at_version(world.seed, lot.door, world.version)
                == ShopGoods::Groceries
            {
                if high_street { 81 } else { 49 }
            } else if high_street {
                REACH
            } else {
                65
            };
            let shop_door = lot.storefront().map_or(lot.door, |s| s.entrance);
            shops.push((shop_door, reach, street(nearby, lot, shop_door)));
        }
    }
    shops
}

/// Visit candidates in the same (distance, address, street) order as
/// sorting the full survey. Resolve a new block only when it could beat
/// or tie the next door, including when a nearer route is obstructed.
fn by_distance<F: FnOnce() -> Vec<Shop>>(
    address: Point,
    blocks: &[Neighbour<F>],
) -> impl Iterator<Item = (Point, Point)> {
    let mut remaining: Vec<_> = blocks
        .iter()
        .filter_map(|(block, local)| {
            let (lo, hi) = super::envelope::block_lot_bounds(*block);
            let nearest = Point::new(address.x.clamp(lo.x, hi.x), address.y.clamp(lo.y, hi.y));
            let lower = distance_squared(address, nearest);
            (lower <= i64::from(REACH).pow(2)).then_some((lower, local))
        })
        .collect();
    remaining.sort_unstable_by_key(|(d, _)| Reverse(*d));
    let mut ready = BinaryHeap::<Reverse<(i64, Point, Point)>>::new();
    std::iter::from_fn(move || {
        while let Some(&(lower, local)) = remaining.last()
            && ready
                .peek()
                .is_none_or(|Reverse((distance, ..))| lower <= *distance)
        {
            remaining.pop();
            ready.extend(local.iter().filter_map(|&(door, reach, street)| {
                let d = distance_squared(address, door);
                (d <= i64::from(reach).pow(2)).then_some(Reverse((d, door, street)))
            }));
        }
        ready.pop().map(|Reverse((_, door, street))| (door, street))
    })
}

fn street(block: Block, lot: BuildingLot, door: Point) -> Point {
    Point::new(
        door.x,
        if lot.outward_from_door(1).y < lot.door.y {
            block.rect.min.y
        } else {
            block.rect.max.y
        },
    )
}

fn connected(
    world: &RegionalWorld,
    town: Settlement,
    door: Point,
    shop: Point,
    route: [Point; 4],
    court: Rect,
) -> bool {
    let clear = |a: Point, b: Point, road: bool| {
        let n = a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        let mut previous = None::<u16>;
        (0..=n).all(|i| {
            let p = Point::new(
                a.x + (b.x - a.x).signum() * i as i32,
                a.y + (b.y - a.y).signum() * i as i32,
            );
            let Some(s) = world.atlas.sample(p) else {
                return false;
            };
            if s.water
                || s.settlement.map(|s| s.id) != Some(town.id)
                || previous.is_some_and(|z| z.abs_diff(s.elevation_m) > 1)
            {
                return false;
            }
            let tile = world.compose(p, s, None);
            if !tile.walkable()
                || tile.feature.is_some()
                || (road && tile.terrain != Terrain::Road)
                // A high street can rebuild a shop around its original
                // entrance. The retained door is the endpoint of the
                // service walk, never a shortcut through a new building.
                || world.projected_site_tile(p, s.elevation_m).is_some_and(|projected| {
                    road || a != shop || p != shop
                        || projected.feature != Some(crate::Feature::Door)
                        || !world.highstreet.has_shop_entrance(shop)
                })
            {
                return false;
            }
            previous = Some(s.elevation_m);
            true
        })
    };
    let x = (court.min.x + court.max.x - 1) / 2;
    clear(door, route[0], false)
        && clear(Point::new(x, door.y), Point::new(x, route[0].y), false)
        && clear(shop, route[3], false)
        && route.windows(2).all(|s| clear(s[0], s[1], true))
}

impl RegionalWorld {
    /// A fitted private surface may approach a public curb but cannot occupy its natural bank.
    pub(super) fn riparian_private_ground_fits(
        &self,
        min: Point,
        max: Point,
        private: impl Fn(Point) -> bool,
    ) -> bool {
        self.version < RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION
            || !self.atlas.riparian_reserve_near(min, max)
            || (min.y..max.y).all(|y| {
                (min.x..max.x).all(|x| {
                    let point = Point::new(x, y);
                    !private(point) || !self.reserves_riparian_ground(point)
                })
            })
    }

    pub fn commercial_service_at(&self, door: Point) -> Option<CommercialService> {
        let atlas = self.commercial.as_ref()?;
        let town = self.atlas.catchment_at(door)?;
        let district = self.district(town);
        let block = district.block_at(door);
        let sites = atlas.block(self, district, block, town)?;
        let mut detail = sites.iter().find(|s| s.lot.door == door)?.detail.clone();
        detail.staff_access = self
            .office_staff_in_block(district, block, town)
            .and_then(|sites| {
                sites
                    .iter()
                    .find(|s| s.entrance == door)
                    .map(|s| s.access.clone())
            });
        Some(detail)
    }
    pub(super) fn office_staff_in_block(
        &self,
        district: District,
        block: Block,
        town: Settlement,
    ) -> Option<Arc<Vec<StaffSite>>> {
        let commercial = self.commercial.as_ref()?;
        commercial
            .staff
            .as_ref()?
            .block(self, commercial, district, block, town)
    }

    pub(super) fn commercial_pavement(&self, p: Point, s: RegionSample) -> bool {
        let Some(atlas) = &self.commercial else {
            return false;
        };
        let Some(town) = s.settlement else {
            return false;
        };
        let d = self.district(town);
        let block = d.block_at(p);
        atlas
            .block(self, d, block, town)
            .is_some_and(|sites| sites.iter().any(|s| s.paved(p)))
            || self
                .office_staff_in_block(d, block, town)
                .is_some_and(|sites| sites.iter().any(|s| s.access.connector().contains(&p)))
    }
}
