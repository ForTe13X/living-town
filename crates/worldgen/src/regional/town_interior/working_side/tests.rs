use super::*;
use crate::regional::RegionalWorld;
use std::collections::BTreeSet;

#[test]
fn signed_rooms_preserve_the_full_route_to_the_fitted_front() {
    let mut types = BTreeSet::new();
    let mut roles = BTreeSet::new();
    let mut turns = BTreeSet::new();
    let mut on_upper = 0;
    let mut compact = 0;
    let mut crossed = 0;
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, 400).expect("region");
        let mut total = 0;
        for b in r
            .non_grid_towns()
            .iter()
            .flat_map(|t| t.buildings.iter().step_by(193))
            .take(264)
        {
            let Some(fx) = r.shared_town_interior(b.id) else {
                continue;
            };
            for level in 0..fx.storey_count as i8 {
                let Some(floor) = fx.floor(level) else {
                    continue;
                };
                for f in &floor.fixtures {
                    let side = floor.working_side(b, f.point);
                    if !f.needs_working_side() {
                        assert!(side.is_none());
                        continue;
                    }
                    let s = side.unwrap_or_else(|| panic!("{} {level} {f:?}", b.id));
                    let start = b.interior_point_mm(f.point);
                    let enter = f.kind == NonGridFixtureKind::Shower;
                    let in_frame = |p: Local| {
                        let [x, y] = f.bounds.center();
                        rotate([p[0] - x, p[1] - y], 4 - f.quarter_turns)
                    };
                    let [across, along] = in_frame(s.approach);
                    assert!(across.abs() <= 150 && along > f.front_depth_mm() + WALK_CLEARANCE_MM);
                    assert_eq!(enter, s.approach != s.standing);
                    for (a, b) in [(start, s.approach), (s.approach, s.standing)] {
                        assert!(
                            floor
                                .plate
                                .clear_segment(a, b, OUTER_WALL_MM + WALK_CLEARANCE_MM)
                        );
                        for rect in floor.obstacles() {
                            if rect == f.bounds && enter && b == s.standing {
                                continue;
                            }
                            assert!(!rect.expanded(WALK_CLEARANCE_MM).crosses(a, b));
                        }
                    }
                    if enter {
                        assert!(f.bounds.expanded(-WALK_CLEARANCE_MM).contains(s.standing));
                        crossed += 1;
                    }
                    compact += usize::from(f.compact);
                    on_upper += usize::from(level > 0);
                    turns.insert(f.quarter_turns);
                    roles.insert(fx.role);
                    types.insert(f.kind as u8);
                    total += 1;
                }
            }
        }
        eprintln!("{seed} {total} full approaches");
        assert!(total > 500);
    }
    eprintln!(
        "{compact} compact, {on_upper} upstairs, {crossed} step-in, {} roles",
        roles.len()
    );
    assert_eq!(types.len(), 8);
    assert_eq!(turns.len(), 4);
    assert!(roles.len() >= 9 && compact > 50 && on_upper > 500 && crossed > 50);
}
