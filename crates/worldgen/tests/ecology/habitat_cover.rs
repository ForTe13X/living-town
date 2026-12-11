use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    CHUNK_SIZE, ChunkCoord, Feature, Point, Terrain, Tile,
    ecology::{
        CanopyKind, CanopyStem, CoverKind, CoverPatch, HabitatCover, HabitatGround, canopy_in_chunk,
    },
    region::{ClimateSample, MoistureRegime, RegionAtlas},
    regional::{
        COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION, DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION,
        LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
    },
};

fn ground(terrain: Terrain, elevation: u8) -> HabitatGround {
    HabitatGround {
        tile: Tile {
            terrain,
            elevation,
            feature: None,
        },
        climate: ClimateSample {
            temperature: 620,
            moisture: 390,
            regime: MoistureRegime::Dry,
        },
        water: false,
        reserved: false,
    }
}

fn river_ribbon(p: Point) -> Option<HabitatGround> {
    let mut site = ground(Terrain::Grass, 126);
    if p.x == 0 {
        site.tile.terrain = Terrain::Water;
        site.water = true;
    }
    Some(site)
}

fn bank_plant(kind: CoverKind) -> bool {
    matches!(kind, CoverKind::Rush | CoverKind::Sedge)
}

fn retained_roots(before: &HabitatCover, after: &HabitatCover) -> BTreeSet<Point> {
    let by_tile: BTreeMap<_, _> = after
        .patches
        .iter()
        .map(|patch| (patch.at, patch))
        .collect();
    assert_eq!(after.patches.len(), by_tile.len());
    for patch in &before.patches {
        assert_eq!(by_tile[&patch.at], patch);
    }
    before.patches.iter().map(|patch| patch.at).collect()
}

fn counts(cover: &HabitatCover) -> BTreeMap<CoverKind, usize> {
    let mut counts = BTreeMap::new();
    for patch in &cover.patches {
        *counts.entry(patch.kind).or_default() += 1;
    }
    counts
}

#[test]
fn roots_keep_signed_chunk_ownership_spacing_and_the_same_bank_on_either_side() {
    let coords = [
        ChunkCoord::new(-1, -1),
        ChunkCoord::new(0, -1),
        ChunkCoord::new(-1, 0),
        ChunkCoord::new(0, 0),
    ];
    let original = coords.map(|coord| HabitatCover::generate(91, coord, &[], river_ribbon));
    let mut placed = BTreeMap::new();
    for (i, coord) in coords.into_iter().enumerate().rev() {
        let repeated = HabitatCover::generate(91, coord, &[], river_ribbon);
        assert_eq!(original[i], repeated);
        assert!(
            repeated
                .patches
                .windows(2)
                .all(|w| { (w[0].at.y, w[0].at.x) < (w[1].at.y, w[1].at.x) })
        );
        let mut bank_roots = 0;
        for patch in repeated.patches {
            assert_eq!(coord, patch.at.chunk());
            assert_ne!(patch.at.x, 0);
            assert_eq!(bank_plant(patch.kind), patch.at.x.abs() <= 6);
            assert!((1..=3).contains(&patch.density));
            assert!(patch.offset_mm.iter().all(|&v| v.abs() <= 180));
            assert!(placed.insert(patch.at, patch.offset_mm).is_none());
            bank_roots += usize::from(bank_plant(patch.kind));
        }
        assert!(
            bank_roots >= 20,
            "the neighboring chunk sees the shared river"
        );
    }
    for (&at, &[dx, dy]) in &placed {
        for step in [(1, 0), (0, 1), (1, 1), (1, -1)] {
            let next = Point::new(at.x + step.0, at.y + step.1);
            if let Some(&[tx, ty]) = placed.get(&next) {
                let x = step.0 * 1000 + i32::from(tx) - i32::from(dx);
                let y = step.1 * 1000 + i32::from(ty) - i32::from(dy);
                assert!(x * x + y * y >= 640 * 640);
            }
        }
    }
    let out = HabitatCover::generate(91, ChunkCoord::new(i32::MAX, 0), &[], |_| {
        panic!("outside chunks cannot query the parent sampler")
    });
    assert!(out.patches.is_empty());
}

