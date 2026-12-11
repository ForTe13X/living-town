use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    region::{LandUse, REGION_AREA_KM2, RegionAtlas},
};

#[test]
fn lake_surface_is_continuous_bounded_and_seed_addressable() {
    let mut areas = BTreeSet::new();
    for seed in [0, 42, 731, 20261117, u64::MAX] {
        let atlas = RegionAtlas::with_lakes(seed);
        let historical_atlas = RegionAtlas::new(seed);
        assert!(historical_atlas.lakes().is_empty());
        assert!(historical_atlas.shore_sites().is_empty());
        assert_eq!(atlas.rivers(), historical_atlas.rivers());
        assert_eq!(atlas.lakes(), RegionAtlas::with_lakes(seed).lakes());
        let [lake] = atlas.lakes() else {
            panic!("expected one eastern lake");
        };
        let area_square_metres = lake.area_square_metres();
        assert!((1_200_000_000..=2_800_000_000).contains(&area_square_metres));
        let other_area_km2 = REGION_AREA_KM2 - (area_square_metres / 1_000_000) as u32;
        assert!((141_200..=142_800).contains(&other_area_km2));
        areas.insert(area_square_metres);

        let (northwest, southeast) = lake.bounds();
        let rows: Vec<_> = (northwest.y..southeast.y)
            .filter_map(|y| lake.shoreline_x(y).map(|x| Point::new(x, y)))
            .collect();
        assert!(rows.windows(2).all(|row| row[0].y + 1 == row[1].y));
        assert_eq!(
            rows.iter()
                .map(|point| (southeast.x - point.x) as u64)
                .sum::<u64>(),
            area_square_metres
        );
        for row in rows.iter().step_by(67) {
            assert!(!atlas.is_lake(Point::new(row.x - 1, row.y)));
            for water in [*row, Point::new(southeast.x - 1, row.y)] {
                assert_eq!(atlas.lake_at(water), Some(lake));
                assert!(!atlas.county_road(water));
                let tile = atlas.sample(water).unwrap();
                assert!(tile.water);
                assert_eq!(tile.terrain, Terrain::Water);
                assert_eq!(tile.land_use, LandUse::Water);
                assert_eq!(tile.elevation_m, lake.surface_elevation_m);
                assert!(tile.road.is_none());
                assert!(tile.settlement.is_none());
            }
        }
        assert!(!atlas.is_lake(Point::new(southeast.x, northwest.y)));
        assert!(!atlas.is_lake(southeast));
        assert!(!atlas.is_lake(Point::new(i32::MIN, i32::MAX)));

        let shore_sites = atlas.shore_sites();
        assert_eq!(shore_sites.len(), 3);
        for site in shore_sites {
            assert_eq!(site.lake_id, lake.id);
            assert_eq!(atlas.sample(site.dry).unwrap().terrain, Terrain::Sand);
            assert!(atlas.is_lake(site.water));
        }
    }
    assert_eq!(areas.len(), 5);
}

#[test]
fn connected_lakes_share_a_downhill_grade_with_the_whole_river_network() {
    for seed in [42, 731, 20261117, 0xb74a_be45_411f_913e, u64::MAX] {
        let atlas = RegionAtlas::with_connected_lakes(seed);
        let mut drops = 0;
        let mut switches = 0;
        for reach in atlas.rivers() {
            let dx = i64::from(reach.to.x - reach.from.x);
            let dy = i64::from(reach.to.y - reach.from.y);
            let steps = dx.abs().max(dy);
            let mut previous = None;
            for step in 0..=steps {
                let point = Point::new(
                    reach.from.x + (dx * step / steps) as i32,
                    reach.from.y + (dy * step / steps) as i32,
                );
                let at = atlas.sample(point).unwrap();
                assert!(at.water, "seed {seed}, disconnected channel at {point:?}");
                let stage = at.elevation_m;
                let lake = atlas.is_lake(point);
                if let Some((upstream, was_lake)) = previous {
                    assert!(
                        (stage..=stage + 1).contains(&upstream),
                        "seed {seed}, irregular grade {upstream}→{stage} at {point:?}"
                    );
                    if lake != was_lake {
                        assert_eq!(stage, upstream, "seed {seed}, coast at {point:?}");
                        switches += 1;
                    }
                    drops += usize::from(stage < upstream);
                }
                previous = Some((stage, lake));
            }
        }
        assert!(drops > 60, "seed {seed}, lost river grades");
        if matches!(seed, 731 | 20261117) {
            assert!(switches >= 3, "seed {seed}, missed lake transitions");
        }
    }
}

