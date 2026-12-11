//! Discovery against the same region indexes that supply streamed buildings.
use super::{FactorySector, RegionalWorld, ShopGoods, distance_squared};
use crate::{BuildingKind, BuildingPlan, ChunkCoord, Point};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SiteKind {
    Home,
    Apartment,
    Shop,
    Grocery,
    Pottery,
    NeighborhoodShop,
    Bank,
    Cinema,
    NeighborhoodCinema,
    Workshop,
    Civic,
    Hotel,
    Motel,
    Outpost,
    Hospital,
    Clinic,
    Factory(Option<FactorySector>),
}

impl SiteKind {
    pub const ALL: [Self; 21] = [
        Self::Home,
        Self::Apartment,
        Self::Shop,
        Self::Grocery,
        Self::Pottery,
        Self::NeighborhoodShop,
        Self::Bank,
        Self::Cinema,
        Self::NeighborhoodCinema,
        Self::Workshop,
        Self::Civic,
        Self::Hotel,
        Self::Motel,
        Self::Outpost,
        Self::Hospital,
        Self::Clinic,
        Self::Factory(None),
        Self::Factory(Some(FactorySector::TextileMill)),
        Self::Factory(Some(FactorySector::WoodProducts)),
        Self::Factory(Some(FactorySector::FoodProcessing)),
        Self::Factory(Some(FactorySector::Metalworking)),
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Apartment => "apartment",
            Self::Shop => "shop",
            Self::Grocery => "grocery",
            Self::Pottery => "pottery",
            Self::NeighborhoodShop => "neighborhood-shop",
            Self::Bank => "bank",
            Self::Cinema => "cinema",
            Self::NeighborhoodCinema => "neighborhood-cinema",
            Self::Workshop => "workshop",
            Self::Civic => "civic",
            Self::Hotel => "hotel",
            Self::Motel => "motel",
            Self::Outpost => "outpost",
            Self::Hospital => "hospital",
            Self::Clinic => "clinic",
            Self::Factory(None) => "factory",
            Self::Factory(Some(sector)) => sector.slug(),
        }
    }

    pub fn matches(self, seed: u64, plan: &BuildingPlan) -> bool {
        self.matches_version(seed, super::REGION_GENERATOR_VERSION, plan)
    }

    pub fn matches_version(self, seed: u64, version: u32, plan: &BuildingPlan) -> bool {
        match self {
            Self::Home => plan.kind == BuildingKind::House,
            Self::Apartment => plan.kind == BuildingKind::Apartment,
            Self::Shop => plan.kind == BuildingKind::Shop,
            Self::Bank => plan.civic_venue() == Some(super::CivicVenue::Bank),
            Self::Cinema => plan.civic_venue() == Some(super::CivicVenue::Cinema),
            Self::NeighborhoodCinema => super::venue::neighborhood::is_neighborhood(plan),
            Self::NeighborhoodShop => {
                plan.kind == BuildingKind::Shop
                    && plan.storeys == 1
                    && plan
                        .room_tiles
                        .iter()
                        .any(|&(_, k)| k == crate::RoomKind::Bath)
            }
            Self::Pottery => plan.is_pottery_shop(),
            Self::Grocery => {
                plan.kind == BuildingKind::Shop
                    && ShopGoods::at_version(seed, plan.id, version) == ShopGoods::Groceries
                    && !plan.is_pottery_shop()
            }
            Self::Factory(sector) => {
                plan.kind == BuildingKind::Workshop
                    && plan.props.iter().any(|slot| {
                        FactorySector::from_control(slot.role)
                            .is_some_and(|found| sector.is_none_or(|wanted| wanted == found))
                    })
            }
            Self::Workshop => plan.kind == BuildingKind::Workshop,
            Self::Civic => plan.kind == BuildingKind::Civic,
            Self::Hospital => plan.kind == BuildingKind::Hospital && !plan.is_outpatient_clinic(),
            Self::Clinic => plan.is_outpatient_clinic(),
            Self::Hotel => plan.kind == BuildingKind::Hotel,
            Self::Motel => plan.kind == BuildingKind::Motel,
            Self::Outpost => matches!(plan.kind, BuildingKind::Outpost(_)),
        }
    }
}

impl std::str::FromStr for SiteKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|k| k.slug() == s)
            .ok_or_else(|| format!("Unknown site kind {s}"))
    }
}

