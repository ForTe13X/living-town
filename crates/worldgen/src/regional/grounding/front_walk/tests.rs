use super::*;
use crate::{
    PCG_V3_REGION_GENERATOR_VERSION as V3,
    regional::{contact_chunk, streets::paving::PavingKind},
};

#[test]
fn stair_and_verge_surfaces_attach_to_the_sill_across_chunk_boundaries() {
    let mut samples = 0;
    let mut seams = 0;
    let mut turns = 0;
    let mut families = std::collections::BTreeSet::new();
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, V3).expect("regional town");
        let origin = region.non_grid_start_point();
        let mut lots = region
            .non_grid_towns()
            .iter()
            .flat_map(|town| &town.buildings)
            .filter(|b| b.use_kind != ParcelUse::PocketPark)
            .collect::<Vec<_>>();
        lots.sort_unstable_by_key(|b| {
            (
                origin.x.abs_diff(b.door_world.x) + origin.y.abs_diff(b.door_world.y),
                b.id,
            )
        });
        for b in lots.into_iter().take(640) {
            families.insert(b.role() as u8);
            let walk = region.front_walk(b, None);
            assert!(Arc::ptr_eq(&walk, &region.front_walk(b, None)));
            let at = b.approach_world;
            let (x, z) = (f64::from(at.x), f64::from(at.y));
            let floor = region.town_section(b).finish(0);
            let top = walk
                .height(x, z)
                .unwrap_or_else(|| panic!("no landing for {seed} {} {at:?}", b.id));
            assert_eq!(top, floor);
            assert!(walk.reaches(at, 0.));
            let patch = region.ground_patch(at.chunk(), None);
            assert!(
                (patch.surface_y(x, z, 0.) - floor).abs() < 0.002,
                "{seed} {at:?}"
            );
            let deck = &walk.courses()[0];
            assert_eq!(deck.finish, WalkFinish::Landing);
            let mut prior = deck.top_y[1];
            for course in walk.courses() {
                if course.finish == WalkFinish::Tread && course.direction != deck.direction {
                    turns += 1;
                }
                assert!((prior - course.top_y[0]).abs() <= 0.181);
                prior = course.top_y[1];
                for s in [-0.49999, 0., 0.49999] {
                    for d in [0.001, 0.5, 0.999] {
                        let [a, b] = course.point(s * course.width_m, d * course.run_m);
                        let coord = contact_chunk(a, b);
                        seams += usize::from(coord != at.chunk());
                        let top = course.height(a, b).expect("in bounds");
                        assert!(top > course.underside_y);
                        let contact = region.ground_patch(coord, None).surface_y(a, b, 0.);
                        assert!(
                            (contact - top).abs() < 0.002,
                            "{seed} {at:?} {contact} vs {top} {course:?}"
                        );
                        assert!(!region.rail_space_reserved([a, b], 0.));
                        assert!(
                            region
                                .street_contact(a, b, None)
                                .is_none_or(|p| p.kind == PavingKind::Sidewalk)
                        );
                        samples += 1;
                    }
                }
            }
            let bottom = walk.courses().last().expect("bottom");
            let [a, b] = bottom.point(0., bottom.run_m + 0.001);
            let last = region
                .ground_patch(contact_chunk(a, b), None)
                .surface_y(a, b, 0.);
            assert!(
                (last - prior).abs() <= 0.181,
                "{seed} {at:?} {last} vs {prior} {bottom:?}"
            );
        }
    }
    eprintln!("{samples} surface samples, {seams} across chunks, {turns} turning treads");
    assert!(families.len() >= 10 && seams >= 100 && turns >= 6);
}

#[test]
fn a_common_approach_has_one_height_and_one_owner_across_address_boundaries() {
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, V3).expect("region");
        let mut shared = 0;
        let mut checked = 0;
        let mut ids = std::collections::BTreeSet::new();
        for b in region.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let at = b.approach_world;
            let keys = region.non_grid_towns.common_entry(at);
            if keys.is_empty() || keys[0] != b.id {
                continue;
            }
            shared += 1;
            let sections = keys
                .iter()
                .map(|&id| {
                    let other = region.non_grid_towns.building_by_id(id).expect("address");
                    assert!(ids.insert(other.id));
                    assert_eq!(other.approach_world, at);
                    (other, region.town_section(&other).finish(0))
                })
                .collect::<Vec<_>>();
            let h = sections[0].1;
            assert!(sections.iter().all(|(_, height)| *height == h));
            if checked < 12 {
                let walk = region.front_walk(b, None);
                assert!(
                    sections
                        .iter()
                        .all(|(d, _)| Arc::ptr_eq(&walk, &region.front_walk(d, None)))
                );
                let count = sections.iter().filter(|(d, _)| d.id == walk.owner).count();
                assert_eq!(count, 1);
                assert_eq!(walk.height(f64::from(at.x), f64::from(at.y)), Some(h));
                checked += 1;
            }
        }
        eprintln!("{seed} has {shared} shared thresholds");
        assert_eq!(checked, 12);
    }
}
