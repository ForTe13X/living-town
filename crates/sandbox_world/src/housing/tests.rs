use super::*;
use crate::WorldSource;

fn check_unit(
    lot: &DwellingLot,
    pantries: &mut FxHashSet<Point>,
    beds: &mut FxHashSet<StoreyPosition>,
) {
    assert!(
        pantries.insert(lot.home.point),
        "pantry collision at {:?}",
        lot.home
    );
    assert_eq!(lot.home, lot.slots[0]);
    assert_eq!(lot.slots.len(), HOUSEHOLD_CAPACITY);
    assert_eq!(
        (0..HOUSEHOLD_CAPACITY)
            .filter_map(|i| lot.floor.rest_for(i))
            .collect::<FxHashSet<_>>()
            .len(),
        HOUSEHOLD_CAPACITY
    );
    for (i, &p) in lot.floor.rest.iter().enumerate() {
        assert!(
            lot.floor
                .contains(lot.floor.rest_for(i).expect("fitted rest position"))
        );
        assert!(!lot.floor.rest[..i].contains(&p));
        assert_ne!(p, lot.building);
    }
    for &slot in &lot.slots {
        assert_ne!(slot.point, lot.building);
        assert!(lot.floor.contains(slot));
        assert!(!lot.floor.passages.contains(&slot.point));
        assert_eq!(slot.level, lot.home.level);
        assert!(beds.insert(slot));
    }
}

#[test]
fn active_block_survey_uses_distinct_flats_and_never_houses_neighbors_in_one_unit() {
    for (seed, version) in [
        (42, worldgen::regional::REGION_GENERATOR_VERSION),
        (573114, 300),
    ] {
        let world = Sandbox::new_region_version(seed, version).expect("grid town");
        let WorldSource::Region(r) = world.worldgen() else {
            unreachable!()
        };
        let mut stock = HousingStock::default();
        let mut pantries = FxHashSet::default();
        let mut beds = FxHashSet::default();
        let mut tall = 0;
        let mut neighbors = 0;
        let mut doors = FxHashSet::default();
        r.visit_neighborhood_buildings(world.player(), None, |district, plan| {
            assert!(doors.insert(plan.id));
            let previous = stock.units.len();
            stock.survey_grid(&world, district, plan);
            let mut floors = FxHashSet::default();
            for unit in &stock.units[previous..] {
                check_unit(unit, &mut pantries, &mut beds);
                tall += usize::from(unit.home.level >= 3);
                neighbors += usize::from(!floors.insert(unit.home.level));
                if !plan.dwellings.is_empty() {
                    let matches = plan
                        .dwellings
                        .iter()
                        .filter(|d| {
                            d.entrance.level == unit.home.level
                                && unit
                                    .slots
                                    .iter()
                                    .all(|s| d.cells.binary_search(&s.point).is_ok())
                        })
                        .count();
                    assert_eq!(matches, 1);
                }
                for at in unit
                    .slots
                    .iter()
                    .copied()
                    .chain((0..unit.floor.rest.len()).filter_map(|i| unit.floor.rest_for(i)))
                {
                    if at.level == 0 {
                        assert!(world.is_walkable(at.point));
                        assert_eq!(world.effective_building_id_at(at.point), Some(plan.id));
                    } else {
                        let storeys = plan.resolved_storeys.as_deref().expect("upper home");
                        assert!(world.storey_is_walkable(storeys, at));
                    }
                }
            }
            stock.units.len() < 400
        });
        check_sleeping_capacity(&stock);
        eprintln!(
            "grid v{version} {seed} homes={} upstairs={tall} neighboring units={neighbors}",
            stock.units.len()
        );
        assert!(stock.units.len() >= 400 && tall > 0 && neighbors > 0);
    }
}

#[test]
fn mixed_use_upper_homes_and_private_houses_keep_their_own_positions() {
    for seed in [42, 99173] {
        let world = Sandbox::new_region_version(seed, 400).expect("town");
        let WorldSource::Region(r) = world.worldgen() else {
            unreachable!()
        };
        let town = r
            .non_grid_towns()
            .iter()
            .max_by_key(|t| t.buildings.len())
            .expect("town");
        let mut stock = HousingStock::default();
        let mut pantries = FxHashSet::default();
        let mut beds = FxHashSet::default();
        let (mut mixed, mut apartments, mut houses) = (0, 0, 0);
        for b in &town.buildings {
            if mixed >= 8 && apartments >= 8 && houses >= 8 {
                break;
            }
            let Some(fx) = r.shared_town_interior(b.id) else {
                continue;
            };
            let prior = stock.units.len();
            stock.survey_town(town.center, &fx);
            for unit in &stock.units[prior..] {
                check_unit(unit, &mut pantries, &mut beds);
                assert!(fx.beds.iter().any(|bed| bed.level == unit.home.level));
                assert!(unit.slots.iter().all(|s| fx.walkable(s.level, s.point)));
                let floor = fx.floor(unit.home.level).expect("dwelling");
                for &p in unit.floor.rest.iter() {
                    assert!(fx.walkable(unit.home.level, p));
                    assert!(
                        !floor
                            .openings
                            .iter()
                            .any(|o| o.inside == p || o.outside == p)
                    );
                }
                match b.role() {
                    NonGridBuildingRole::ResidentialHouse => {
                        assert_eq!(stock.units.len(), prior + 1);
                        houses += 1;
                    }
                    NonGridBuildingRole::ApartmentBlock => apartments += 1,
                    _ => {
                        assert_eq!(
                            b.role().use_on_floor(unit.home.level),
                            NonGridBuildingRole::ApartmentBlock
                        );
                        assert!(unit.home.level > 0);
                        mixed += 1;
                    }
                }
            }
        }
        check_sleeping_capacity(&stock);
        eprintln!("town v400 {seed} houses={houses} apartments={apartments} mixed={mixed}");
        assert!(houses >= 8 && apartments >= 8 && mixed >= 8);
    }
}

fn check_sleeping_capacity(stock: &HousingStock) {
    let mut counts = [0usize; HOUSEHOLD_CAPACITY + 1];
    for unit in &stock.units {
        counts[unit.floor.rest.len()] += 1;
    }
    eprintln!("homes by number of free sleeping places {counts:?}");
    assert!(counts[HOUSEHOLD_CAPACITY] > 0);
}