impl RegionalWorld {
    /// Test distinct matching plans in discovery order. Check the origin, indexed
    /// programs and nearby district parcels before expanding around real settlement
    /// centers. The budget limits streamed chunks; plans crossing a chunk boundary
    /// reach the predicate only once. A bounded search can return no result.
    pub fn find_site<T>(
        &self,
        near: Point,
        kind: SiteKind,
        chunk_budget: usize,
        mut accept: impl FnMut(&BuildingPlan) -> Option<T>,
    ) -> Option<T> {
        if chunk_budget == 0 || kind == SiteKind::Outpost {
            return None;
        }
        if kind == SiteKind::NeighborhoodShop {
            let mut sites: Vec<_> = self.neighborhood_shops().collect();
            sites.sort_unstable_by_key(|s| (distance_squared(near, s.id), s.id));
            return sites.into_iter().take(chunk_budget).find_map(accept);
        }
        if kind == SiteKind::NeighborhoodCinema {
            let mut sites: Vec<_> = self
                .public_venues()
                .filter(|plan| self.urban_cinema_access(plan.id).is_some())
                .collect();
            sites.sort_unstable_by_key(|site| (distance_squared(near, site.id), site.id));
            return sites.into_iter().take(chunk_budget).find_map(accept);
        }
        let local = self.atlas.sample(near).map(|_| near.chunk());
        // Lodging precincts can be expensive to fit. Resolve them lazily, just
        // as streaming does, and stop on the first accepted building.
        let indexed: Box<dyn Iterator<Item = Point> + '_> = match kind {
            SiteKind::Bank | SiteKind::Cinema => nearest(
                near,
                self.public_venues()
                    .filter(|b| kind.matches_version(self.seed(), self.version(), b))
                    .map(|b| b.id),
            ),
            SiteKind::Hotel => Box::new(
                self.hotel_entrances(near)
                    .chain(self.hall_hotel_entrances(near)),
            ),
            SiteKind::Motel => nearest(near, self.motels().iter().map(|s| s.site.entrance)),
            SiteKind::Civic => nearest(near, self.civic_sites().iter().map(|s| s.id)),
            SiteKind::Clinic => nearest(near, self.clinics().map(|b| b.id)),
            SiteKind::Hospital => nearest(near, self.hospitals().map(|b| b.id)),
            SiteKind::Factory(sector) => nearest(
                near,
                self.industrial_sites()
                    .iter()
                    .filter(|site| {
                        site.factory
                            .is_some_and(|found| sector.is_none_or(|wanted| wanted == found))
                    })
                    .map(|site| site.id),
            ),
            SiteKind::Pottery => nearest(near, self.pottery_shops().map(|p| p.entrance)),
            SiteKind::Workshop => nearest(near, self.industrial_sites().iter().map(|s| s.id)),
            _ => Box::new(std::iter::empty()),
        };
        let districts = !matches!(
            kind,
            SiteKind::Civic | SiteKind::Hotel | SiteKind::Motel | SiteKind::Factory(_)
        );
        let mut anchors = self.atlas.settlements().to_vec();
        anchors.sort_unstable_by_key(|s| (distance_squared(near, s.center), s.id));
        let rings = if districts {
            anchors
                .iter()
                .map(|s| s.radius.div_euclid(crate::CHUNK_SIZE) + 2)
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let settled = (0..rings).flat_map(|r| {
            anchors
                .iter()
                .filter(move |s| r <= s.radius.div_euclid(crate::CHUNK_SIZE) + 1)
                .flat_map(move |s| ring(s.center.chunk(), r))
        });
        let neighborhood = local
            .into_iter()
            .filter(|_| districts)
            .flat_map(|c| (1..=3).flat_map(move |r| ring(c, r)));
        // Planned urban blocks and rural tracts publish authoritative parcel
        // plans too. In particular a civic service office uses the same building
        // kind as a freestanding library, with a different room program.
        let parcels = self
            .settlement_tracts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(self.urban_districts().iter().flat_map(|s| &s.parcels))
            .filter_map(|p| p.plan_ref())
            .filter(|p| kind.matches_version(self.seed(), self.version(), p))
            .map(|p| p.id.chunk());
        let candidates = local
            .into_iter()
            .chain(indexed.map(Point::chunk))
            .chain(neighborhood)
            .chain(parcels)
            .chain(settled);
        let mut chunks = BTreeSet::new();
        let mut buildings = BTreeSet::new();
        for chunk in candidates.filter(|c| chunks.insert(*c)).take(chunk_budget) {
            let mut plans = self.buildings_in_chunk(chunk);
            plans.sort_unstable_by_key(|p| (distance_squared(near, p.id), p.id));
            for plan in plans {
                if kind.matches_version(self.seed(), self.version(), &plan)
                    && buildings.insert(plan.id)
                    && let Some(result) = accept(&plan)
                {
                    return Some(result);
                }
            }
        }
        None
    }
}

fn nearest(near: Point, points: impl Iterator<Item = Point>) -> Box<dyn Iterator<Item = Point>> {
    let mut points: Vec<_> = points.collect();
    points.sort_unstable_by_key(|&p| (distance_squared(near, p), p));
    Box::new(points.into_iter())
}

fn ring(center: ChunkCoord, r: i32) -> impl Iterator<Item = ChunkCoord> {
    (-r..=r).flat_map(move |dy| {
        // Top and bottom run the full width. Interior rows only have endpoints.
        let stride = if dy.abs() == r { 1 } else { (2 * r) as usize };
        (-r..=r)
            .step_by(stride)
            .map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_site_queries_respect_the_budget_and_use_streamed_plans() {
        let world = RegionalWorld::new(81347).unwrap();
        let near = world.spawn();
        assert!(
            world
                .find_site(near, SiteKind::Grocery, 0, |p| Some(p.id))
                .is_none()
        );
        let mut ids = BTreeSet::new();
        let _: Option<()> = world.find_site(near, SiteKind::Shop, 10, |p| {
            assert!(ids.insert(p.id));
            assert!(
                world
                    .buildings_in_chunk(p.id.chunk())
                    .iter()
                    .any(|s| s == p)
            );
            None
        });
        let a = world
            .find_site(near, SiteKind::Grocery, 512, |p| Some(p.id))
            .unwrap();
        assert_eq!(
            world.find_site(near, SiteKind::Grocery, 512, |p| Some(p.id)),
            Some(a)
        );
        assert_eq!(ShopGoods::at(world.seed(), a), ShopGoods::Groceries);
        let civic = world
            .settlement_tracts()
            .iter()
            .flat_map(|t| &t.parcels)
            .chain(world.urban_districts().iter().flat_map(|d| &d.parcels))
            .filter_map(|p| p.plan_ref())
            .find(|p| p.kind == BuildingKind::Civic)
            .expect("generated service office")
            .id;
        assert!(world.civic_sites().iter().all(|p| p.id != civic));
        assert_eq!(
            world.find_site(near, SiteKind::Civic, 512, |p| (p.id == civic)
                .then_some(p.id)),
            Some(civic)
        );
    }
}
