use std::collections::BTreeSet;

use worldgen::{
    BuildingKind, Feature, Point, Terrain,
    regional::RegionalWorld,
    storeys::{FloorCellKind, plan_building},
};

#[test]
fn farms_coast_and_workshop_programs_agree_with_streamed_tiles() {
    let mut observed_variants = BTreeSet::new();
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).unwrap();
        let mut variants = BTreeSet::new();
        let mut workshop_ids = BTreeSet::new();
        let mut fallback = 0;
        let spawn = world.spawn();
        let mut towns: Vec<_> = world
            .atlas()
            .settlements()
            .iter()
            .copied()
            .filter(|t| t.kind == worldgen::region::SettlementKind::Town)
            .filter(|t| {
                world.industrial_sites().iter().any(|s| {
                    i64::from(s.access.x - t.center.x).pow(2)
                        + i64::from(s.access.y - t.center.y).pow(2)
                        <= i64::from(t.radius + 850).pow(2)
                })
            })
            .collect();
        towns.sort_by_key(|t| {
            (
                i64::from(t.center.x - spawn.x).pow(2) + i64::from(t.center.y - spawn.y).pow(2),
                t.id,
            )
        });
        // The current generator groups workshops on freight approaches, often outside
        // the spawn neighborhood. Discover real workshop addresses before streaming.
        let mut chunks = BTreeSet::new();
        for town in towns {
            let min = Point::new(town.center.x - town.radius, town.center.y - town.radius);
            let max = Point::new(
                town.center.x + town.radius + 1,
                town.center.y + town.radius + 1,
            );
            chunks.extend(
                world
                    .district_frontages(town, min, max)
                    .into_iter()
                    .filter(|b| b.kind == BuildingKind::Workshop)
                    .map(|b| b.door.chunk()),
            );
            if chunks.len() >= 16 {
                break;
            }
        }
        for coord in chunks {
            for plan in world.buildings_in_chunk(coord) {
                if plan.kind != BuildingKind::Workshop || !workshop_ids.insert(plan.id) {
                    continue;
                }
                let structure = plan_building(&plan);
                if structure.stairs.is_empty() {
                    fallback += 1;
                    continue;
                }
                let ground = structure.floor(0).unwrap();
                let doors = ground
                    .cells
                    .iter()
                    .filter(|cell| cell.kind == FloorCellKind::Door);
                let mut count = 0;
                for door in doors {
                    count += 1;
                    assert_eq!(world.tile(door.point).feature, Some(Feature::Door));
                    let chunk = world.chunk(door.point.chunk());
                    assert_eq!(chunk.tile(door.point), Some(world.tile(door.point)));
                    assert_eq!(world.building_id_at(door.point), Some(plan.id));
                    assert!(world.buildings_in_chunk(chunk.coord).contains(&plan));
                }
                variants.insert(count);
                let loft = structure.floor(1).unwrap();
                assert!(
                    loft.cells
                        .iter()
                        .filter(|c| c.kind == FloorCellKind::Opening)
                        .count()
                        > 3
                );
                assert!(
                    loft.cells.iter().filter(|c| c.kind.walkable()).count()
                        < ground.cells.iter().filter(|c| c.kind.walkable()).count()
                );
            }
        }
        assert!(!variants.is_empty());
        eprintln!(
            "seed {seed} freight-served town workshops {} with {fallback} fit fallbacks and portal counts {variants:?}",
            workshop_ids.len()
        );
        observed_variants.extend(variants);

        let farms = world.farmsteads();
        assert!(!farms.is_empty());
        for farm in farms.iter().step_by(311) {
            assert_eq!(world.tile(farm.access).terrain, Terrain::Road);
            assert_eq!(world.tile(farm.yard).terrain, Terrain::Pavement);
            assert!(world.atlas().county_road(farm.access));
            for door in [farm.house, farm.shed] {
                let chunk = world.chunk(door.chunk());
                assert_eq!(chunk.tile(door), Some(world.tile(door)));
                assert_eq!(world.tile(door).feature, Some(Feature::Door));
                assert_eq!(world.building_id_at(door), Some(door));
                let plan = world
                    .buildings_in_chunk(chunk.coord)
                    .into_iter()
                    .find(|plan| plan.id == door)
                    .unwrap();
                if door == farm.house {
                    let [unit] = plan.dwellings.as_slice() else {
                        panic!("farmhouse must declare one dwelling")
                    };
                    assert_eq!((unit.entrance.point, unit.entrance.level), (door, 0));
                    assert_eq!(unit.cells.len() + 1, plan.room_tiles.len());
                } else {
                    assert!(plan.dwellings.is_empty());
                }
            }
        }

        for site in world.atlas().shore_sites() {
            let lake = world.atlas().lake_at(site.water).unwrap();
            let edge = lake.shoreline_x(site.water.y).unwrap();
            let water = Point::new(edge, site.water.y);
            assert_ne!(
                world.tile(Point::new(edge - 1, water.y)).terrain,
                Terrain::Water
            );
            assert_eq!(world.tile(water).terrain, Terrain::Water);
            assert_eq!(
                world.chunk(water.chunk()).tile(water),
                Some(world.tile(water))
            );
            assert_eq!(world.building_id_at(water), None);
        }
        eprintln!("seed {seed} has {} farmsteads", farms.len());
    }
    assert_eq!(observed_variants, BTreeSet::from([3, 4]));
}
