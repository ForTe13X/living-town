use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingPlan, Chunk, ChunkCoord, Feature, Point, Terrain, Tile,
    regional::{
        CORNER_RECEIVING_REGION_GENERATOR_VERSION as CURRENT,
        MANAGED_PARK_REGION_GENERATOR_VERSION as ARCHIVE, RegionalWorld, SourceFrontage,
        TractCompound, TractTile,
    },
};

struct Witness {
    seed: u64,
    host: Point,
    block: Point,
    source_intervals: [(i32, i32, i32); 2],
    site_count: usize,
}

const WEST: Witness = Witness {
    seed: 42,
    host: Point::new(-112510, 296232),
    block: Point::new(1, -1),
    source_intervals: [(0, -112520, -112501), (1, -112501, -112482)],
    site_count: 51,
};
const EAST: Witness = Witness {
    seed: 99173,
    host: Point::new(63581, -209142),
    block: Point::new(-1, 0),
    source_intervals: [(4, 63574, 63588), (3, 63560, 63574)],
    site_count: 58,
};
const MIDBLOCK: Witness = Witness {
    seed: 20261117,
    host: Point::new(118817, 87788),
    block: Point::new(2, 0),
    source_intervals: [(2, 118807, 118828), (1, 118786, 118807)],
    site_count: 46,
};

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .unwrap()
}

fn axis(start: Point, end: Point) -> impl Iterator<Item = Point> {
    assert!(start.x == end.x || start.y == end.y);
    let dx = (end.x - start.x).signum();
    let dy = (end.y - start.y).signum();
    (0..=start.x.abs_diff(end.x) + start.y.abs_diff(end.y))
        .map(move |step| Point::new(start.x + dx * step as i32, start.y + dy * step as i32))
}

fn archive_geometry<'a>(
    world: &'a RegionalWorld,
    archive: &RegionalWorld,
    selected: &Witness,
) -> &'a TractCompound {
    let addresses = |region: &RegionalWorld| {
        region
            .highstreet_compounds()
            .map(|site| site.id)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(addresses(archive).len(), selected.site_count);
    assert_eq!(addresses(world), addresses(archive));
    let site = world.compound_for_building(selected.host).unwrap();
    let old_site = archive.compound_for_building(selected.host).unwrap();
    let mut prior_projection = site.clone();
    prior_projection
        .highstreet_frontage
        .as_mut()
        .unwrap()
        .parcels = None;
    prior_projection.side_receiving = None;
    assert_eq!(&prior_projection, old_site);

    let frontage = site.highstreet_frontage.unwrap();
    let provenance = frontage.parcels.unwrap();
    let [dx, dy] = site.forward;
    assert_eq!(dx, 0);
    assert_eq!(dy.abs(), 1);
    assert_eq!(frontage.sidewalk.x, frontage.street.x);
    assert_eq!((site.id.y - frontage.street.y).signum(), dy);
    for ((slot, left, right), (source, original)) in selected.source_intervals.into_iter().zip(
        provenance
            .sources
            .into_iter()
            .zip([site.id, frontage.former_yard]),
    ) {
        assert_eq!(
            source,
            SourceFrontage {
                block: selected.block,
                slot,
                inward: site.forward,
                street_y: frontage.street.y,
                left,
                right,
            }
        );
        assert!((left..right).contains(&original.x));
    }
    let [a, b] = provenance.sources;
    assert_eq!(a.slot.abs_diff(b.slot), 1);
    assert!(a.right == b.left || b.right == a.left);

    let members = [site.produce.entrance, site.lobby, site.stationery.entrance];
    for (id, address) in members.into_iter().zip(provenance.addresses) {
        let plan = building(world, id);
        assert_eq!(plan, building(archive, id));
        assert_eq!(address.entrance, id);
        assert_eq!(address.outside, Point::new(id.x - dx, id.y - dy));
        assert_eq!(plan.door, id);
        assert_eq!(world.tile(id).feature, Some(Feature::Door));
        assert_eq!(world.building_id_at(id), Some(id));
        assert!(world.tile(address.outside).walkable());
        assert_eq!(world.building_id_at(address.outside), None);
        let min = Point::new(
            plan.tiles.iter().map(|p| p.x).min().unwrap(),
            plan.tiles.iter().map(|p| p.y).min().unwrap(),
        );
        let max = Point::new(
            plan.tiles.iter().map(|p| p.x).max().unwrap() + 1,
            plan.tiles.iter().map(|p| p.y).max().unwrap() + 1,
        );
        assert_eq!((address.min, address.max), (min, max));
        assert!((a.left.min(b.left)..=a.right.max(b.right)).contains(&min.x));
        assert!(max.x <= a.right.max(b.right));
    }

    for shop in [site.produce, site.stationery] {
        assert_eq!(world.tile(shop.receiving).feature, Some(Feature::Door));
        assert_eq!(world.building_id_at(shop.receiving), Some(shop.entrance));
        assert_eq!(world.tile(shop.receiving), archive.tile(shop.receiving));
    }
    site
}

