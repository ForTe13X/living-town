//! Front-counter postal branches with a separate staff workroom and dispatch point.

use std::collections::BTreeMap;

use crate::Point;

use super::RegionalWorld;

mod amenities;
mod collection;
mod program;
mod sites;

pub use amenities::{PostalAmenity, PostalAmenityKind};
pub use collection::{PostalCollection, PostalCollectionSize};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PostalTier {
    Local,
    District,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PostalFixtureKind {
    Intake,
    Lockers,
    Sort,
    Dispatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PostalFixture {
    pub at: Point,
    pub approach: Point,
    /// Clockwise quarter-turns from negative world y, toward positive world x.
    pub facing: u8,
    pub kind: PostalFixtureKind,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PostalBranch {
    pub id: Point,
    pub tier: PostalTier,
    pub entrance: Point,
    pub staff_door: Point,
    pub fixtures: Vec<PostalFixture>,
    /// An existing public sidewalk and the cardinal approach to the grade door.
    pub street_to_entrance: Vec<Point>,
    /// Optional separate street approach through the side staff door.
    pub staff_approach: Option<Vec<Point>>,
    pub collection: Option<PostalCollection>,
    pub amenities: Vec<PostalAmenity>,
    routes: BTreeMap<PostalFixtureKind, Vec<Point>>,
}

impl PostalBranch {
    pub fn fixture(&self, kind: PostalFixtureKind) -> Option<&PostalFixture> {
        self.fixtures.iter().find(|fixture| fixture.kind == kind)
    }

    pub fn fixture_at(&self, anchor: Point) -> Option<&PostalFixture> {
        self.fixtures.iter().find(|fixture| fixture.at == anchor)
    }

    pub fn amenity_occupies(&self, point: Point) -> bool {
        self.amenities
            .iter()
            .any(|amenity| amenity.occupied().any(|at| at == point))
    }

    /// Grade route from the front entrance or the interior staff door to the contact.
    pub fn route_to(&self, kind: PostalFixtureKind) -> Option<&[Point]> {
        self.routes.get(&kind).map(Vec::as_slice)
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct PostalAtlas {
    branches: BTreeMap<Point, PostalBranch>,
}

impl PostalAtlas {
    pub(super) fn fit(world: &mut RegionalWorld) -> Self {
        let mut branches = sites::fit(world);
        if world.version() >= super::POSTAL_DRESSING_REGION_GENERATOR_VERSION {
            let seed = world.seed();
            for plan in world
                .tracts
                .fitted_plans_mut()
                .chain(world.urban.fitted_plans_mut())
            {
                if let Some(branch) = branches.get_mut(&plan.id) {
                    amenities::dress(plan, branch, seed);
                }
            }
        }
        Self { branches }
    }

    pub(super) fn branches(&self) -> impl Iterator<Item = &PostalBranch> {
        self.branches.values()
    }

    pub(super) fn get(&self, id: Point) -> Option<&PostalBranch> {
        self.branches.get(&id)
    }

    pub(super) fn fit_collection(&mut self, world: &mut RegionalWorld) {
        for branch in self.branches.values_mut() {
            collection::install(world, branch);
        }
    }

    pub(super) fn blocks_collection_cart(&self, point: Point) -> bool {
        self.branches.values().any(|branch| {
            branch
                .collection
                .as_ref()
                .is_some_and(|fit| fit.cart == point)
        })
    }
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::{
        PropRole, Terrain,
        regional::{
            POSTAL_DRESSING_REGION_GENERATOR_VERSION, SURFACE_EDGE_REGION_GENERATOR_VERSION,
            TractParcel, TractParcelKind,
        },
        storeys::FloorCellKind,
    };

    fn parcels(world: &RegionalWorld) -> BTreeMap<Point, TractParcel> {
        world
            .settlement_tracts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(world.urban_districts().iter().flat_map(|s| &s.parcels))
            .map(|parcel| (parcel.id, parcel.clone()))
            .collect()
    }

    #[test]
    fn ordinary_regions_fit_postal_branches_with_signed_separate_routes() {
        for seed in [42, 731] {
            let mut world =
                RegionalWorld::with_version(seed, SURFACE_EDGE_REGION_GENERATOR_VERSION).unwrap();
            let before = parcels(&world);
            let atlas = PostalAtlas::fit(&mut world);
            let after = parcels(&world);
            for (id, prior) in before {
                assert_eq!(after[&id], prior, "preexisting parcel {id:?}");
            }
            let mut tiers = BTreeSet::new();
            let mut staff_entries = 0;
            for branch in atlas.branches() {
                tiers.insert(branch.tier);
                assert_eq!(atlas.get(branch.id), Some(branch));
                let lot = &after[&branch.id];
                let building = lot.plan_ref().unwrap();
                let floor = building
                    .resolved_storeys
                    .as_ref()
                    .unwrap()
                    .floor(0)
                    .unwrap();
                assert_eq!(lot.kind, TractParcelKind::Service);
                assert_eq!(branch.id, branch.entrance);
                assert_eq!(branch.entrance, building.door);
                assert_eq!(floor.cell(branch.entrance), Some(FloorCellKind::Door));
                assert_eq!(floor.cell(branch.staff_door), Some(FloorCellKind::Door));
                assert!(
                    building
                        .tiles
                        .iter()
                        .all(|&p| crate::regional::tract::site::within(p, lot.min, lot.max))
                );
                assert_eq!(branch.street_to_entrance.last(), Some(&branch.entrance));
                assert!(
                    branch.street_to_entrance[..branch.street_to_entrance.len() - 1]
                        .iter()
                        .all(|&p| world.tile(p).terrain == Terrain::Pavement)
                );
                assert!(
                    branch
                        .street_to_entrance
                        .windows(2)
                        .all(|pair| cardinal(pair[0], pair[1]))
                );
                let stands: BTreeSet<_> = branch.fixtures.iter().map(|f| f.approach).collect();
                assert_eq!(stands.len(), 4);
                for fixture in &branch.fixtures {
                    assert!(cardinal(fixture.at, fixture.approach));
                    assert!(world.ground_detail_blocks_at(fixture.at));
                    assert!(!world.ground_detail_blocks_at(fixture.approach));
                    assert_eq!(branch.fixture_at(fixture.at), Some(fixture));
                    assert_eq!(branch.fixture(fixture.kind), Some(fixture));
                    let route = branch.route_to(fixture.kind).unwrap();
                    let public = matches!(
                        fixture.kind,
                        PostalFixtureKind::Intake | PostalFixtureKind::Lockers
                    );
                    assert_eq!(
                        route[0],
                        if public {
                            branch.entrance
                        } else {
                            branch.staff_door
                        }
                    );
                    assert_eq!(route.last(), Some(&fixture.approach));
                    assert_eq!(route.contains(&branch.staff_door), !public);
                    assert!(route.windows(2).all(|p| cardinal(p[0], p[1])));
                    assert!(
                        route
                            .iter()
                            .all(|&p| floor.cell(p).is_some_and(FloorCellKind::walkable))
                    );
                }
                if let Some(path) = &branch.staff_approach {
                    staff_entries += 1;
                    assert_ne!(path.last(), Some(&branch.entrance));
                    assert_eq!(floor.cell(*path.last().unwrap()), Some(FloorCellKind::Door));
                    assert!(path.windows(2).all(|p| cardinal(p[0], p[1])));
                    assert!(path[..path.len() - 1].iter().all(|&p| matches!(
                        world.tile(p).terrain,
                        Terrain::Pavement | Terrain::Grass
                    )));
                }
                println!(
                    "seed {seed}: {:?} {:?}, {}m public approach, separate staff entry {:?}",
                    branch.tier,
                    branch.id,
                    branch.street_to_entrance.len() - 1,
                    branch.staff_approach.as_ref().map(|p| p.len() - 1)
                );
            }
            assert_eq!(
                tiers,
                BTreeSet::from([PostalTier::Local, PostalTier::District]),
                "seed {seed}"
            );
            assert!(staff_entries > 0, "seed {seed} has no separate staff route");
        }
    }

    #[test]
    fn fitted_amenities_have_support_and_leave_every_signed_contact_open() {
        use PostalAmenityKind::*;
        use PostalFixtureKind::{Intake, Lockers};

        for seed in [42, 731] {
            let world = RegionalWorld::with_version(seed, POSTAL_DRESSING_REGION_GENERATOR_VERSION)
                .unwrap();
            let lots = parcels(&world);
            let mut tiers = BTreeSet::new();
            for branch in world.postal_branches() {
                tiers.insert(branch.tier);
                let building = lots[&branch.id].plan_ref().unwrap();
                let floor = building
                    .resolved_storeys
                    .as_ref()
                    .unwrap()
                    .floor(0)
                    .unwrap();
                let mut occupied = BTreeSet::new();
                let mut kinds = BTreeSet::new();
                for amenity in &branch.amenities {
                    kinds.insert(amenity.kind);
                    assert!(cardinal(amenity.at, amenity.approach));
                    assert!(!world.ground_detail_blocks_at(amenity.approach));
                    assert!(
                        floor
                            .cell(amenity.approach)
                            .is_some_and(FloorCellKind::walkable)
                    );
                    let cells = amenity.occupied().collect::<Vec<_>>();
                    if matches!(amenity.kind, Artwork | Noticeboard | RestroomBasin) {
                        assert!(cells.is_empty());
                        assert_eq!(floor.cell(amenity.at), Some(FloorCellKind::Wall));
                    } else {
                        assert_eq!(
                            cells.len(),
                            if amenity.kind == WaitingBench { 2 } else { 1 }
                        );
                    }
                    for cell in cells {
                        assert!(occupied.insert(cell));
                        assert!(branch.amenity_occupies(cell));
                        assert!(world.ground_detail_blocks_at(cell));
                        let expected = match amenity.kind {
                            WaitingBench | RestroomToilet => PropRole::Chair,
                            WritingDesk => PropRole::Table,
                            StaffCabinet => PropRole::Shelf,
                            _ => unreachable!(),
                        };
                        assert!(
                            floor
                                .props
                                .iter()
                                .any(|slot| slot.point == cell && slot.role == expected)
                        );
                    }
                }
                let public = [Intake, Lockers];
                for fixture in &branch.fixtures {
                    assert!(!branch.amenity_occupies(fixture.at));
                    assert!(!branch.amenity_occupies(fixture.approach));
                    let route = branch.route_to(fixture.kind).unwrap();
                    assert_eq!(
                        route[0],
                        if public.contains(&fixture.kind) {
                            branch.entrance
                        } else {
                            branch.staff_door
                        }
                    );
                    assert!(
                        route.iter().all(|&at| !branch.amenity_occupies(at)
                            && !world.ground_detail_blocks_at(at))
                    );
                }
                let required = BTreeSet::from([
                    WaitingBench,
                    WritingDesk,
                    StaffCabinet,
                    RestroomToilet,
                    RestroomBasin,
                    Noticeboard,
                    Artwork,
                ]);
                assert!(
                    required.is_subset(&kinds),
                    "seed {seed} {:?}: {kinds:?}",
                    branch.tier
                );
                println!(
                    "seed {seed} {:?} {:?}: {} fittings {kinds:?}",
                    branch.tier,
                    branch.id,
                    branch.amenities.len()
                );
            }
            assert_eq!(
                tiers,
                BTreeSet::from([PostalTier::Local, PostalTier::District])
            );
        }
    }

    fn cardinal(a: Point, b: Point) -> bool {
        a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
    }
}
