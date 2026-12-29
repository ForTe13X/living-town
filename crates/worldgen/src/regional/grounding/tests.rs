use super::*;
use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;
use crate::regional::WorldFeatures;

#[test]
fn half_open_chunk_boundaries_survive_negative_rebasing() {
    for x in [-322464, -24, 0, 24, 293016] {
        let boundary = f64::from(x) - 0.5;
        let cc = Point::new(x, x).chunk();
        assert_eq!(contact_chunk(boundary, boundary), cc);
        assert_eq!(contact_chunk(boundary - 1e-6, boundary).x, cc.x - 1);
        assert_eq!(contact_chunk(boundary, boundary - 1e-6).y, cc.y - 1);
    }
}

#[test]
fn surveyed_decks_have_one_surface_and_meet_both_connectors() {
    for seed in [42, 573114, 99173] {
        let mut f = WorldFeatures::for_version(V3);
        f.megaprojects = true;
        let w = RegionalWorld::load_or_build_cached_features(seed, V3, f).unwrap();
        check_ground(&w);
        let mut counts = (0, 0, 0);
        for mp in w.megaprojects() {
            let Some(deck) = mp.cable_deck() else {
                continue;
            };
            counts.0 += 1;
            let mut max_error = 0_f32;
            let mut max_grade = 0_f64;
            for i in -96..=96 {
                let along = f64::from(i) * deck.half_length / 96.;
                let [x, z] = deck.world(3., along);
                let cc = contact_chunk(x, z);
                assert!(
                    w.bridge_crossings_in_chunk(cc)
                        .iter()
                        .any(|c| Some(c.span) == mp.deck_bridge_span())
                );
                assert!(
                    !w.road_decks_in_chunk(cc)
                        .iter()
                        .any(|d| Some(d.crossing.span) == mp.deck_bridge_span())
                );
                let patch = w.ground_patch(cc, None);
                let actual = patch.surface_y(x, z, 0.080);
                let beam = deck.beam_y(along);
                max_error = max_error.max((actual - beam - 0.03).abs());
                assert!(patch.bridge(x, z).unwrap().motor_margin_m > 2.);
                let [u, v] = deck.world(-7., along);
                let walk = w.cable_contact(u, v).unwrap();
                assert!(walk.promenade && walk.motor_margin_m < 0.);
                assert!((walk.height_m - actual - 0.20).abs() < 0.001);
                counts.1 += 1;
            }
            assert!(max_error < 0.001, "{seed} hover {max_error} m");
            for end in 0..2 {
                let sign = if end == 0 { -1. } else { 1. };
                let sections = approach::fit(&w, mp, deck, end);
                assert!(!sections.is_empty(), "missing bank {seed} {end}");
                let first = sections[0].a;
                let last = sections.last().unwrap().b;
                assert_eq!(first.center, deck.world(0., sign * deck.half_length));
                assert!((first.roadway_y - deck.beam_y(deck.half_length) - 0.03).abs() < 1e-4);
                for k in -6..=6 {
                    let lat = last.half_width() * f64::from(k) / 6.;
                    let [x, z] = last.at(lat);
                    let lip = last.y_at(lat) - w.terrain_y_at(x, z);
                    assert!(
                        (0.02..=0.15).contains(&lip),
                        "{seed} bank {end} road lip {lip} at {lat}"
                    );
                }
                let mut buried = 0_f32;
                for section in &sections {
                    let a = section.a;
                    let b = section.b;
                    assert!((b.distance - a.distance) > 0.);
                    max_grade = max_grade.max(
                        f64::from((a.roadway_y - b.roadway_y).abs()) / (b.distance - a.distance),
                    );
                    assert!(
                        w.cable_approaches_in_chunk(section.owner())
                            .iter()
                            .any(|s| s.a.center == a.center && s.b.center == b.center)
                    );
                    for t in [0., 0.25, 0.5, 0.75, 1.] {
                        for lat in [-3., 3.] {
                            let [u, v] = a.at(lat);
                            let [i, j] = b.at(lat);
                            let x = u + (i - u) * t;
                            let z = v + (j - v) * t;
                            let hit = w
                                .cable_contact(x, z)
                                .unwrap_or_else(|| panic!("gap {seed} {end} {section:?} {x} {z}"));
                            let y = a.y_at(lat) + (b.y_at(lat) - a.y_at(lat)) * t as f32;
                            assert!(
                                (hit.height_m - y).abs() < 0.08,
                                "{seed} contact {hit:?} expected {y}"
                            );
                            assert!(hit.motor_margin_m > 1.30);
                            let ground = w.terrain_y_at(x, z);
                            buried = buried.max(ground - hit.height_m);
                            counts.2 += 1;
                        }
                    }
                }
                eprintln!(
                    "{seed} {:?} bank {end} length {:.1} grade {max_grade:.3} terrain incursion {buried:.3} m",
                    mp.anchor, last.distance
                );
                assert!(max_grade < 0.10);
                assert!(buried < 0.001, "{seed} bank {end} buried {buried}m");
            }
        }
        eprintln!(
            "{seed} {} spans, {} deck stations and {} approach contacts",
            counts.0, counts.1, counts.2
        );
        assert!(counts.0 > 0);
    }
}

fn check_ground(w: &RegionalWorld) {
    let network = &w.ground_cache.cables;
    for p in network.footprint() {
        let raw = w.tile(p);
        let (surface, owner) = w.project_ground(p, raw, None);
        assert_eq!(owner, None, "{p:?} occupied on a fitted deck");
        assert_eq!(surface.terrain, crate::Terrain::Bridge, "{p:?} {raw:?}");
        assert_eq!(surface.elevation, raw.elevation);
        assert!(!matches!(
            surface.feature,
            Some(crate::Feature::Door | crate::Feature::Wall)
        ));
    }
    for &id in &network.displaced {
        assert!(w.is_legacy_building_suppressed(id, None));
        assert!(!w.is_legacy_building_suppressed(id, Some(id)));
        let plans = w.active_buildings_in_chunk(id.chunk(), None);
        assert!(!plans.iter().any(|b| b.id == id));
        let kept = w.active_buildings_in_chunk(id.chunk(), Some(id));
        let building = kept.iter().find(|b| b.id == id).expect("pinned building");
        for &p in &building.tiles {
            if w.building_id_at(p) != Some(id) {
                continue;
            }
            let raw = w.tile(p);
            assert_eq!(w.project_ground(p, raw, Some(id)), (raw, Some(id)));
            assert_eq!(w.project_ground(p, raw, None).1, None);
        }
    }
}

#[test]
fn connector_lots_agree_before_and_after_restoring_the_region() {
    let mut f = WorldFeatures::for_version(V3);
    f.megaprojects = true;
    let dir = std::env::temp_dir().join(format!(
        "survival-lab-connector-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let survey = || {
        let w = RegionalWorld::load_or_build_cached_with_features(42, V3, f, &dir).unwrap();
        // Check the raw parcels, too. Surface projection can conceal an
        // obsolete lot that is still available to interior generators.
        let survey: std::collections::BTreeMap<_, _> = w
            .ground_cache
            .cables
            .footprint()
            .map(|p| (p, (w.building_id_at(p), w.tile(p))))
            .collect();
        check_ground(&w);
        survey
    };
    let cold = survey();
    assert!(RegionalWorld::region_cache_path_with_features(&dir, 42, V3, f).is_file());
    let warm = survey();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!cold.is_empty());
    assert_eq!(cold.len(), warm.len());
    for (p, parcel) in cold {
        assert_eq!(Some(&parcel), warm.get(&p), "connector changed at {p:?}");
    }
}
