use super::*;
use crate::ai::affordances::AffordanceRegistry;
use worldgen::regional::RegionalWorld;

#[test]
fn travellers_do_not_own_the_fixture_or_crowd_out_another_storey() {
    let mut registry = AffordanceRegistry::default();
    let site = Point::new(-7, 19);
    let at = |level| StoreyPosition { point: site, level };
    let mut traffic = FixtureTraffic::default();
    let visitor = AgentId(7);
    for (kind, level, capacity) in [
        (AffordanceKind::Toilet, 0, 1),
        (AffordanceKind::CafeTable, 1, 2),
        (AffordanceKind::RetailShelf, -1, 4),
    ] {
        let service = registry.register(kind, at(level), site, false, false, 100, capacity);
        let ad = registry.get(service).expect("registered fitting");
        for slot in 0..capacity {
            let person = AgentId(u32::from(slot) + 1);
            assert!(traffic.can_approach(ad, person, 1));
            traffic.announce(ad, person, at(0));
            traffic.announce(ad, person, at(0));
        }
        assert!(!traffic.can_approach(ad, visitor, 1));
        assert!(ad.is_available());
        assert!(registry.claim_affordance_at(visitor, service, 1, 3));
        let ad = registry.get(service).expect("registered fitting");
        assert!(traffic.can_approach(ad, visitor, 2));
        assert!(traffic.can_approach(ad, AgentId(1), 2));
        let empty = FixtureTraffic::default();
        assert_eq!(empty.can_approach(ad, AgentId(8), 2), capacity > 1);
        assert!(empty.can_approach(ad, AgentId(8), 3));
        assert_eq!(ad.users_at(3), 0);
    }
    // The nearest arrivals on an old overbooked route have priority.
    for reverse in [true, false] {
        let mut inherited = FixtureTraffic::default();
        let ad = registry
            .at_position(at(0))
            .next()
            .expect("ground-floor toilet");
        let mut line = [(1, 3), (2, 1), (3, 1), (4, 2)];
        if reverse {
            line.reverse();
        }
        for (who, level) in line {
            inherited.announce(ad, AgentId(who), at(level));
        }
        for who in 1..=4 {
            assert_eq!(inherited.can_approach(ad, AgentId(who), 6), who == 2);
        }
    }
}

#[test]
fn a_short_stop_can_finish_before_a_commuter_arrives_at_the_same_control() {
    use AffordanceKind::{Shower, Toilet, Vanity};
    let mut registry = AffordanceRegistry::default();
    let local = AgentId(7);
    let remote = AgentId(4);
    let other = AgentId(3);
    let site = Point::new(-9, 11);
    for (level, kind) in [(-1, Vanity), (0, Toilet), (5, Shower)] {
        let at = |x| StoreyPosition {
            point: Point::new(site.x + x, site.y),
            level,
        };
        let key = registry.register(kind, at(0), site, false, true, 100, 1);
        let ad = registry.get(key).expect("registered service");
        let quick = Arrival::new(local, at(2), at(0), wash_task(kind));
        let until = quick.clear as i32;
        for lead in [until - 1, until, until + 1] {
            let mut traffic = FixtureTraffic::default();
            traffic.announce(ad, remote, at(lead));
            assert_eq!(traffic.can_visit(ad, local, 1, at(2)), lead > until);
            assert!(!traffic.can_visit(ad, local, 1, at(lead)));
            for reverse in [false, true] {
                let mut traffic = FixtureTraffic::default();
                if reverse {
                    traffic.join(place(ad), quick);
                }
                traffic.announce(ad, remote, at(lead));
                traffic.join(place(ad), quick);
                assert!(traffic.can_approach(ad, local, 1));
                assert_eq!(traffic.can_approach(ad, remote, 1), lead > until);
                assert!(!traffic.can_visit(ad, other, 1, at(2)));
                assert_eq!(traffic.incoming[&place(ad)].len(), 2);
            }
        }
        let mut traffic = FixtureTraffic::default();
        traffic.announce(ad, remote, at(30));
        assert!(traffic.can_visit(ad, local, 1, at(2)));
        assert!(registry.claim_affordance_at(other, key, 1, 5));
        let ad = registry.get(key).expect("registered service");
        assert!(!traffic.can_visit(ad, local, 2, at(2)));
        assert!(traffic.can_visit(ad, local, 5, at(2)));
        // Refresh after a long step. Do not advertise a window twice.
        traffic.announce(ad, remote, at(1));
        assert!(!traffic.can_visit(ad, local, 5, at(2)));
        assert_eq!(traffic.incoming[&place(ad)].len(), 1);
    }
}

