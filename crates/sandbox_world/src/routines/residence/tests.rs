use super::*;
use crate::routines::{
    PlayerFixtureActionKind as Control,
    test_visit::{select, tick, walk},
};

#[test]
fn a_private_stair_serves_the_whole_house_across_a_reload() {
    for (version, seed) in [(300, 42), (215, 99173)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("grid town");
        w.populate_regional_living_world(3200);
        let mut homes = Vec::new();
        let mut other_floors = 0;
        for h in w.households() {
            let id = h.members[0].agent;
            let Some((ad, stand)) = w.home_service(id, AffordanceKind::Vanity) else {
                continue;
            };
            if stand.level != h.home.level {
                assert!(w.resident_at_home(id, stand));
                assert_eq!(ad.building, h.building);
                other_floors += 1;
                if w.building_has_water(h.building) && w.agent_position(id).level == 0 {
                    homes.push((id, h.home, ad.id, ad.at, stand));
                }
            }
        }
        let &(id, pantry, key, fixture, stand) =
            homes.first().expect("house with a private stair to wash");
        w.set_active_protagonist(id).expect("resident");
        let b = w.active_building_plan().expect("building");
        assert_eq!(b.kind, worldgen::BuildingKind::House);
        assert!(b.dwellings.len() <= 1);
        let first = w.agent_position(id);
        assert_eq!(pantry.level, 0);
        assert!(stand.level > 0);
        let stair = w
            .active_interior()
            .expect("levels")
            .stairs
            .iter()
            .find(|s| s.lower.level == first.level && s.upper.level == stand.level)
            .cloned()
            .expect("stairs");
        let mut steps = walk(&mut w, id, stair.lower);
        assert!(w.use_stairs_for(id, true));
        assert_eq!(w.agent_position(id), stair.upper);
        steps += walk(&mut w, id, stand);
        select(&mut w, fixture, |_, f| f.kind == Control::Vanity);
        let prompt = w.usable_fixture_for(id).expect("basin");
        assert!(w.start_fixture_action(id, prompt).accepted);
        tick(&mut w, id, 1);
        let mut w = w
            .restore_matching_binary(&w.to_binary().expect("save"))
            .expect("reload upstairs");
        assert_eq!(w.agent_position(id), stand);
        assert_eq!(w.household_of(id).expect("lease").home, pantry);
        assert!(w.resident_at_home(id, stand));
        let (session, ad) = w.agent_fixture_binding(id).expect("operating after load");
        assert_eq!(ad.id, key);
        tick(&mut w, id, usize::from(session.remaining_ticks));
        assert!(w.agent_fixture_use(id).is_none());
        steps += walk(&mut w, id, stair.upper);
        assert!(w.use_stairs_for(id, false));
        steps += walk(&mut w, id, first);
        assert_eq!(w.agent_position(id), first);
        eprintln!(
            "v{version} seed {seed}: {other_floors} households use an upstairs basin, walked {steps} steps and both stair transitions"
        );
    }
}

#[test]
fn repeated_floors_and_adjacent_flats_do_not_extend_a_lease() {
    for (version, seed) in [(300, 573114), (400, 42)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("town");
        w.populate_regional_living_world(384);
        let mut neighbors = 0;
        let mut floors = 0;
        for h in w.households() {
            let id = h.members[0].agent;
            for other in w
                .households()
                .iter()
                .filter(|n| h.id != n.id && h.building == n.building)
            {
                if h.home.level == other.home.level {
                    neighbors += 1;
                } else {
                    floors += 1;
                }
                assert!(!w.resident_at_home(id, other.home));
                for kind in [
                    AffordanceKind::Bed,
                    AffordanceKind::Toilet,
                    AffordanceKind::Vanity,
                    AffordanceKind::Fridge,
                ] {
                    if let Some((ad, at)) = w.home_service(other.members[0].agent, kind) {
                        assert!(!w.resident_at_home(id, at));
                        assert!(w.home_side(id, ad).is_none(), "{seed} {kind:?} {ad:?}");
                    }
                }
            }
        }
        eprintln!(
            "v{version} {seed} unrelated units {neighbors} same floor, {floors} other floors"
        );
        assert!(floors > 0);
        if version == 300 {
            assert!(neighbors > 0);
        }
    }
}

#[test]
fn residents_find_their_assigned_bed_and_share_only_unclaimed_alternatives() {
    use worldgen::NonGridBuildingRole as Role;
    let mut private_above_shops = 0;
    for (version, seed) in [(400, 573114), (400, 42), (300, 99173), (215, 42)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("town");
        w.populate_regional_living_world(480);
        let kind = AffordanceKind::Bed;
        let mut checked = 0;
        let mut alternatives = 0;
        let members: Vec<_> = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(move |m| (h.building, m.agent)))
            .collect();
        for &(building, id) in &members {
            let assigned = w.ensure_circadian_circuit(id).home_bed;
            if !w
                .home_services(id, kind)
                .any(|a| a.destination() == assigned)
            {
                continue;
            }
            let (bed, stand) = w.home_service(id, kind).expect("residential bed");
            assert_eq!(stand, assigned, "v{version} {seed} {id:?}");
            checked += 1;
            let key = bed.id;
            let stranger = members
                .iter()
                .find(|m| m.0 != building)
                .expect("another household")
                .1;
            if let Some((_, fx)) = w.resolve_non_grid_at(building)
                && fx.role != Role::ApartmentBlock
                && fx.role.use_on_floor(stand.level) == Role::ApartmentBlock
            {
                assert!(w.can_use_town_bed(id, &fx, bed.at));
                assert!(!w.can_use_town_bed(stranger, &fx, bed.at));
                private_above_shops += 1;
            }
            let now = w.inhabitant_tick();
            let registry = &mut w.ai_state.affordances;
            assert!(registry.claim_affordance_at(stranger, key, now, now + 4));
            if let Some((other, side)) = w.home_service(id, kind) {
                assert_ne!(other.id, key);
                assert_ne!(side, stand);
                assert!(w.resident_at_home(id, side));
                alternatives += 1;
            }
            assert_eq!(
                w.procedure_service(id, kind, now + 4)
                    .expect("expired hold")
                    .id,
                key
            );
            w.ai_state.affordances.release_affordance(stranger, key);
            assert_eq!(w.home_service(id, kind).expect("released bed").0.id, key);
        }
        assert!(checked > 0);
        if version == 400 {
            assert!(alternatives > 0);
        }
        eprintln!("v{version} {seed} beds {checked}, alternatives {alternatives}");
    }
    assert!(private_above_shops > 0);
}
