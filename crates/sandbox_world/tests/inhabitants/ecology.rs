use sandbox_world::{Sandbox, WORLD_TICK};
use std::collections::BTreeSet;
use worldgen::{
    ChunkCoord, Terrain,
    ecology::{PlantKind, Species},
};

#[test]
fn regional_shore_and_expedition_regrow_identical_habitats_after_cold_resume() {
    for mut world in [Sandbox::new(731), Sandbox::new_region(42).unwrap()] {
        let shore = world.atlas().map(|a| a.shore_sites()[0].water);
        let at = shore.unwrap_or(world.player()).chunk();
        world.advance_time(WORLD_TICK * 33 + WORLD_TICK / 2);
        let save = world.to_json().unwrap();
        let mut loaded = Sandbox::from_json(&save).unwrap();
        assert_eq!(save, loaded.to_json().unwrap());
        world.advance_time(WORLD_TICK / 2);
        loaded.advance_time(WORLD_TICK / 2);
        assert_eq!(34, loaded.inhabitant_tick());
        let mut plants = BTreeSet::new();
        let mut species = BTreeSet::new();
        for y in -1..=1 {
            for x in -1..=1 {
                let coord = ChunkCoord::new(at.x + x, at.y + y);
                let c = world.ecology_chunk(coord);
                let replay = loaded.ecology_chunk(coord);
                assert_eq!(c, replay);
                for plant in &c.vegetation {
                    let t = world.tile(plant.at);
                    assert!(
                        t.feature.is_none()
                            && matches!(
                                t.terrain,
                                Terrain::Grass | Terrain::Sand | Terrain::Forest
                            )
                    );
                    plants.insert(plant.kind);
                }
                let animals: Vec<_> = c.animals(world.inhabitant_tick()).collect();
                assert_eq!(
                    animals,
                    replay.animals(loaded.inhabitant_tick()).collect::<Vec<_>>()
                );
                for a in animals {
                    assert!(
                        a.species.inhabits(world.tile(a.at))
                            && a.species.inhabits(world.tile(a.next))
                    );
                    species.insert(a.species);
                }
            }
        }
        assert!(!plants.is_empty() && !species.is_empty());
        if shore.is_some() {
            assert!(species.contains(&Species::Mallard) && plants.contains(&PlantKind::Reed));
        }
    }
}