#[test]
fn residents_spread_across_real_public_fixtures_and_keep_private_baths_private() {
    let mut roles = std::collections::BTreeSet::new();
    let (mut raised, mut private, mut basins) = (0, 0, 0);
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, 400).expect("region");
        let start = region.non_grid_start_point();
        let mut w = Sandbox::from_region_at(region, start).expect("arrival");
        w.populate_regional_living_world(96);
        let ads: Vec<_> = w
            .routines
            .venues
            .public_restrooms
            .iter()
            .flat_map(|&site| w.ai_affordances().affordances_in_building(site))
            .filter(|a| matches!(a.kind, AffordanceKind::Toilet | AffordanceKind::Vanity))
            .cloned()
            .collect();
        let mut ground = None;
        for ad in &ads {
            let Some((_, fx)) = w.resolve_non_grid_at(ad.building) else {
                continue;
            };
            let usage = fx.role.use_on_floor(ad.at.level);
            if matches!(
                usage,
                NonGridBuildingRole::ResidentialHouse | NonGridBuildingRole::ApartmentBlock
            ) {
                assert!(!w.public_washroom(ad), "{seed} {ad:?}");
                private += 1;
            } else if w.public_washroom(ad) {
                if ad.at.level > 0 {
                    raised += 1;
                }
                if ad.kind == AffordanceKind::Vanity {
                    basins += 1;
                }
                if ad.kind == AffordanceKind::Toilet && ad.at.level == 0 {
                    ground.get_or_insert(ad.at);
                }
                roles.insert(usage as u8);
            }
        }
        let start = ground.expect("ground floor public washroom");
        let mut trips = 0;
        let mut home = 0;
        let mut traffic = FixtureTraffic::default();
        let mut participants: Vec<_> = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(|m| m.agent))
            .collect();
        participants.sort_unstable_by_key(|id| id.0);
        let resident = participants[0];
        for id in participants {
            let c = w.ensure_circadian_circuit(id);
            // Compare the journey choices for a pulse leaving the same event.
            let goal = w
                .find_washroom(id, start, &c, AffordanceKind::Toilet, &traffic)
                .expect("working domestic or public facility");
            if w.home_wash_at(id, &c, AffordanceKind::Toilet, goal) {
                home += 1;
                continue;
            }
            let ad = w
                .washroom_at(goal, AffordanceKind::Toilet)
                .expect("an advertised public bath");
            assert!(traffic.can_approach(ad, id, w.inhabitant_tick()));
            traffic.announce(ad, id, start);
            assert!(traffic.incoming[&place(ad)].len() <= usize::from(ad.max_users));
            assert!(ad.claimed_by.is_empty());
            trips += 1;
        }
        assert!(
            trips > 1 && home > 0,
            "{seed}: {trips} public trips and {home} trips home"
        );
        let c = w.ensure_circadian_circuit(resident);
        w.routines
            .agents
            .entry(resident)
            .or_default()
            .committed_restroom = Some(c.home_toilet);
        let quiet = FixtureTraffic::default();
        assert_eq!(
            w.committed_bathroom(resident, &c, &[], &quiet),
            Some(c.home_toilet)
        );
        w.set_district_water(None, false);
        assert!(w.committed_bathroom(resident, &c, &[], &quiet).is_none());
        for kind in [AffordanceKind::Toilet, AffordanceKind::Vanity] {
            assert!(
                w.find_washroom(resident, c.home_toilet, &c, kind, &quiet)
                    .is_none()
            );
        }
        assert!(
            ads.iter()
                .filter(|a| a.requires_water)
                .all(|a| !w.public_washroom(a))
        );
        w.set_district_water(None, true);
        assert_eq!(
            w.find_washroom(resident, c.home_toilet, &c, AffordanceKind::Toilet, &quiet),
            Some(c.home_toilet)
        );
        eprintln!("{seed} public trips={trips} home={home}");
    }
    eprintln!(
        "{} families, {raised} above ground, {private} private and {basins} basins",
        roles.len()
    );
    assert!(roles.len() >= 4 && raised > 0 && private > 0 && basins > 0);
}

