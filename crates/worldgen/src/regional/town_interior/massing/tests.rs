use super::*;
use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::RegionalWorld};
use std::collections::BTreeMap;

fn audit(plate: FloorPlate) {
    let outer: i64 = plate.slabs().map(|r| r.area_mm2()).sum();
    let inner = plate.main.expanded(-OUTER_WALL_MM).area_mm2()
        + plate
            .inner_wings()
            .into_iter()
            .flatten()
            .map(|r| r.area_mm2())
            .sum::<i64>();
    assert_eq!(
        outer + plate.court().map_or(0, |r| r.area_mm2()),
        plate.bounds().area_mm2()
    );
    let walls = plate.walls();
    assert_eq!(
        walls.iter().map(|r| r.bounds.area_mm2()).sum::<i64>(),
        outer - inner
    );
    let mut endpoints = BTreeMap::new();
    let mut signed_area = [0i64; 2];
    for run in &walls {
        let range = run.facade_span(plate);
        assert!(range.hi > range.lo);
        let axis = run.axis();
        let sign = if run.side.is_multiple_of(2) { 1 } else { -1 };
        signed_area[axis] += sign * i64::from(range.hi - range.lo) * i64::from(run.face());
        for x in [range.lo, range.hi] {
            let mut corner = [x, x];
            corner[axis] = run.face();
            *endpoints.entry(corner).or_insert(0) += 1;
        }
    }
    assert!(endpoints.values().all(|&n| n == 2));
    assert_eq!(signed_area, [outer; 2]);
    for (i, w) in walls.iter().enumerate() {
        let r = w.bounds;
        assert!(r.area_mm2() > 0 && plate.encloses(r, 0));
        assert_eq!(r.size()[w.axis()], OUTER_WALL_MM);
        assert!(!walls[..i].iter().any(|a| r.intersects(a.bounds)));
        assert!(!plate.main.expanded(-OUTER_WALL_MM).intersects(r));
        assert!(
            plate
                .inner_wings()
                .into_iter()
                .flatten()
                .all(|a| !a.intersects(r))
        );
        let mut outside = r.center();
        let sign = if w.side.is_multiple_of(2) { 1 } else { -1 };
        outside[w.axis()] = w.face() + sign;
        assert!(!plate.covers(outside, 0));
        outside[w.axis()] -= sign * (OUTER_WALL_MM + 2);
        assert!(plate.covers(outside, 0));
    }
}

#[test]
fn every_setback_is_supported_and_each_return_closes_exactly_once() {
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut groups = BTreeMap::<_, usize>::new();
        let (mut count, mut courts, mut towers, mut bands) = (0, 0, 0, 0);
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let plan = b.structure();
            let key = (
                b.typology as u8,
                b.front_side,
                plan.bands().len(),
                plan.ground().wings.map(|v| v.is_some()),
            );
            let size = groups.entry(key).or_default();
            *size += 1;
            if *size > 80 {
                continue;
            }
            count += 1;
            let mut n = 0;
            let mut last = plan.ground();
            for &band in plan.bands() {
                bands += 1;
                assert_eq!(band.start, n);
                assert!(band.end > n);
                n = band.end;
                let f = band.plate;
                for slab in f.slabs() {
                    assert!(last.encloses(slab, 0));
                }
                assert!(f.main.encloses(plan.spine()));
                audit(f);
                last = f;
            }
            assert_eq!(n, b.storeys.max(1));
            assert!(plan.level(n).is_none());
            assert_eq!(plan.level(0), Some(plan.ground()));
            if let Some(court) = plan.ground().court() {
                courts += 1;
                assert!(
                    !court
                        .expanded(420)
                        .contains(b.interior_point_mm(b.door_world))
                );
            }
            towers += usize::from(plan.tower);
        }
        assert!(count > 1000 && bands > count && courts > 300 && towers > 40);
        eprintln!(
            "{seed} {count} buildings, {bands} bands, {courts} courts, {towers} stepped towers"
        );
    }
}
