use super::*;
use crate::{ai::utility::AiGoal, routines::test_visit::walk};
use AffordanceKind::Bed;
use std::collections::BTreeSet;

#[test]
fn staggered_arrivals_use_beds_and_leave_room_for_the_last_member() {
    let mut waited = 0;
    let mut upstairs = 0;
    let mut borrowed = 0;
    let mut ordinary = 0;
    let mut other_floors = 0;
    let mut avoided = 0;
    for (v, seed) in [(215, 42), (300, 573114), (400, 99173)] {
        let mut w = Sandbox::new_region_version(seed, v).expect("region");
        w.populate_regional_living_world(600);
        let mut sample = None;
        let mut count = 0;
        for h in w.households() {
            let lease = w.leased_home(h.building, h.home).expect("lease");
            let sites: Vec<_> = lease.rest_places().collect();
            let n = h.members.len();
            assert!(sites.len() >= n);
            let fitted = |at| {
                w.ai_affordances()
                    .at_destination(at)
                    .any(|ad| ad.kind == Bed && ad.building == h.building)
            };
            let working = |at| {
                w.ai_affordances()
                    .at_destination(at)
                    .any(|ad| ad.kind != Bed && ad.building == h.building)
            };
            let beds = sites.iter().filter(|&&p| fitted(p)).count();
            let clear = sites.iter().filter(|&&p| !working(p) || fitted(p)).count();
            // The family may retire together, in pairs or on different shifts.
            // Start the line at each possible member in both directions.
            for first in 0..n {
                for forward in [true, false] {
                    let mut traffic = FixtureTraffic::default();
                    let mut taken = BTreeSet::new();
                    for k in 0..n {
                        let m = if forward {
                            (first + k) % n
                        } else {
                            (first + n - k) % n
                        };
                        let id = h.members[m].agent;
                        let assigned = w.assigned_rest(id).expect("assigned spot");
                        assert_eq!(assigned, sites[m]);
                        let choice = w.rest_stop(id, assigned, &traffic);
                        if k >= clear {
                            assert!(choice.is_none(), "must leave other equipment accessible");
                            waited += 1;
                            continue;
                        }
                        let at = choice.expect("clear bed or sleeping space");
                        assert!(w.resident_at_home(id, at) && taken.insert(at));
                        assert_eq!(fitted(at), k < beds);
                        if !fitted(at) {
                            assert!(!working(at));
                        }
                        if k == 0 && fitted(assigned) && !working(assigned) {
                            assert_eq!(assigned, at);
                        }
                        if k == 0 && !fitted(assigned) && fitted(at) {
                            borrowed += 1;
                            if sample.is_none()
                                && beds == 1
                                && n > 1
                                && clear > 1
                                && sites[0] == at
                                && w.agent_position(id).level == at.level
                                && w.local_actor_path(id, at.point)
                                    .is_some_and(|path| !path.is_empty())
                            {
                                sample = Some((id, h.members[0].agent, at, assigned));
                            }
                        }
                        if working(assigned) && !working(at) {
                            avoided += 1;
                        }
                        if at.level > 0 {
                            upstairs += 1;
                        }
                        if at.level != assigned.level {
                            other_floors += 1;
                        }
                        // A journey does not acquire a claim. The same traveller
                        // can ask repeatedly without joining the line twice.
                        traffic.approach(&w, id, at, AiGoal::Sleep);
                        traffic.approach(&w, id, at, AiGoal::Sleep);
                        assert_eq!(w.rest_stop(id, assigned, &traffic), Some(at));
                        assert!(
                            w.ai_affordances()
                                .at_destination(at)
                                .all(|a| a.claimed_by.is_empty())
                        );
                        count += 1;
                    }
                }
            }
        }
        eprintln!("v{v} seed {seed} checked {count} arrivals");
        assert!(count > 500);
        let Some((guest, owner, stand, fallback)) = sample else {
            continue;
        };
        ordinary += 1;
        let free = FixtureTraffic::default();
        let mut arrivals = FixtureTraffic::default();
        arrivals.approach(&w, guest, stand, AiGoal::Sleep);
        assert_ne!(w.rest_stop(owner, stand, &arrivals), Some(stand));
        // Losing a path before arrival cannot strand the owner.
        assert_eq!(w.rest_stop(owner, stand, &free), Some(stand));
        walk(&mut w, guest, stand);
        w.start_agent_atomic(guest, AtomicKind::Sleep)
            .expect("borrow");
        let (use_, bed) = w.agent_fixture_binding(guest).expect("borrowed bed");
        assert_eq!(bed.destination(), stand);
        assert_eq!(use_.service, Bed);
        let home = w.household_of(owner).expect("household").home;
        let market = w.housing_market(&[]);
        assert!(market.in_use.contains(&home));
        assert_eq!(market.in_use.len(), 1, "other leases stay available");
        let late = w.rest_stop(owner, stand, &free).expect("spare place");
        assert_ne!(late, stand);
        assert!(w.resident_at_home(owner, late));
        assert_eq!(w.rest_stop(guest, fallback, &free), Some(stand));
        assert!(w.abort_agent_atomic(guest, true));
        assert_eq!(w.rest_stop(owner, stand, &free), Some(stand));
        assert!(w.agent_fixture_use(guest).is_none());
        assert!(!w.housing_market(&[]).in_use.contains(&home));
    }
    eprintln!(
        "{waited} waited, {borrowed} borrowed, {upstairs} upstairs, {other_floors} on another floor, {avoided} moved off controls, {ordinary} walks"
    );
    assert!(borrowed > 0 && upstairs > 0 && avoided > 0 && ordinary >= 2);
}