#[test]
fn connected_lake_approaches_keep_the_original_coast_and_land_use() {
    for seed in [42, 731, 20261117, 0x7e80_6815_77cb_52ef, u64::MAX] {
        let atlas = RegionAtlas::with_connected_lakes(seed);
        let archived = RegionAtlas::with_lakes(seed);
        let lake = &atlas.lakes()[0];
        let old_lake = &archived.lakes()[0];
        assert_eq!(old_lake.surface_elevation_m, 177);
        assert_eq!(atlas.settlements(), archived.settlements());
        assert_eq!(atlas.roads(), archived.roads());
        assert_eq!(atlas.rivers(), archived.rivers());
        assert_eq!(atlas.shore_sites(), archived.shore_sites());
        assert_eq!(lake.area_square_metres(), old_lake.area_square_metres());

        let (northwest, southeast) = lake.bounds();
        for y in (northwest.y..southeast.y).step_by(71) {
            let Some(x) = lake.shoreline_x(y) else {
                continue;
            };
            assert_eq!(old_lake.shoreline_x(y), Some(x));
            for point in [Point::new(x - 1, y), Point::new(x, y)] {
                let at = atlas.sample(point).unwrap();
                let old = archived.sample(point).unwrap();
                assert_eq!(at.water, old.water);
                assert_eq!(at.terrain, old.terrain);
                assert_eq!(at.land_use, old.land_use);
                assert_eq!(at.road, old.road);
                assert_eq!(
                    at.elevation_m,
                    lake.surface_elevation_m + u16::from(!at.water),
                    "seed {seed}, coast at {point:?}"
                );
            }
        }
        assert!(atlas.shore_sites().iter().all(|site| {
            let at = atlas.sample(site.dry).unwrap();
            (lake.surface_elevation_m + 1..=lake.surface_elevation_m + 4).contains(&at.elevation_m)
        }));
        for point in [
            Point::new(-80_000, -196_000),
            Point::new(-24_000, -215_000),
            Point::new(61_000, -90_000),
        ] {
            assert_eq!(atlas.sample(point), archived.sample(point));
        }
    }
}

#[test]
fn cities_and_trunks_have_dry_setbacks_while_the_network_stays_connected() {
    for seed in [42, 731, 20261117] {
        let atlas = RegionAtlas::with_lakes(seed);
        let lake = &atlas.lakes()[0];
        let (northwest, southeast) = lake.bounds();
        let summary = atlas.summary();
        assert_eq!(summary.metros, 1);
        assert_eq!(summary.regional_centers, 16);
        assert_eq!(summary.towns, 108);
        assert_eq!(summary.villages, 295);
        let centers: BTreeMap<_, _> = atlas
            .settlements()
            .iter()
            .map(|site| (site.id, site.center))
            .collect();

        for site in atlas.settlements() {
            let radius = site.radius + 300;
            let upper = (site.center.y - radius).max(northwest.y);
            let lower = (site.center.y + radius).min(southeast.y - 1);
            if site.center.x + radius >= northwest.x {
                for row in upper..=lower {
                    assert!(!atlas.is_lake(Point::new(site.center.x + radius, row)));
                }
            }
        }

        let mut neighbors = BTreeMap::<_, Vec<_>>::new();
        for link in atlas.roads() {
            assert_eq!(link.points.first(), Some(&centers[&link.from]));
            assert_eq!(link.points.last(), Some(&centers[&link.to]));
            neighbors.entry(link.from).or_default().push(link.to);
            neighbors.entry(link.to).or_default().push(link.from);
            for pair in link.points.windows(2) {
                let [from, to] = [pair[0], pair[1]];
                if from.x.max(to.x) < northwest.x - 100
                    || from.y.max(to.y) < northwest.y
                    || from.y.min(to.y) >= southeast.y
                {
                    continue;
                }
                let dx = i64::from(to.x - from.x);
                let dy = i64::from(to.y - from.y);
                let count = dx.abs().max(dy.abs()).max(1);
                for metre in 0..=count {
                    let x = from.x + (dx * metre / count) as i32;
                    let y = from.y + (dy * metre / count) as i32;
                    assert!(!atlas.is_lake(Point::new(x + 100, y)));
                }
            }
        }
        let mut reached = BTreeSet::from([atlas.settlements()[0].id]);
        let mut open = VecDeque::from([atlas.settlements()[0].id]);
        while let Some(id) = open.pop_front() {
            open.extend(neighbors[&id].iter().filter(|&&id| reached.insert(id)));
        }
        assert_eq!(reached.len(), centers.len());
    }
}