fn connector_chunks(
    world: &RegionalWorld,
    archive: &RegionalWorld,
    site: &TractCompound,
    coords: &BTreeSet<ChunkCoord>,
) {
    let access = site.side_receiving.as_ref().unwrap();
    let earliest: BTreeMap<_, Chunk> = coords
        .iter()
        .rev()
        .map(|&coord| (coord, world.chunk(coord)))
        .collect();
    for &coord in coords {
        let archived = archive.chunk(coord);
        let current = world.chunk(coord);
        assert_eq!(current, earliest[&coord]);
        let min = coord.origin();
        for (index, (&before, &after)) in archived.tiles.iter().zip(&current.tiles).enumerate() {
            let offset = index as i32;
            let at = Point::new(
                min.x + offset.rem_euclid(worldgen::CHUNK_SIZE),
                min.y + offset.div_euclid(worldgen::CHUNK_SIZE),
            );
            let expected = if access.paved(at) {
                assert_eq!(before.terrain, Terrain::Grass, "{at:?}");
                assert_eq!(before.feature, None, "{at:?}");
                Tile {
                    terrain: Terrain::Pavement,
                    ..before
                }
            } else {
                before
            };
            assert_eq!(after, expected, "{at:?}");
        }
    }
}

fn assert_crossing(
    world: &RegionalWorld,
    archive: &RegionalWorld,
    site: &TractCompound,
    [sidewalk, street, apron]: [Point; 3],
    signed_door: Point,
    new_tiles: usize,
) {
    let access = site
        .side_receiving
        .as_ref()
        .expect("protected corner approach");
    assert_eq!(
        [access.sidewalk, access.street, access.apron],
        [sidewalk, street, apron]
    );
    assert_eq!(access.receiving_door, signed_door);
    assert_eq!(world.tile(access.marker_wall).feature, Some(Feature::Wall));
    assert_eq!(
        world.building_id_at(access.marker_wall),
        world.building_id_at(signed_door)
    );
    assert_eq!(access.marker_wall.y, signed_door.y);
    assert!((1..=2).contains(&access.marker_wall.x.abs_diff(signed_door.x)));

    let first = apron.x.min(sidewalk.x) + 1;
    let last = apron.x.max(sidewalk.x);
    let expected: Vec<_> = (first..last)
        .flat_map(|x| (apron.y - 1..=apron.y + 1).map(move |y| Point::new(x, y)))
        .collect();
    assert_eq!(access.connector(), expected);
    assert_eq!(expected.len(), new_tiles);
    for &p in &expected {
        assert!(access.paved(p));
        assert_eq!(archive.compound_at(p).map(|site| site.id), None);
        assert_eq!(world.compound_at(p).map(|site| site.id), Some(site.id));
        assert_eq!(world.compound_tile(p), Some(TractTile::Path));
        assert_eq!(world.building_id_at(p), None);
        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
        assert!(world.tile(p).walkable());
        if p.y < apron.y + 1 {
            let next_row = Point::new(p.x, p.y + 1);
            assert!(
                world
                    .tile(p)
                    .elevation
                    .abs_diff(world.tile(next_row).elevation)
                    <= 1
            );
        }
        assert_eq!(
            world
                .compounds_in_chunk(p.chunk())
                .filter(|other| other.id == site.id)
                .count(),
            1
        );
    }

    for dy in -1..=1 {
        let from = Point::new(apron.x, apron.y + dy);
        let parallel_sidewalk = Point::new(sidewalk.x, sidewalk.y + dy);
        let cells: Vec<_> = axis(from, parallel_sidewalk).collect();
        for pair in cells.windows(2) {
            assert!(
                world
                    .tile(pair[0])
                    .elevation
                    .abs_diff(world.tile(pair[1]).elevation)
                    <= 1
            );
        }
        for endpoint in [from, parallel_sidewalk] {
            assert!(!access.paved(endpoint));
            assert_eq!(world.tile(endpoint), archive.tile(endpoint));
            assert_eq!(world.tile(endpoint).terrain, Terrain::Pavement);
        }
        assert_eq!(
            world.compound_at(parallel_sidewalk).map(|site| site.id),
            None
        );
    }

    let frontage = site.highstreet_frontage.unwrap();
    let intersection = Point::new(street.x, frontage.street.y);
    for p in axis(street, intersection).chain(axis(intersection, frontage.street)) {
        assert!(!access.paved(p));
        assert_eq!(world.tile(p), archive.tile(p));
        assert_eq!(world.tile(p).terrain, Terrain::Road);
        assert_eq!(world.compound_at(p).map(|site| site.id), None);
    }
    let turn = Point::new(sidewalk.x, frontage.sidewalk.y);
    let walk: Vec<_> = axis(sidewalk, turn)
        .chain(axis(turn, frontage.sidewalk).skip(1))
        .collect();
    for &p in &walk {
        assert_eq!(world.tile(p), archive.tile(p));
        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
        assert!(world.tile(p).walkable());
        assert_eq!(world.compound_at(p).map(|site| site.id), None);
    }
    assert!(
        walk.windows(2)
            .any(|pair| pair[0].chunk() != pair[1].chunk())
    );
    let coords = walk.into_iter().chain(expected).map(Point::chunk).collect();
    connector_chunks(world, archive, site, &coords);
}

