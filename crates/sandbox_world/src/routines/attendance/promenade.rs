//! Walk from a public square to its enclosed washroom and back through
//! the real door. Keep the pedestrian separate from the venue workforce.
use crate::{Sandbox, WORLD_TICK, ai::affordances::AffordanceKind};
use worldgen::{
    Feature, Point,
    regional::{RegionalWorld, WorldFeatures},
};

fn walk(w: &mut Sandbox, goal: Point) {
    let id = w.active_protagonist_id();
    let path = w.local_actor_path(id, goal).expect("walkable approach");
    for next in path {
        let p = w.player();
        if !w.can_step_between(p, next)
            && w.interaction_feature_between(p, next) == Some(Feature::Door)
        {
            let _ = w.operate_door_for(id, next, true);
        }
        assert!(w.step(next.x - p.x, next.y - p.y), "{p:?} to {next:?}");
        w.advance_time(WORLD_TICK);
    }
    assert_eq!(w.player(), goal);
}

#[test]
fn a_public_square_keeps_the_promenade_and_a_working_unstaffed_washroom() {
    for (version, seed) in [(400, 99173), (300, 42), (215, 573114)] {
        let mut features = WorldFeatures::for_version(version);
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        let r = RegionalWorld::load_or_build_cached_features(seed, version, features)
            .expect("planned town");
        let plaza = r
            .third_places()
            .iter()
            .find(|p| p.kind.is_open_air())
            .expect("public square");
        let (site, start, entrance) = (plaza.plan.id, plaza.spawn_point, plaza.id);
        let (min, max) = (plaza.min, plaza.max);
        assert!(plaza.plan.standalone_washroom());
        let mut w = Sandbox::from_region_at(r, start).expect("promenade");
        w.populate_regional_living_world(96);
        let id = w.active_protagonist_id();
        assert_eq!(w.player(), start);
        assert_eq!(w.effective_building_id_at(site), Some(site));
        assert_eq!(w.effective_building_id_at(entrance), None);
        assert_eq!(w.tile(start).terrain, worldgen::Terrain::Pavement);
        // Route edges through the fountain, parapets or raw hillside
        // may disagree with what the player can actually traverse.
        for x in min.x..max.x {
            for y in min.y..max.y {
                let a = Point::new(x, y);
                if !w.is_walkable(a) {
                    continue;
                }
                for b in [Point::new(x + 1, y), Point::new(x, y + 1)] {
                    if b.x < max.x && b.y < max.y && w.is_walkable(b) {
                        assert_eq!(
                            w.can_step_between(a, b),
                            w.actor_step_cost(id, a, b, b).is_some(),
                            "{seed} {a:?} to {b:?}"
                        );
                    }
                }
            }
        }
        let (paper, soap) = w.venue_toiletry_units(site);
        assert!(paper > 0 && soap > 0);
        for (kind, expected) in [
            (AffordanceKind::Toilet, (paper - 1, soap)),
            (AffordanceKind::Vanity, (paper - 1, soap - 1)),
        ] {
            let ad = w
                .ai_affordances()
                .affordances_in_building(site)
                .find(|a| a.kind == kind && w.public_washroom(a))
                .expect("public control")
                .clone();
            let side = ad.standing().expect("physical installation");
            assert_ne!(side, ad.at);
            walk(&mut w, side.point);
            assert_eq!(w.agent_position(id), side);
            assert_eq!(w.resident_count_here(), 0, "washrooms have no staff posts");
            let first = w.usable_fixture_for(id).expect("local action");
            let mut prompt = first;
            while prompt.at != ad.at || prompt.building != site {
                prompt = w.cycle_player_fixture().expect("same location");
                assert_ne!(prompt, first, "missing installed control");
            }
            let before = w.venue_toiletry_units(site);
            let result = w.start_player_fixture_action(prompt);
            assert!(result.accepted);
            let task = w.agent_fixture_use(id).expect("action in progress");
            assert_eq!((task.at, task.site), (ad.at, site));
            for _ in 0..task.total_ticks {
                assert_eq!(w.venue_toiletry_units(site), before);
                w.advance_time(WORLD_TICK);
            }
            assert!(w.agent_fixture_use(id).is_none());
            assert_eq!(w.venue_toiletry_units(site), expected);
        }
        walk(&mut w, start);
        assert_eq!(w.effective_building_id_at(w.player()), None);
        assert_eq!(w.venue_toiletry_units(site), (paper - 1, soap - 1));
    }
}