#[test]
fn bank_plants_do_not_cross_reserved_routes_or_a_steep_grade() {
    let field = |p: Point| {
        let mut site = ground(Terrain::Grass, 151);
        match p.x {
            0 => {
                // Sound crossing geometry can leave real water beneath the deck.
                site.tile.terrain = Terrain::Bridge;
                site.water = true;
            }
            3 => site.tile.terrain = Terrain::Road,
            6 => site.reserved = true,
            9 => site.tile.terrain = Terrain::Field,
            12 => site.tile.terrain = Terrain::Pavement,
            13 => site.tile.terrain = Terrain::Floor,
            16 => site.tile.feature = Some(Feature::Wall),
            x if x < 0 => site.tile.elevation = 156,
            _ => {}
        }
        Some(site)
    };
    let east = HabitatCover::generate(3, ChunkCoord::new(0, 0), &[], field);
    let west = HabitatCover::generate(3, ChunkCoord::new(-1, 0), &[], field);
    let east_kinds: BTreeSet<_> = east
        .patches
        .iter()
        .filter(|p| bank_plant(p.kind))
        .map(|p| p.kind)
        .collect();
    assert_eq!(
        east_kinds,
        BTreeSet::from([CoverKind::Sedge, CoverKind::Rush])
    );
    assert!(east.patches.iter().all(|p| {
        ![0, 3, 6, 9, 12, 13, 16].contains(&p.at.x)
            && bank_plant(p.kind) == (1..=2).contains(&p.at.x)
    }));
    assert!(!west.patches.is_empty());
    assert!(west.patches.iter().all(|p| !bank_plant(p.kind)));
}

#[test]
fn ordinary_pasture_woodland_and_signed_shore_fit_distinct_cover() {
    for (seed, witness, required) in [
        (
            20261117,
            Point::new(94984, 133000),
            &[CoverKind::Bunchgrass, CoverKind::Straw][..],
        ),
        (
            42,
            Point::new(51672, -229694),
            &[CoverKind::Fern, CoverKind::LeafLitter, CoverKind::Moss][..],
        ),
        (
            731,
            Point::new(-39366, 129694),
            &[CoverKind::Rush, CoverKind::Sedge][..],
        ),
    ] {
        let atlas = RegionAtlas::with_connected_lakes(seed);
        let field = |point: Point| {
            let site = atlas.sample(point)?;
            let mut parent = ground(site.terrain, site.elevation_m.min(255) as u8);
            parent.climate = atlas.climate_at(point)?;
            parent.water = site.water;
            Some(parent)
        };
        let coord = witness.chunk();
        let mut canopy = Vec::new();
        for y in -1..=1 {
            for x in -1..=1 {
                canopy.extend(canopy_in_chunk(
                    seed,
                    ChunkCoord::new(coord.x + x, coord.y + y),
                    |p| field(p).map(|g| g.tile),
                ));
            }
        }
        let cover = HabitatCover::generate(seed, coord, &canopy, field);
        let kinds: BTreeSet<_> = cover.patches.iter().map(|patch| patch.kind).collect();
        assert!(
            required.iter().all(|k| kinds.contains(k)),
            "seed {seed}: {kinds:?}"
        );
        assert!(cover.patches.iter().all(|p| {
            field(p.at).is_some_and(|g| !g.water) && canopy.iter().all(|stem| stem.at != p.at)
        }));
        if seed == 20261117 {
            let owned = (CHUNK_SIZE * CHUNK_SIZE) as usize;
            assert!((owned / 2..=3 * owned / 4).contains(&cover.patches.len()));
        }
        let archived = HabitatCover::generate_for_version(
            seed,
            coord,
            &canopy,
            COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION,
            field,
        );
        let grown = HabitatCover::generate_for_version(
            seed,
            coord,
            &canopy,
            DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION,
            field,
        );
        eprintln!(
            "seed {seed}, {coord:?}: {:?} -> {:?}",
            counts(&archived),
            counts(&grown)
        );
        let retained = retained_roots(&archived, &grown);
        let minimum_growth_percent = if seed == 20261117 { 8 } else { 10 };
        assert!(grown.patches.len() * 100 >= retained.len() * (100 + minimum_growth_percent));
        assert!(grown.patches.iter().all(|patch| {
            field(patch.at).is_some_and(|g| !g.water)
                && canopy.iter().all(|stem| stem.at != patch.at)
                && (retained.contains(&patch.at) || patch.density <= 2)
        }));
    }
}