#[test]
fn ordinary_corners_fit_opposite_receiving_approaches_without_moving_addresses() {
    for (witness, anchors, door, count) in [
        (
            WEST,
            [
                Point::new(-112521, 296220),
                Point::new(-112525, 296220),
                Point::new(-112514, 296220),
            ],
            Point::new(-112510, 296223),
            18,
        ),
        (
            EAST,
            [
                Point::new(63589, -209129),
                Point::new(63594, -209129),
                Point::new(63585, -209129),
            ],
            Point::new(63581, -209132),
            9,
        ),
    ] {
        let world = RegionalWorld::with_version(witness.seed, CURRENT).unwrap();
        let archive = RegionalWorld::with_version(witness.seed, ARCHIVE).unwrap();
        let site = archive_geometry(&world, &archive, &witness);
        assert_crossing(&world, &archive, site, anchors, door, count);
        if witness.seed == 42 {
            let seam = world
                .compound_for_building(Point::new(-62636, 261766))
                .unwrap();
            let seam_access = seam
                .side_receiving
                .as_ref()
                .expect("western connector-only chunk");
            let beyond = Point::new(-62641, 261779);
            let apron_edge = Point::new(-62640, 261779);
            assert_ne!(beyond.chunk(), apron_edge.chunk());
            assert!(seam_access.paved(beyond));
            assert!(seam.receiving_apron.contains(&apron_edge));
            assert!(
                archive
                    .compounds_in_chunk(beyond.chunk())
                    .all(|site| site.id != seam.id)
            );
            assert_eq!(world.compound_at(beyond).map(|site| site.id), Some(seam.id));
            assert_eq!(
                world
                    .compounds_in_chunk(beyond.chunk())
                    .filter(|site| site.id == seam.id)
                    .count(),
                1
            );
            connector_chunks(
                &world,
                &archive,
                seam,
                &BTreeSet::from([beyond.chunk(), apron_edge.chunk()]),
            );
        }
    }
}

#[test]
fn midblock_keeps_provenance_but_never_takes_over_neighbor_slots() {
    let world = RegionalWorld::with_version(MIDBLOCK.seed, CURRENT).unwrap();
    let archive = RegionalWorld::with_version(MIDBLOCK.seed, ARCHIVE).unwrap();
    let site = archive_geometry(&world, &archive, &MIDBLOCK);
    assert!(site.side_receiving.is_none());

    let min = Point::new(118764, 87768).chunk();
    let max = Point::new(118850, 87793).chunk();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let coord = ChunkCoord::new(x, y);
            assert_eq!(world.chunk(coord), archive.chunk(coord));
        }
    }
}
