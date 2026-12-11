use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    ChunkCoord, Point, Terrain,
    regional::{
        COMPACT_ATTACHED_REGION_GENERATOR_VERSION, RegionalWorld, STUDIO_REGION_GENERATOR_VERSION,
    },
    storeys::FloorEdgeKind,
};

#[test]
fn normal_region_streams_actual_storeys_and_preserves_every_prior_building() {
    let old = RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(42, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(new.version(), STUDIO_REGION_GENERATOR_VERSION);
    let at = Point::new(51921, -212423);
    assert!(old.studio_buildings().is_empty() && old.studio_budgets().is_empty());
    let b = new.studio_building_at(at).unwrap();
    assert_eq!(
        (b.site.entrance, b.site.units, b.site.inward),
        (at, 66, Point::new(1, 0))
    );
    assert_eq!(new.tile(b.street).terrain, Terrain::Road);
    assert_eq!(new.tile(b.sidewalk).terrain, Terrain::Pavement);
    for x in b.street.x..b.site.entrance.x {
        let p = Point::new(x, at.y);
        assert_eq!(old.tile(p), new.tile(p));
        assert!(new.tile(p).walkable() && !new.ground_detail_blocks_at(p));
    }
    let from = Point::new(at.x - 1, at.y);
    let edge = new.studio_edge_between(from, at, 0).unwrap();
    assert_eq!(edge.kind, FloorEdgeKind::Door { anchor: at });
    assert_eq!(new.studio_edge_between(at, from, 0), Some(edge));
    assert_eq!(new.tile(at).feature, None);
    assert!(new.tile(at).walkable());
    assert!(old.studio_edge_between(at, from, 0).is_none());

    let plan = b.site.plan(new.seed());
    let stack = plan.resolved_storeys.as_ref().unwrap();
    let grade = stack.floor(0).unwrap();
    let roof = stack.floors.last().unwrap();
    assert!(grade.cells.len() < 28 * 32 && roof.cells.len() < grade.cells.len());
    let (min, max) = b.site.bounds();
    let first = min.chunk();
    let last = Point::new(max.x - 1, max.y - 1).chunk();
    for cy in first.y..=last.y {
        for cx in first.x..=last.x {
            let cc = ChunkCoord::new(cx, cy);
            let old_chunk = old.chunk(cc);
            let new_chunk = new.chunk(cc);
            for x in min.x..max.x {
                for y in min.y..max.y {
                    let p = Point::new(x, y);
                    if p.chunk() != cc {
                        continue;
                    }
                    let tile = new_chunk.tile(p).unwrap();
                    assert_eq!(new.tile(p), tile);
                    assert_eq!(new.studio_building_at(p).is_some(), grade.cell(p).is_some());
                    assert_eq!(
                        new.studio_building_on(p, roof.level).is_some(),
                        roof.cell(p).is_some()
                    );
                    assert!(matches!(
                        old_chunk.tile(p).unwrap().terrain,
                        Terrain::Grass | Terrain::Field
                    ));
                    if grade.cell(p).is_some() {
                        assert_eq!(tile.terrain, Terrain::Floor);
                        assert_eq!(new.building_id_at(p), Some(at));
                    } else {
                        assert_eq!(old_chunk.tile(p), Some(tile));
                        assert_eq!(new.building_id_at(p), old.building_id_at(p));
                    }
                }
            }
            let mut plans = new.buildings_in_chunk(cc);
            let index = plans.iter().position(|p| p.id == at);
            let actual = stack
                .floors
                .iter()
                .any(|f| f.cells.iter().any(|c| c.point.chunk() == cc));
            assert_eq!(index.is_some(), actual);
            if let Some(i) = index {
                assert_eq!(plans.remove(i), plan);
            }
            assert_eq!(plans, old.buildings_in_chunk(cc));
        }
    }
    let mut addresses = BTreeSet::new();
    let mut ledger = BTreeMap::new();
    for b in new.studio_buildings() {
        assert!(addresses.insert(b.site.entrance));
        assert!(matches!(b.site.units, 52 | 66));
        let l = ledger
            .entry((b.settlement, b.neighborhood))
            .or_insert((0, 0));
        l.0 += 1;
        l.1 += usize::from(b.site.units);
    }
    for n in new.studio_budgets() {
        assert!(n.filled_buildings <= n.reserved_buildings && n.filled_units <= n.reserved_units);
        assert_eq!(
            ledger.remove(&(n.settlement, n.center)).unwrap_or_default(),
            (n.filled_buildings, n.filled_units)
        );
    }
    assert!(ledger.is_empty());
}

#[test]
fn fringe_of_atlas_can_leave_neighborhood_slots_unfunded() {
    let world = RegionalWorld::with_version(20261117, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    assert!(
        world
            .studio_budgets()
            .iter()
            .any(|b| b.filled_buildings < b.reserved_buildings)
    );
    assert!(
        world
            .studio_buildings()
            .iter()
            .all(|b| world.atlas().sample(b.street).is_some())
    );
}

#[test]
fn a_held_out_seed_reaches_both_capacities_from_unchanged_public_ground() {
    let seed = 260319;
    let old = RegionalWorld::with_version(seed, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    for units in [52, 66] {
        let b = new
            .studio_buildings()
            .iter()
            .find(|s| s.site.units == units)
            .unwrap();
        let d = b.site;
        assert_eq!(new.studio_building_on(d.entrance, 0).unwrap().site, d);
        assert_eq!(old.building_id_at(d.entrance), None);
        let mut p = b.street;
        assert_eq!(new.tile(p).terrain, Terrain::Road);
        assert_eq!(new.tile(b.sidewalk).terrain, Terrain::Pavement);
        while p != d.entrance {
            assert_eq!(new.tile(p), old.tile(p));
            assert!(new.tile(p).walkable() && !new.ground_detail_blocks_at(p));
            p = Point::new(p.x + d.inward.x, p.y + d.inward.y);
        }
        let outside = Point::new(p.x - d.inward.x, p.y - d.inward.y);
        assert_eq!(
            new.studio_edge_between(p, outside, 0).unwrap().kind,
            FloorEdgeKind::Door { anchor: p }
        );
    }
}