#[test]
fn a_resident_uses_a_side_contact_and_keeps_the_same_bed_through_an_upgrade() {
    use worldgen::storeys::StoreyPosition;
    let mut w = Sandbox::new_region_version(99173, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
        .expect("town");
    w.populate_regional_living_world(600);
    let (actor, at, side, key, home) = w
        .households()
        .iter()
        .find_map(|h| {
            h.members.iter().find_map(|member| {
                let id = member.agent;
                let (ad, side) = w.home_service(id, Bed)?;
                let here = w.agent_position(id);
                (ad.at != side
                    && here.level == side.level
                    && here != side
                    && w.local_actor_path(id, side.point)
                        .is_some_and(|v| v.last() == Some(&side.point)))
                .then_some((id, ad.at, side, ad.id, h.home))
            })
        })
        .expect("alternate bedside in the home");
    let steps = walk(&mut w, actor, side);
    assert!(steps > 0);
    w.start_agent_atomic(actor, AtomicKind::Sleep)
        .expect("sleep");
    let (live, bed) = w
        .agent_fixture_binding(actor)
        .expect("rest on the mattress");
    assert_eq!((live.at, bed.id, bed.standing()), (at, key, Some(side)));
    assert!(w.bed_occupied(at));
    assert!(!w.bed_occupied(side));
    // A legacy record has a claim on the same head without a working
    // point. Loading it must not retire or duplicate the reservation.
    let (next, mut list) = w.ai_affordances().snapshot_parts();
    let saved = list.iter_mut().find(|a| a.id == key).expect("record");
    saved.working = None;
    w.ai_affordances_mut().restore_parts(next, list);
    let mut old: serde_json::Value =
        serde_json::from_str(&w.to_json().expect("save")).expect("json");
    old["living_world"]["department_revision"] = serde_json::json!(11);
    let current = w.restore_matching_json(&old.to_string()).expect("upgrade");
    let packed = current.to_binary().expect("binary");
    let mut loaded = current.restore_matching_binary(&packed).expect("reload");
    for state in [&current, &loaded] {
        assert_eq!(state.household_of(actor).expect("home").home, home);
        assert_eq!(state.agent_position(actor), side);
        let (use_, bed) = state.agent_fixture_binding(actor).expect("same claim");
        assert_eq!((use_.at, bed.id, bed.destination()), (at, key, side));
        assert_eq!(
            state
                .ai_affordances()
                .at_position(at)
                .filter(|ad| ad.kind == Bed)
                .count(),
            1
        );
        assert_eq!(state.ai_affordances().at_destination(side).count(), 1);
        assert!(state.bed_occupied(at));
        let other = StoreyPosition {
            level: at.level + 1,
            ..side
        };
        assert!(!state.in_service_position(other, bed));
    }
    assert!(loaded.abort_agent_atomic(actor, true));
    assert!(!loaded.bed_occupied(at));
    assert_eq!(loaded.agent_position(actor), side);
    eprintln!("{steps} steps to {side:?} for {at:?}, claim {key}");
}
