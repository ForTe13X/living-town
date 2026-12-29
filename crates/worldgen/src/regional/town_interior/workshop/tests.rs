use super::*;
use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::RegionalWorld};

#[test]
fn workshop_routes_preserve_separate_working_areas_and_a_machine_on_every_floor() {
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, V3).expect("region");
        let mut workshops: Vec<_> = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.role() == NonGridBuildingRole::WorkshopIndustrial)
            .collect();
        workshops.sort_by_key(|b| (b.id ^ seed).wrapping_mul(0x9e3779b97f4a7c15));
        let (mut floors, mut machines, mut support) = (0, 0, 0);
        for b in workshops.into_iter().take(100) {
            let fx = region.shared_town_interior(b.id).expect("workshop");
            for level in 0..fx.storey_count as i8 {
                floors += 1;
                let floor = fx.floor(level).expect("storey");
                let mut used = Vec::new();
                let mut receiving = 0usize;
                let mut dispatch = 0usize;
                for f in &floor.fixtures {
                    let industrial = f.kind == NonGridFixtureKind::Workstation
                        && floor.department(fx.role, f.room) == Some(TownDepartment::Workshop);
                    let Some(use_kind) = floor.bench_use(f.point) else {
                        assert!(!industrial);
                        continue;
                    };
                    assert!(industrial && fx.walkable(level, f.point));
                    assert_ne!(f.point, fx.landing(level));
                    let dept = floor.fitting_department(fx.role, f).expect("department");
                    match use_kind {
                        BenchUse::Processing => {
                            assert_eq!(dept, TownDepartment::Workshop);
                            let start = b.interior_point_mm(f.point);
                            for side in [-315, -150, 0, 150, 315] {
                                let [x, z] = f.bounds.center();
                                let [u, v] = rotate([side, 700], f.quarter_turns);
                                let target = [x + u, z + v];
                                assert!(floor.plate.clear_segment(start, target, 420));
                                assert!(
                                    floor
                                        .obstacles()
                                        .all(|r| !r.expanded(240).crosses(start, target))
                                );
                            }
                            let sweep = approach(f, start).expanded(WALK_CLEARANCE_MM);
                            assert!(used.iter().all(|&r| !sweep.intersects(r)));
                            used.push(sweep);
                        }
                        BenchUse::Intake => {
                            assert_eq!(dept, TownDepartment::Receiving);
                            receiving += 1;
                        }
                        BenchUse::Packing => {
                            assert_eq!(dept, TownDepartment::Dispatch);
                            dispatch += 1;
                        }
                    }
                }
                assert!(!used.is_empty(), "no machine at {} floor {level}", b.id);
                assert!((dispatch..=dispatch + 1).contains(&receiving));
                machines += used.len();
                support += receiving + dispatch;
            }
        }
        assert!(floors > 100 && machines >= floors && support >= floors);
        eprintln!("{seed} {floors} floors, {machines} machines and {support} support tables");
    }
}
