//! Fit the handcart bay beside the branch's signed exterior staff walk.

use std::collections::BTreeSet;

use crate::{Point, Terrain};

use super::{PostalBranch, RegionalWorld, program::offset};
use crate::regional::{TractParcel, TractTile, tract::site::within};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PostalCollectionSize {
    Compact,
    Standard,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PostalCollection {
    pub cart: Point,
    pub approach: Point,
    /// Clockwise quarter-turns from -Y toward +X, from the cart toward its contact.
    pub facing: u8,
    /// Exterior staff door. The internal counter threshold remains `PostalBranch::staff_door`.
    pub door: Point,
    pub apron: Vec<Point>,
    pub size: PostalCollectionSize,
}

pub(super) fn install(world: &mut RegionalWorld, branch: &mut PostalBranch) {
    let Some([mouth, path @ .., door]) = branch.staff_approach.as_deref() else {
        return;
    };
    if path.is_empty() || branch.street_to_entrance.contains(mouth) {
        return;
    }
    let urban = world.urban_districts().iter().find_map(|site| {
        let lot = site.parcels.iter().find(|lot| lot.id == branch.id)?;
        let fit = fit(world, branch, lot, path, *door, |p| site.tile(p))?;
        Some((site.id, fit))
    });
    if let Some((site, fit)) = urban {
        world
            .urban
            .pave_postal_route(site, path.iter().chain(&fit.apron).copied());
        branch.collection = Some(fit);
        return;
    }
    let tract = world.settlement_tracts().iter().find_map(|site| {
        let lot = site.parcels.iter().find(|lot| lot.id == branch.id)?;
        let fit = fit(world, branch, lot, path, *door, |p| site.tile(p))?;
        Some((site.id, fit))
    });
    if let Some((site, fit)) = tract {
        world
            .tracts
            .pave_postal_route(site, path.iter().chain(&fit.apron).copied());
        branch.collection = Some(fit);
    }
}

fn fit(
    world: &RegionalWorld,
    branch: &PostalBranch,
    lot: &TractParcel,
    path: &[Point],
    door: Point,
    surface: impl Fn(Point) -> Option<TractTile>,
) -> Option<PostalCollection> {
    let grade = world.tile(door).elevation;
    let clear = |p| {
        if !within(p, lot.min, lot.max)
            || within(p, lot.path.0, lot.path.1)
            || branch.street_to_entrance.contains(&p)
        {
            return false;
        }
        let tile = world.tile(p);
        matches!(
            (surface(p), tile.terrain),
            (Some(TractTile::Lawn), Terrain::Grass) | (Some(TractTile::Path), Terrain::Pavement)
        ) && tile.elevation == grade
            && tile.feature.is_none()
            && world.atlas().is_dry_ground(p)
            && world.building_id_at(p).is_none()
            && !world.ground_detail_blocks_at(p)
            && world.urban_verge_plant_at(p).is_none()
            && !world.parking_pavement_at(p)
            && world.residential_drive_at(p).is_none()
            && world.urban_crossing_at(p).is_none()
            && world.neighborhood_park_at(p).is_none()
            && world.frontage_yard_at(p).is_none()
            && world.airport_at(p).is_none()
            && world.airport_link_surface_at(p).is_none()
            && world.airport_coach_surface_at(p).is_none()
    };
    if !path.iter().copied().all(clear) {
        return None;
    }
    let available = lot_cells(lot)
        .filter(|&p| clear(p))
        .collect::<BTreeSet<_>>();
    for (size, end) in [
        (PostalCollectionSize::Standard, 1),
        (PostalCollectionSize::Compact, 0),
    ] {
        for &approach in path.iter().rev().skip(1) {
            for (facing, toward) in CARDINAL.into_iter().enumerate() {
                let cart = offset(approach, toward, -1);
                if path.contains(&cart) || surface(cart) != Some(TractTile::Lawn) {
                    continue;
                }
                for along in [[-toward[1], toward[0]], [toward[1], -toward[0]]] {
                    let apron = (-1..=end)
                        .flat_map(|step| [offset(approach, along, step), offset(cart, along, step)])
                        .collect::<BTreeSet<_>>();
                    if !apron.is_subset(&available)
                        || apron.iter().filter(|p| path.contains(p)).count() < 2
                        || world
                            .urban_verges
                            .intersecting(&[cart].into())
                            .iter()
                            .any(|p| !p.kind.is_tree())
                    {
                        continue;
                    }
                    return Some(PostalCollection {
                        cart,
                        approach,
                        facing: facing as u8,
                        door,
                        apron: apron.into_iter().collect(),
                        size,
                    });
                }
            }
        }
    }
    None
}

fn lot_cells(lot: &TractParcel) -> impl Iterator<Item = Point> {
    (lot.min.y..lot.max.y).flat_map(|y| (lot.min.x..lot.max.x).map(move |x| Point::new(x, y)))
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::regional::{LIBRARY_PRINT_REGION_GENERATOR_VERSION, PostalTier};

    #[test]
    fn collection_fits_on_existing_grade_routes_in_ordinary_regions() {
        let mut tiers = BTreeSet::new();
        let mut sizes = BTreeSet::new();
        for seed in [42, 731, 13781] {
            let previous =
                RegionalWorld::with_version(seed, LIBRARY_PRINT_REGION_GENERATOR_VERSION).unwrap();
            let world = RegionalWorld::new(seed).unwrap();
            assert_eq!(
                world.postal_branches().count(),
                previous.postal_branches().count()
            );
            let mut fits = 0;
            for branch in world.postal_branches() {
                let prior = previous.postal_branch(branch.id).unwrap();
                let mut retained = branch.clone();
                retained.collection = None;
                assert_eq!(&retained, prior);
                let Some(collection) = &branch.collection else {
                    continue;
                };
                fits += 1;
                tiers.insert(branch.tier);
                sizes.insert(collection.size);
                let path = prior.staff_approach.as_ref().unwrap();
                assert_eq!(path.last(), Some(&collection.door));
                assert_ne!(collection.door, branch.staff_door);
                assert!(path.contains(&collection.approach));
                assert!(!path.contains(&collection.cart));
                assert_eq!(
                    offset(collection.cart, CARDINAL[usize::from(collection.facing)], 1),
                    collection.approach
                );
                assert!(world.ground_detail_blocks_at(collection.cart));
                assert!(!previous.ground_detail_blocks_at(collection.cart));
                let expected_apron = match collection.size {
                    PostalCollectionSize::Compact => 4,
                    PostalCollectionSize::Standard => 6,
                };
                assert_eq!(collection.apron.len(), expected_apron);
                assert!(collection.apron.contains(&collection.cart));
                assert!(collection.apron.contains(&collection.approach));
                let grade = world.tile(collection.door).elevation;
                let paved = collection.apron.iter().chain(&path[1..path.len() - 1]);
                let mut chunks = BTreeMap::new();
                for &point in paved {
                    let tile = world.tile(point);
                    assert_eq!(tile.terrain, Terrain::Pavement);
                    assert_eq!(tile.elevation, grade);
                    assert_eq!(
                        world.ground_detail_blocks_at(point),
                        point == collection.cart
                    );
                    assert!(!branch.street_to_entrance.contains(&point));
                    assert!(previous.urban_verge_plant_at(point).is_none());
                    assert_eq!(
                        world.urban_verge_plants_in_chunk(point.chunk()),
                        previous.urban_verge_plants_in_chunk(point.chunk())
                    );
                    let chunk = chunks
                        .entry(point.chunk())
                        .or_insert_with(|| world.chunk(point.chunk()));
                    assert_eq!(chunk.tile(point), Some(tile));
                }
                for &point in &branch.street_to_entrance {
                    assert_eq!(world.tile(point), previous.tile(point));
                }
                println!(
                    "seed {seed} {:?} {:?} staff {:?}, cart {:?}, contact {:?}, facing {}, {:?}",
                    branch.tier,
                    branch.id,
                    collection.door,
                    collection.cart,
                    collection.approach,
                    collection.facing,
                    collection.size
                );
            }
            assert!(fits > 0, "seed {seed} has no eligible postal collection");
        }
        assert_eq!(
            tiers,
            BTreeSet::from([PostalTier::Local, PostalTier::District])
        );
        assert_eq!(
            sizes,
            BTreeSet::from([
                PostalCollectionSize::Compact,
                PostalCollectionSize::Standard
            ])
        );
    }
}
