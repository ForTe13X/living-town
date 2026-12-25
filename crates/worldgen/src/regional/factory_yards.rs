//! Signed apron markings on the existing freight and personnel frontage.

use std::collections::{BTreeMap, BTreeSet};

use crate::{ChunkCoord, Point, Terrain};

use super::{IndustrialSite, IndustryTile, RegionalWorld};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FactoryYardRole {
    Loading,
    Staff,
    Staging,
    Crossing,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FactoryYard {
    pub site: IndustrialSite,
    /// Clear three-by-five-metre throat directly outside the loading door.
    pub loading: Vec<Point>,
    /// Marked route from the common apron toward the personnel threshold.
    pub staff: Vec<Point>,
    pub staging: Option<[Point; 4]>,
    /// Staff cells that cross an existing Works freight route.
    pub crossings: Vec<Point>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct FactoryYardAtlas {
    plans: BTreeMap<Point, FactoryYard>,
    chunks: BTreeMap<ChunkCoord, BTreeMap<Point, (Point, FactoryYardRole)>>,
}

impl RegionalWorld {
    pub fn factory_yard_at(&self, point: Point) -> Option<(&FactoryYard, FactoryYardRole)> {
        self.factory_yards.at(point)
    }

    pub fn factory_yards(&self) -> impl Iterator<Item = &FactoryYard> {
        self.factory_yards.plans.values()
    }
}

impl FactoryYardAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut protected = BTreeSet::new();
        let mut freight = BTreeSet::new();
        for address in world
            .works_districts()
            .iter()
            .flat_map(|site| &site.tenants)
        {
            protected.extend(address.public_route.iter().copied());
            freight.extend(address.service_route.iter().copied());
            for receiving in address.receiving_routes() {
                freight.extend(receiving.route.iter().copied());
                if let Some(bay) = receiving.bay {
                    protected.extend(bay.approaches);
                    protected.extend(bay.staging);
                }
            }
        }
        protected.extend(freight.iter().copied());

        use rayon::prelude::*;
        let factories: Vec<IndustrialSite> = world
            .industrial_sites()
            .iter()
            .copied()
            .filter(|site| site.factory.is_some())
            .collect();
        let plans: Vec<Option<FactoryYard>> = factories
            .into_par_iter()
            .map(|site| {
                let elevation = |point| {
                    let tile = world.tile(point);
                    if !tile.walkable() && point != site.id && point != site.loading_door
                        || world.parking_pavement_at(point)
                        || world.ground_detail_blocks_at(point)
                        || (site.tile(point) == Some(IndustryTile::Yard)
                            && (tile.terrain != Terrain::Pavement || tile.feature.is_some()))
                    {
                        return None;
                    }
                    let land = world.atlas().sample(point)?;
                    (!land.water).then_some(land.elevation_m)
                };
                fit_yard(site, elevation, &protected, &freight)
            })
            .collect();
        let mut atlas = Self::default();
        for plan in plans.into_iter().flatten() {
            atlas.insert(plan);
        }
        atlas
    }

    fn at(&self, point: Point) -> Option<(&FactoryYard, FactoryYardRole)> {
        let &(site, role) = self.chunks.get(&point.chunk())?.get(&point)?;
        Some((self.plans.get(&site)?, role))
    }

    fn insert(&mut self, plan: FactoryYard) {
        use FactoryYardRole::{Crossing, Loading, Staff, Staging};
        let id = plan.site.id;
        let staff = plan.staff.iter().copied().map(|point| {
            let role = if plan.crossings.binary_search(&point).is_ok() {
                Crossing
            } else {
                Staff
            };
            (point, role)
        });
        for (point, role) in plan
            .loading
            .iter()
            .copied()
            .map(|p| (p, Loading))
            .chain(staff)
            .chain(plan.staging.into_iter().flatten().map(|p| (p, Staging)))
        {
            let entry = self
                .chunks
                .entry(point.chunk())
                .or_default()
                .insert(point, (id, role));
            debug_assert!(entry.is_none());
        }
        self.plans.insert(id, plan);
    }
}

