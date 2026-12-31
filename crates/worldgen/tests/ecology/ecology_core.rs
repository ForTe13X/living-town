use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    ChunkCoord, Feature, Point, Terrain, Tile,
    ecology::{EcologyChunk, PlantKind, Species},
};

fn landscape(p: Point) -> Option<Tile> {
    if !p.in_bounds() {
        return None;
    }
    let terrain = match (p.y.rem_euclid(47), p.x.rem_euclid(63)) {
        (0, _) => Terrain::Pavement,
        (1, _) => Terrain::Field,
        (2, _) => Terrain::Bridge,
        (3, _) => Terrain::Road,
        (4, _) => Terrain::Floor,
        (_, 0..=10) => Terrain::Water,
        (_, 11) => Terrain::Sand,
        (_, 12..=39) => Terrain::Grass,
        _ => Terrain::Forest,
    };
    let feature = ((p.x + p.y).rem_euclid(13) == 0).then_some(Feature::Wall);
    Some(Tile {
        terrain,
        feature,
        elevation: 112,
    })
}

#[test]
fn signed_neighbor_queries_agree_on_each_step_and_habitat() {
    for seed in [3, 42, 731] {
        let coords: Vec<_> = (-2..=2)
            .flat_map(|y| (-2..=2).map(move |x| ChunkCoord::new(x, y)))
            .collect();
        let generate = |c| (c, EcologyChunk::generate(seed, c, landscape));
        let chunks: BTreeMap<_, _> = coords.iter().copied().map(generate).collect();
        let reverse: BTreeMap<_, _> = coords.iter().rev().copied().map(generate).collect();
        assert_eq!(chunks, reverse);
        let mut plants = BTreeSet::new();
        for (&coord, c) in &chunks {
            for f in &c.vegetation {
                assert_eq!(f.at.chunk(), coord);
                let t = landscape(f.at).unwrap();
                assert!(t.feature.is_none() && (1..=3).contains(&f.density));
                assert!(match f.kind {
                    PlantKind::MeadowGrass | PlantKind::Wildflower => t.terrain == Terrain::Grass,
                    PlantKind::Fern => t.terrain == Terrain::Forest,
                    PlantKind::Reed =>
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .iter()
                            .any(|&(dx, dy)| landscape(Point::new(f.at.x + dx, f.at.y + dy))
                                .unwrap()
                                .terrain
                                == Terrain::Water),
                });
                plants.insert(f.kind);
            }
        }
        assert_eq!(plants.len(), 4);
        let mut kinds = BTreeSet::new();
        let mut crossings = BTreeSet::new();
        for t in (0..45).chain([u64::MAX - 1]) {
            let mut people = BTreeMap::new();
            for (&coord, c) in &chunks {
                for a in c.animals(t) {
                    assert_eq!(a.at.chunk(), coord);
                    assert!(people.insert(a.id, a).is_none());
                    assert!(
                        a.species.inhabits(landscape(a.at).unwrap())
                            && a.species.inhabits(landscape(a.next).unwrap())
                    );
                    assert!(a.at.x.abs_diff(a.next.x) + a.at.y.abs_diff(a.next.y) <= 1);
                    assert!(a.phase < a.step_ticks);
                    kinds.insert(a.species);
                }
            }
            for a in people.values() {
                let expected = if a.phase + 1 == a.step_ticks {
                    a.next
                } else {
                    a.at
                };
                if let Some(target) = chunks.get(&expected.chunk()) {
                    let next = target.animals(t + 1).find(|b| b.id == a.id).unwrap();
                    assert_eq!(next.at, expected);
                    if a.at.chunk() != next.at.chunk() {
                        crossings.insert(a.id);
                    }
                }
            }
        }
        assert_eq!(
            kinds,
            BTreeSet::from([Species::Hare, Species::Grouse, Species::Mallard])
        );
        assert!(!crossings.is_empty(), "seed {seed}");
    }
}

#[test]
fn outside_chunks_never_sample_or_wrap_back_inside_the_world() {
    for n in [i32::MIN, i32::MAX] {
        let chunk = EcologyChunk::generate(0, ChunkCoord::new(n, 0), |_| {
            panic!("sampled out of bounds")
        });
        assert!(chunk.vegetation.is_empty() && chunk.animals(u64::MAX).next().is_none());
    }
}

#[test]
fn mature_canopy_keeps_spacing_and_clear_verges_across_signed_chunks() {
    let forest = |p: Point| {
        Some(Tile {
            terrain: if p.x <= -17 {
                Terrain::Field
            } else if p.y == 2 {
                Terrain::Road
            } else {
                Terrain::Forest
            },
            feature: (p.x == 7 && p.y == 7).then_some(Feature::Wall),
            elevation: 113,
        })
    };
    let coords: Vec<_> = (-2..=2)
        .flat_map(|y| (-2..=2).map(move |x| ChunkCoord::new(x, y)))
        .collect();
    for (seed, version) in [(42, 215), (97, 300), (731, 400)] {
        let generate =
            |coord| EcologyChunk::generate_for_version(seed, version, coord, forest, |_| false);
        let mut all = BTreeSet::new();
        let mut species = BTreeSet::new();
        let mut ages = BTreeSet::new();
        for &coord in &coords {
            let cd = generate(coord);
            assert_eq!(
                cd.canopy,
                worldgen::ecology::canopy_for_version_in_rect(
                    seed,
                    version,
                    coord,
                    Point::new(-256, -256),
                    Point::new(256, 256),
                    forest,
                    |_| false,
                )
            );
            for tree in cd.canopy {
                assert!(all.insert(tree.at));
                assert_eq!(tree.at.chunk(), coord);
                assert!(tree.at.x > -15 && (tree.at.y - 2).abs() > 2);
                assert_eq!(forest(tree.at).unwrap().feature, None);
                species.insert(tree.kind);
                ages.insert(tree.maturity);
            }
        }
        let restored: BTreeSet<_> = coords
            .iter()
            .rev()
            .flat_map(|&coord| generate(coord).canopy)
            .map(|t| t.at)
            .collect();
        assert_eq!(restored, all);
        for &p in &all {
            for dx in -2..=2 {
                for dy in -2..=2 {
                    if dx != 0 || dy != 0 {
                        assert!(!all.contains(&Point::new(p.x + dx, p.y + dy)));
                    }
                }
            }
        }
        assert_eq!(species.len(), 2);
        assert!(ages.len() > 80);
        eprintln!(
            "seed={seed}, area=1.44 ha incl field/road, clear-verge stems={}",
            all.len()
        );
    }
}