#[test]
fn connected_lake_fringe_adds_rushes_and_sedges_on_the_dry_side() {
    let seed = 731;
    let atlas = RegionAtlas::with_connected_lakes(seed);
    let field = |point| {
        let sample = atlas.sample(point)?;
        let mut site = ground(sample.terrain, sample.elevation_m.min(255) as u8);
        site.climate = atlas.climate_at(point)?;
        site.water = sample.water;
        Some(site)
    };
    let lake = &atlas.lakes()[0];
    let mut archived_bank = [0, 0];
    let mut grown_bank = [0, 0];
    for site in atlas.shore_sites() {
        let shore_x = lake.shoreline_x(site.dry.y).unwrap();
        let west = Point::new(shore_x - 7, site.dry.y).chunk();
        let east = Point::new(shore_x, site.dry.y).chunk();
        for x in west.x..=east.x {
            let coord = ChunkCoord::new(x, west.y);
            let cover =
                |version| HabitatCover::generate_for_version(seed, coord, &[], version, field);
            let archived = cover(COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION);
            let grown = cover(DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION);
            retained_roots(&archived, &grown);
            for (snapshot, totals) in [(&archived, &mut archived_bank), (&grown, &mut grown_bank)] {
                for patch in &snapshot.patches {
                    assert!(!field(patch.at).unwrap().water);
                    match patch.kind {
                        CoverKind::Rush => totals[0] += 1,
                        CoverKind::Sedge => totals[1] += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    eprintln!("seed {seed} lake fringe, [rushes, sedges]: {archived_bank:?} -> {grown_bank:?}");
    for kind in 0..archived_bank.len() {
        assert!(archived_bank[kind] > 0);
        assert!(grown_bank[kind] * 100 >= archived_bank[kind] * 115);
    }
}

#[test]
fn new_growth_leaves_clear_margins_to_committed_ground() {
    let field = |point: Point| {
        let mut site = river_ribbon(point)?;
        match point.x {
            -1 => site.tile.terrain = Terrain::Bridge,
            4 => site.tile.terrain = Terrain::Road,
            7 => site.tile.terrain = Terrain::Pavement,
            10 => site.reserved = true,
            13 => site.tile.terrain = Terrain::Field,
            17 => site.tile.terrain = Terrain::Rock,
            21 => site.tile.feature = Some(Feature::Door),
            24 => site.tile.terrain = Terrain::Floor,
            _ => {}
        }
        Some(site)
    };
    let protected_x = [-1, 4, 7, 10, 13, 17, 21, 24];
    for coord in [
        ChunkCoord::new(-1, 0),
        ChunkCoord::new(0, 0),
        ChunkCoord::new(1, 0),
    ] {
        let cover = |version| HabitatCover::generate_for_version(91, coord, &[], version, field);
        let archived = cover(COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION);
        let grown = cover(DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION);
        let retained = retained_roots(&archived, &grown);
        assert!(grown.patches.len() > retained.len());
        for patch in &grown.patches {
            assert!(!protected_x.contains(&patch.at.x));
            assert_ne!(patch.at.x, 0);
            if !retained.contains(&patch.at) {
                assert!(protected_x.iter().all(|&x| patch.at.x.abs_diff(x) > 1));
                assert_eq!(patch.at.chunk(), coord);
                assert!(patch.offset_mm.iter().all(|v| v.abs() <= 180));
            }
        }
    }
}

#[test]
fn a_shared_canopy_changes_local_shelter_without_owning_understory_roots() {
    let coord = ChunkCoord::new(-1, 0);
    let field = |_| {
        let mut g = ground(Terrain::Forest, 105);
        g.climate = ClimateSample {
            temperature: 510,
            moisture: 660,
            regime: MoistureRegime::Damp,
        };
        Some(g)
    };
    let stem = CanopyStem {
        at: Point::new(-1, 12),
        kind: CanopyKind::Oak,
        variant: 42,
        maturity: 255,
    };
    let before = HabitatCover::generate(5, coord, &[], field);
    let sheltered = HabitatCover::generate(5, coord, &[stem], field);
    assert!(sheltered.patches.iter().all(|patch| patch.at != stem.at));
    for patch in &before.patches {
        let delta_x = patch.at.x - stem.at.x;
        let delta_y = patch.at.y - stem.at.y;
        if delta_x * delta_x + delta_y * delta_y > 25 {
            assert!(sheltered.patches.contains(patch));
        }
    }
    assert_ne!(before, sheltered);
}

#[test]
fn open_grass_fills_connected_patches_with_climate_sensitive_tones() {
    let coords = [ChunkCoord::new(-1, 0), ChunkCoord::new(0, 0)];
    let collect = |version, moisture| {
        coords
            .into_iter()
            .flat_map(|coord| {
                HabitatCover::generate_for_version(91, coord, &[], version, |point| {
                    let mut site = ground(Terrain::Grass, 126);
                    site.climate.moisture = moisture;
                    if point.y == 6 {
                        site.reserved = true;
                    }
                    Some(site)
                })
                .patches
            })
            .map(|patch| (patch.at, patch))
            .collect::<BTreeMap<_, _>>()
    };
    let version = LANDSCAPE_TURF_REGION_GENERATOR_VERSION;
    let archived = collect(version - 1, 390);
    let rough = collect(version, 390);
    let mesic = collect(version, 640);

    assert!(rough.len() * 4 >= archived.len() * 5);
    assert!(rough.len() < (CHUNK_SIZE * (CHUNK_SIZE - 1) * 2) as usize);
    assert!(rough.keys().all(|point| point.y != 6));
    for (point, root) in &archived {
        let retained = rough[point];
        assert_eq!(retained.offset_mm, root.offset_mm);
        assert_eq!(retained.density, root.density);
        assert_eq!(retained.variant, root.variant);
    }
    let green = |patches: &BTreeMap<Point, CoverPatch>| {
        patches
            .values()
            .filter(|patch| patch.kind == CoverKind::Bunchgrass)
            .count()
    };
    assert!(green(&rough) > rough.len() / 5 && green(&rough) < rough.len() * 4 / 5);
    assert!(green(&mesic) * rough.len() > green(&rough) * mesic.len());
    let mut neighbors = 0;
    let mut matching = 0;
    for (&point, patch) in &rough {
        for neighbor in [
            Point::new(point.x + 1, point.y),
            Point::new(point.x, point.y + 1),
        ] {
            if let Some(other) = rough.get(&neighbor) {
                neighbors += 1;
                matching += usize::from(patch.kind == other.kind);
            }
        }
    }
    assert!(
        matching * 3 > neighbors * 2,
        "{matching}/{neighbors} adjacent roots match"
    );
}

#[test]
fn rough_grass_profile_leaves_bank_and_sheltered_cover_exact() {
    let version = LANDSCAPE_TURF_REGION_GENERATOR_VERSION;
    let coord = ChunkCoord::new(0, 0);
    let stem = CanopyStem {
        at: Point::new(12, 12),
        kind: CanopyKind::Oak,
        variant: 42,
        maturity: 255,
    };
    let field = |point: Point| {
        let mut site = river_ribbon(point)?;
        if point.x > 18 {
            site.tile.terrain = Terrain::Forest;
        }
        Some(site)
    };
    let legacy = HabitatCover::generate(91, coord, &[stem], field);
    let upgraded = HabitatCover::generate_for_version(91, coord, &[stem], version, field);
    let protected = |cover: &HabitatCover| {
        cover
            .patches
            .iter()
            .copied()
            .filter(|patch| {
                let x = patch.at.x.abs_diff(stem.at.x);
                let y = patch.at.y.abs_diff(stem.at.y);
                patch.at.x <= 6 || patch.at.x > 18 || x * x + y * y < 25
            })
            .collect::<Vec<_>>()
    };
    assert!(!protected(&legacy).is_empty());
    assert_eq!(protected(&legacy), protected(&upgraded));
}