#[test]
fn approaches_share_a_working_square_and_stay_inside_one_lease() {
    use crate::routines::test_visit::walk;
    use AffordanceKind::{Toilet, Vanity};
    let mut shared = 0;
    let mut separate = 0;
    let mut peers = 0;
    for (seed, version) in [(42, 300), (573114, 300), (99173, 215)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("residential district");
        w.populate_regional_living_world(128);
        let families: Vec<_> = w
            .households()
            .iter()
            .filter_map(|h| {
                let a = h.members.first()?.agent;
                let b = h.members.get(1)?.agent;
                if !w.building_has_water(h.building) || w.agent_position(a).level != h.home.level {
                    return None;
                }
                let (wc, _) = w.home_service(a, Toilet)?;
                let (sink, _) = w.home_service(b, Vanity)?;
                Some((a, b, h.home, wc.standing()?, sink.standing()?))
            })
            .collect();
        let mut operated = false;
        for (a, b, home, at, hands) in families {
            let c = w.ensure_circadian_circuit(b);
            let Some(wc) = w
                .ai_affordances()
                .at_destination(at)
                .find(|a| a.kind == Toilet)
                .cloned()
            else {
                panic!("no control at {at:?}");
            };
            let mut traffic = FixtureTraffic::default();
            traffic.approach(&w, a, at, AiGoal::UseRestroom);
            assert!(!traffic.can_approach(&wc, b, w.inhabitant_tick()));
            assert!(
                w.ai_affordances()
                    .available(&wc, w.inhabitant_tick(), Some(b))
            );
            assert!(
                w.ai_affordances()
                    .at_destination(wc.at)
                    .all(|ad| ad.id != wc.id)
            );
            let sink = w
                .ai_affordances()
                .at_destination(hands)
                .find(|a| a.kind == Vanity)
                .expect("fitted basin");
            assert_eq!(
                traffic.can_approach(sink, b, w.inhabitant_tick()),
                at != hands
            );
            if at == hands {
                shared += 1;
            } else {
                separate += 1;
            }
            let destination = w.home_wash_stop(b, &c, Toilet, &traffic);
            assert!(w.resident_at_home(b, destination));
            assert_eq!(w.wash_supply(b, &c, home.point, destination), home.point);
            for other in w
                .ai_affordances()
                .affordances_in_building(c.home_building)
                .filter(|s| {
                    s.kind == Toilet
                        && s.at.level == at.level
                        && !w.resident_at_home(b, s.destination())
                })
            {
                assert!(!w.home_wash_at(b, &c, Toilet, other.destination()));
                assert_ne!(other.destination(), destination);
                peers += 1;
            }
            if !operated && at == hands {
                walk(&mut w, a, at);
                w.start_agent_atomic(a, AtomicKind::UseToilet)
                    .expect("operate");
                let (session, bound) = w.agent_fixture_binding(a).expect("operating the WC");
                assert_eq!(bound.id, wc.id);
                assert_eq!(bound.standing(), Some(at));
                assert_eq!(session.service, Toilet);
                assert!(w.fixture_users(wc.building, wc.at).eq([session]));
                assert!(w.agent_fixture_binding(b).is_none());
                assert!(w.home_service(b, Vanity).is_none_or(|(_, p)| p != at));
                let still = w.home_wash_stop(b, &c, Toilet, &FixtureTraffic::default());
                assert!(w.resident_at_home(b, still));
                // Loss of water ends the session in the same tick, even if
                // the utility is restored before the next routine slice.
                w.set_district_water(Some(wc.building), false);
                assert!(
                    !w.ai_affordances()
                        .get(wc.id)
                        .expect("installed toilet")
                        .held_at(a, w.inhabitant_tick())
                );
                let state = w.agent_routine(a).expect("resident");
                assert!(state.active_atomic.is_none() && state.claimed_affordance.is_none());
                assert!(w.agent_fixture_binding(a).is_none());
                assert!(w.fixture_users(wc.building, wc.at).next().is_none());
                w.set_district_water(Some(wc.building), true);
                assert!(w.agent_fixture_binding(a).is_none());
                w.start_agent_atomic(a, AtomicKind::UseToilet)
                    .expect("restart after repair");
                assert!(w.agent_fixture_binding(a).is_some());
                operated = true;
            }
        }
        assert!(operated, "seed {seed}");
    }
    eprintln!("queue survey shared {shared}, separate {separate}, neighbours {peers}");
    assert!(shared > 0 && separate > 0 && peers > 0);
}

