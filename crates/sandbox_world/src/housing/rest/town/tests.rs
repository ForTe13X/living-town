use super::*;
use crate::{Sandbox, WorldSource};
use std::collections::BTreeSet;

#[test]
fn alternate_contacts_leave_every_room_connected_when_all_places_are_taken() {
    for seed in [42, 99173, 573114] {
        let w = Sandbox::new_region_version(seed, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
            .expect("town");
        let WorldSource::Region(r) = w.worldgen() else {
            unreachable!()
        };
        let mut checked = 0;
        let mut count = 0;
        let mut roles = BTreeSet::new();
        let mut levels = BTreeSet::new();
        for town in r.non_grid_towns() {
            for b in &town.buildings {
                let Some(fx) = r.shared_town_interior(b.id) else {
                    continue;
                };
                if fx.beds.is_empty() {
                    continue;
                }
                let sides = town_bed_sides(&fx);
                let mut distinct = BTreeSet::new();
                for (&at, &side) in &sides {
                    assert!(private_floor(&fx, at.level));
                    assert!(
                        fx.beds
                            .iter()
                            .any(|a| a.level == at.level && a.point == at.point)
                    );
                    assert!(fx.allows_step(at.level, side, at.point));
                    assert!(distinct.insert((at.level, side)));
                    let f = fx.floor(at.level).expect("floor");
                    assert!(f.fitting_at(side).is_none());
                    assert!(
                        f.openings
                            .iter()
                            .all(|o| o.inside != side && o.outside != side)
                    );
                    assert!(!crate::cardinal_neighbors(fx.landing(at.level), side));
                    levels.insert(at.level);
                    roles.insert(b.role() as u8);
                    count += 1;
                }
                for level in 0..fx.storey_count as i8 {
                    if private_floor(&fx, level) {
                        let floor = HomeFloor::town(b, &fx, level);
                        let mut all = floor.rest.to_vec();
                        all.extend(floor.extensions.iter().map(|&(_, end)| end));
                        crate::ai::positions::check_routes(&fx, level, &all);
                        for (_, side) in distinct.iter().filter(|(l, _)| *l == level) {
                            assert!(floor.rest.contains(side));
                        }
                        checked += 1;
                    }
                }
                if checked >= 160 && roles.len() >= 3 && levels.contains(&0) && levels.len() >= 3 {
                    break;
                }
            }
            if checked >= 160 && roles.len() >= 3 && levels.contains(&0) && levels.len() >= 3 {
                break;
            }
        }
        eprintln!(
            "seed {seed}, {count} alternate approaches in {checked} private floors, {} roles, levels {levels:?}",
            roles.len()
        );
        assert!(count > 0 && roles.len() >= 3 && levels.contains(&0) && levels.len() >= 3);
    }
}
