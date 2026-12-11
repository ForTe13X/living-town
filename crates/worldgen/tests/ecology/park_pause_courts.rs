use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Feature, Point, Terrain,
    regional::{
        NeighborhoodPark, PARK_PAUSE_COURT_REGION_GENERATOR_VERSION, ParkPauseCourtSize, ParkPlant,
        RETAIL_RESERVE_REGION_GENERATOR_VERSION, RegionalWorld, TractTile,
    },
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn paths(park: &NeighborhoodPark, from: Point) -> BTreeMap<Point, u32> {
    let mut reached = BTreeMap::from([(from, 0)]);
    let mut pending = VecDeque::from([from]);
    while let Some(p) = pending.pop_front() {
        let next = reached[&p] + 1;
        for (dx, dy) in DIRECTIONS {
            let q = Point::new(p.x + dx, p.y + dy);
            if park.tile(q) == Some(TractTile::Path)
                && let std::collections::btree_map::Entry::Vacant(slot) = reached.entry(q)
            {
                slot.insert(next);
                pending.push_back(q);
            }
        }
    }
    reached
}

fn touches(plant: &ParkPlant, p: Point) -> bool {
    let dx = (10 * i64::from(plant.at.x.abs_diff(p.x)) - 5).max(0);
    let dy = (10 * i64::from(plant.at.y.abs_diff(p.y)) - 5).max(0);
    dx * dx + dy * dy <= i64::from(plant.radius_dm).pow(2)
}

#[test]
fn signed_park_courts_add_clear_seating_without_displacing_paths_or_plants() {
    let mut primary = 0;
    let mut pockets = 0;
    let mut layouts = [false; 2];

    for (seed, pocket_center) in [
        (42, Point::new(76537, -232412)),
        (13781, Point::new(43310, -228918)),
    ] {
        let before =
            RegionalWorld::with_version(seed, RETAIL_RESERVE_REGION_GENERATOR_VERSION).unwrap();
        let after =
            RegionalWorld::with_version(seed, PARK_PAUSE_COURT_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(
            before.urban_districts().len(),
            after.urban_districts().len()
        );
        for (old, new) in before.urban_districts().iter().zip(after.urban_districts()) {
            assert_eq!(old.id, new.id);
            assert_eq!(old.blocks, new.blocks);
            assert_eq!(old.parcels, new.parcels);
            assert_eq!(old.crossings(), new.crossings());
            assert_eq!(old.approach_curves(), new.approach_curves());
            assert_eq!(old.parks().count(), new.parks().count());
            for (index, (archived, park)) in old.parks().zip(new.parks()).enumerate() {
                assert!(archived.pause_court().is_none());
                assert_eq!(archived.kind, park.kind);
                assert_eq!(
                    (archived.center, archived.min, archived.max),
                    (park.center, park.min, park.max)
                );
                assert_eq!(archived.entrances, park.entrances);
                assert_eq!(archived.entrance_steps(), park.entrance_steps());
                assert_eq!(archived.frontages, park.frontages);
                assert_eq!(archived.pavilion, park.pavilion);
                assert_eq!(archived.compact_birch(), park.compact_birch());
                assert!(archived.plants().eq(park.plants()));
                let Some(court) = park.pause_court() else {
                    assert_eq!(park, archived);
                    continue;
                };
                if index == 0 {
                    primary += 1;
                } else {
                    pockets += 1;
                }
                let (layout, count) = match court.size {
                    ParkPauseCourtSize::Single => (0, 1),
                    ParkPauseCourtSize::Paired => (1, 2),
                };
                layouts[layout] = true;
                assert_eq!(court.seats.len(), count);
                assert_eq!(court.cells.len(), 2 * (count + 1));
                assert_eq!(
                    court.cells.iter().collect::<BTreeSet<_>>().len(),
                    court.cells.len()
                );
                assert_eq!(archived.tile(court.join), Some(TractTile::Path));
                for &p in &court.cells {
                    assert!(matches!(
                        archived.tile(p),
                        Some(TractTile::Lawn | TractTile::ParkBench { .. })
                    ));
                    assert!(!park.plants().any(|plant| touches(plant, p)));
                    assert!(park.pavilion.is_none_or(|roof| roof.roof_cell(p).is_none()));
                    assert!(after.building_id_at(p).is_none());
                    assert!(!after.parking_pavement_at(p));
                    assert!(after.residential_drive_at(p).is_none());
                }
                for (p, role) in archived.tiles() {
                    if !court.cells.contains(&p) {
                        assert_eq!(park.tile(p), Some(role));
                        assert_eq!(after.tile(p), before.tile(p));
                    }
                }
                let mut benches = BTreeSet::new();
                for seat in &court.seats {
                    assert!(benches.insert(seat.bench));
                    assert_eq!(
                        park.tile(seat.bench),
                        Some(TractTile::ParkBench {
                            facing: seat.facing
                        })
                    );
                    assert_eq!(after.tile(seat.bench).feature, Some(Feature::Wall));
                    assert!(!after.tile(seat.bench).walkable());
                    assert_eq!(
                        seat.stand,
                        Point::new(seat.bench.x + seat.facing[0], seat.bench.y + seat.facing[1])
                    );
                    assert_eq!(seat.approach.first(), Some(&court.join));
                    assert_eq!(seat.approach.last(), Some(&seat.stand));
                    assert!(seat.approach.windows(2).all(|p| distance(p[0], p[1]) == 1));
                    for &p in &seat.approach {
                        assert_eq!(park.tile(p), Some(TractTile::Path));
                        assert_eq!(after.tile(p).terrain, Terrain::Pavement);
                        assert!(after.tile(p).walkable() && !after.ground_detail_blocks_at(p));
                    }
                }
                for gate in park.entrances {
                    let now = paths(park, gate);
                    assert!(
                        paths(archived, gate)
                            .iter()
                            .all(|(point, length)| now.get(point) == Some(length))
                    );
                    assert!(
                        court
                            .cells
                            .iter()
                            .filter(|p| !benches.contains(p))
                            .all(|p| now.contains_key(p))
                    );
                }
            }
        }
        let park = after.neighborhood_park_at(pocket_center).unwrap();
        assert_eq!(park.entrance_steps(), [Some(6), Some(5)]);
        assert!(park.pause_court().is_some(), "seed {seed} pocket contact");
    }
    assert!(primary > 0 && pockets > 0 && layouts == [true, true]);
}