#[test]
fn public_access_tracks_the_installation_through_outages_and_closures() {
    use AffordanceKind::{Toilet, Vanity};
    let mut checked = 0;
    let mut closed = 0;
    let mut families = std::collections::HashSet::new();
    for (seed, version) in [(42, 300), (99173, 215), (573114, 300)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("regional town");
        w.populate_regional_living_world(96);
        let crate::WorldSource::Region(region) = w.worldgen() else {
            unreachable!()
        };
        let directory = w.routines.venues.public_restrooms.clone();
        assert!(!directory.is_empty() && w.routines.venues.valid());
        let mut samples = Vec::new();
        for &site in &directory {
            let plan = region
                .active_buildings_in_chunk(site.chunk(), w.pinned_legacy_building())
                .into_iter()
                .find(|p| p.id == site)
                .expect("public parcel");
            assert!(!plan.residential_floor(0));
            let mut advertised = 0;
            for ad in w.ai_affordances().affordances_in_building(site) {
                if !ad.kind.washroom() || ad.at.level != 0 {
                    assert!(!w.public_washroom(ad));
                    continue;
                }
                let side = ad.standing().expect("operator square");
                assert!(w.installed_wash_fitting(ad).is_some());
                assert!(region.ground_detail_blocks_at(ad.at.point), "{seed} {ad:?}");
                assert!(!region.ground_detail_blocks_at(side.point), "{seed} {ad:?}");
                if !w.public_washroom(ad) {
                    continue;
                }
                assert!(
                    w.public_washrooms_near(ad.kind, side.point, 2)
                        .any(|a| a.id == ad.id)
                );
                if matches!(ad.kind, Toilet | Vanity) {
                    samples.push(ad.clone());
                    advertised += 1;
                }
            }
            assert!(advertised > 0, "{seed} {site:?}");
            families.insert(std::mem::discriminant(&plan.kind));
        }
        assert!(!samples.is_empty());
        let supply = samples
            .iter()
            .map(|a| w.venue_toiletry_units(a.building))
            .collect::<Vec<_>>();
        w.set_district_water(None, false);
        w.refit_public_directory();
        assert_eq!(w.routines.venues.public_restrooms, directory);
        assert!(samples.iter().all(|a| !w.public_washroom(a)));
        w.set_district_water(None, true);
        for (ad, stock) in samples.iter().zip(supply) {
            assert!(w.public_washroom(ad));
            assert_eq!(stock, w.venue_toiletry_units(ad.building));
            if let Some(venue) = w.economy.venue_demand.venues.get_mut(&ad.building) {
                venue.manual_closed = true;
                assert!(!w.public_washroom(ad));
                w.economy
                    .venue_demand
                    .venues
                    .get_mut(&ad.building)
                    .expect("same venue")
                    .manual_closed = false;
                assert!(w.public_washroom(ad));
                closed += 1;
            }
            checked += 1;
        }
        let house = w
            .households()
            .iter()
            .map(|h| h.building)
            .find(|&site| {
                w.ai_affordances()
                    .affordances_in_building(site)
                    .any(|a| a.at.level == 0 && a.kind == Vanity && a.working.is_some())
            })
            .expect("occupied ground floor");
        // A stock entry or an outdated address must never turn a
        // resident's tap into a destination for passers-by.
        w.routines.venues.public_restrooms.push(house);
        w.refit_public_directory();
        assert_eq!(w.routines.venues.public_restrooms, directory);
        assert!(
            w.ai_affordances()
                .affordances_in_building(house)
                .all(|a| !w.public_washroom(a))
        );
    }
    assert!(closed > 0 && families.len() > 1);
    eprintln!(
        "{checked} working public services in {} families, {closed} closures",
        families.len()
    );
}