fn fit_yard(
    site: IndustrialSite,
    elevation: impl Fn(Point) -> Option<u16>,
    protected: &BTreeSet<Point>,
    freight: &BTreeSet<Point>,
) -> Option<FactoryYard> {
    let at = |anchor, side, depth| orient(anchor, site.forward, side, depth);
    let yard_height = |point| {
        (site.tile(point) == Some(IndustryTile::Yard))
            .then(|| elevation(point))
            .flatten()
    };
    let mut loading: Vec<_> = (-5..=-1)
        .flat_map(|depth| [-1, 0, 1].map(|side| at(site.loading_door, side, depth)))
        .collect();
    flat_enough(loading.iter().copied(), yard_height)?;
    if ![site.loading_door, site.id]
        .into_iter()
        .all(|door| site.tile(door) == Some(IndustryTile::Door))
        || elevation(site.loading_door)?.abs_diff(yard_height(at(site.loading_door, 0, -1))?) > 1
    {
        return None;
    }
    loading.sort_unstable();

    let staff_lateral = across(site.id, site.apron, site.forward);
    let staff_depth = along(site.id, site.apron, site.forward);
    if staff_lateral < 1 || staff_depth < 4 || site.tile(site.apron) != Some(IndustryTile::Drive) {
        return None;
    }
    let apron_height = elevation(site.apron)?;
    let door_height = elevation(site.id)?;
    let mut best = None;
    for branch in 1..=3 {
        // The connector remains on the common, unmarked approach until the
        // footway turns toward the opposite personnel frontage.
        let lead = (1..=branch).map(|d| at(site.apron, 0, d));
        let staff: Vec<_> = (1..=staff_lateral)
            .map(|x| at(site.apron, x, branch))
            .chain((branch + 1..staff_depth).map(|d| at(site.apron, staff_lateral, d)))
            .collect();
        let mut previous = apron_height;
        let ready = lead.chain(staff.iter().copied()).all(|point| {
            let Some(height) = yard_height(point) else {
                return false;
            };
            let step = previous.abs_diff(height) <= 1;
            previous = height;
            step
        });
        if !ready || previous.abs_diff(door_height) > 1 {
            continue;
        }
        let mut crossings: Vec<_> = staff
            .iter()
            .copied()
            .filter(|p| freight.contains(p))
            .collect();
        crossings.sort_unstable();
        let rank = (crossings.len(), staff.len(), branch);
        if best.as_ref().is_none_or(|(old, _, _)| rank < *old) {
            best = Some((rank, staff, crossings));
        }
    }
    let (_, staff, crossings) = best?;

    let staging = [-3, -5, -2].into_iter().find_map(|row| {
        let tiles = [(-3, row), (-2, row), (-3, row + 1), (-2, row + 1)]
            .map(|(side, depth)| at(site.loading_door, side, depth));
        if tiles
            .iter()
            .any(|p| protected.contains(p) || staff.contains(p))
        {
            return None;
        }
        flat_enough(
            tiles.into_iter().chain([
                at(site.loading_door, -1, row),
                at(site.loading_door, -1, row + 1),
            ]),
            yard_height,
        )?;
        Some(tiles)
    });

    Some(FactoryYard {
        site,
        loading,
        staff,
        staging,
        crossings,
    })
}

fn orient(origin: Point, [dx, dy]: [i32; 2], side: i32, depth: i32) -> Point {
    Point::new(
        origin.x + dy * side + dx * depth,
        origin.y - dx * side + dy * depth,
    )
}

fn across(point: Point, origin: Point, [dx, dy]: [i32; 2]) -> i32 {
    (point.x - origin.x) * dy - (point.y - origin.y) * dx
}

fn along(point: Point, origin: Point, [dx, dy]: [i32; 2]) -> i32 {
    (point.x - origin.x) * dx + (point.y - origin.y) * dy
}

fn flat_enough(
    points: impl IntoIterator<Item = Point>,
    height: impl Fn(Point) -> Option<u16>,
) -> Option<()> {
    let mut low = u16::MAX;
    let mut high = 0;
    for point in points {
        let height = height(point)?;
        low = low.min(height);
        high = high.max(height);
    }
    (high.saturating_sub(low) <= 1).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distance(a: Point, b: Point) -> u32 {
        a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
    }

    #[test]
    fn doorway_fit_keeps_the_two_users_separate_and_indexes_each_crossing() {
        for forward in [[0, -1], [1, 0], [0, 1], [-1, 0]] {
            let site = IndustrialSite::new(29, Point::new(-32, 32), forward, 10).unwrap();
            let freight = BTreeSet::from([orient(site.id, forward, 0, -1)]);
            let yard = fit_yard(site, |_| Some(50), &freight, &freight).unwrap();
            assert_eq!(yard.loading.len(), 15);
            for point in &yard.loading {
                assert!((-1..=1).contains(&across(*point, site.loading_door, forward)));
                assert!((-5..=-1).contains(&along(*point, site.loading_door, forward)));
                assert!(!yard.staff.contains(point));
                assert_eq!(site.tile(*point), Some(IndustryTile::Yard));
            }
            let contact = *yard.staff.last().unwrap();
            assert_eq!(distance(contact, site.id), 1);
            assert_eq!(contact, orient(site.id, forward, 0, -1));
            assert!(
                yard.staff
                    .windows(2)
                    .all(|pair| distance(pair[0], pair[1]) == 1)
            );
            assert_eq!(yard.crossings, vec![contact]);
            let staging = yard.staging.unwrap();
            assert!(staging.iter().all(|point| {
                site.tile(*point) == Some(IndustryTile::Yard)
                    && !yard.staff.contains(point)
                    && !yard.loading.contains(point)
            }));
            assert_eq!(staging[0], orient(site.loading_door, forward, -3, -3));

            let mut atlas = FactoryYardAtlas::default();
            atlas.insert(yard.clone());
            assert_eq!(atlas.at(contact), Some((&yard, FactoryYardRole::Crossing)));
            assert_eq!(
                atlas.at(yard.staff[0]),
                Some((&yard, FactoryYardRole::Staff))
            );
            assert_eq!(
                atlas.at(yard.loading[0]),
                Some((&yard, FactoryYardRole::Loading))
            );
            assert_eq!(
                atlas.at(staging[0]),
                Some((&yard, FactoryYardRole::Staging))
            );
            assert!(atlas.at(site.id).is_none());
            assert!(atlas.at(site.loading_door).is_none());
        }
    }

    #[test]
    fn loading_fit_checks_its_grade_and_preserves_reserved_routes_and_staff_contact() {
        let forward = [0, 1];
        let site = IndustrialSite::new(0, Point::new(19, -23), forward, 16).unwrap();
        let empty = BTreeSet::new();
        let reserve: BTreeSet<_> = (-5..=-1)
            .flat_map(|row| [-3, -2].map(|x| orient(site.loading_door, forward, x, row)))
            .collect();
        let baseline = fit_yard(site, |_| Some(50), &empty, &empty).unwrap();
        let no_staging = fit_yard(site, |_| Some(50), &reserve, &empty).unwrap();
        assert!(no_staging.staging.is_none());
        assert_eq!(baseline.loading, no_staging.loading);
        assert_eq!(baseline.staff, no_staging.staff);

        let rough = orient(site.loading_door, forward, -1, -5);
        assert!(
            fit_yard(
                site,
                |p| Some(if p == rough { 53 } else { 50 }),
                &empty,
                &empty
            )
            .is_none()
        );
        let paved_contact = *baseline.staff.last().unwrap();
        assert!(fit_yard(site, |p| (p != paved_contact).then_some(50), &empty, &empty).is_none());
        let across_first = baseline.staff[0];
        let avoid_crossing =
            fit_yard(site, |_| Some(50), &empty, &BTreeSet::from([across_first])).unwrap();
        assert!(avoid_crossing.crossings.is_empty());
        assert_ne!(baseline.staff, avoid_crossing.staff);
    }
}
