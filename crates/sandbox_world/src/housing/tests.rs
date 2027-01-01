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
    assert!(lot.lease.contains(lot.home));
    assert_eq!(
        lot.slots[0] != lot.home,
        lot.lease.entry().floor_pots.contains(&lot.home.point)
    );
    assert_eq!(lot.slots.len(), HOUSEHOLD_CAPACITY);
    assert_eq!(
        (0..HOUSEHOLD_CAPACITY)
            .filter_map(|i| lot.lease.rest_for(i))
            .collect::<FxHashSet<_>>()
            .len(),
        HOUSEHOLD_CAPACITY
    );
    for (i, &p) in lot.lease.entry().rest.iter().enumerate() {
        assert!(lot.lease.entry().contains(StoreyPosition {
            point: p,
            level: lot.home.level
        }));
        assert!(!lot.lease.entry().rest[..i].contains(&p));
        assert_ne!(p, lot.building);
    }
    for &slot in &lot.slots {
        assert_ne!(slot.point, lot.building);
        assert!(lot.lease.contains(slot));
        assert!(!lot.lease.entry().passages.contains(&slot.point));
        assert_eq!(slot.level, lot.home.level);
        assert!(beds.insert(slot));
    }
}

#[test]
fn active_block_survey_uses_distinct_flats_and_never_houses_neighbors_in_one_unit() {
    use worldgen::furnishing::houseplants::{PlantMount, houseplants};
    for (seed, version) in [
        (42, worldgen::regional::REGION_GENERATOR_VERSION),
        (573114, 300),
    ] {
        let mut world = Sandbox::new_region_version(seed, version).expect("grid town");
        let WorldSource::Region(r) = world.worldgen() else {
            unreachable!()
        };
        let mut stock = HousingStock::default();
        let mut pantries = FxHashSet::default();
        let mut beds = FxHashSet::default();
        let mut tall = 0;
        let mut neighbors = 0;
        let mut doors = FxHashSet::default();
        let mut conflict = None;
        r.visit_neighborhood_buildings(world.player(), None, |district, plan| {
            assert!(doors.insert(plan.id));
            let previous = stock.units.len();
            stock.survey_grid(&world, district, plan);
            let mut planted = rustc_hash::FxHashMap::default();
            if stock.units.len() > previous {
                let storeys = plan_building(plan);
                for floor in &storeys.floors {
                    for pot in houseplants(seed, version, plan, floor) {
                        if pot.mount == PlantMount::Floor {
                            planted.insert(
                                StoreyPosition {
                                    point: pot.anchor,
                                    level: floor.level,
                                },
                                pot.approach,
                            );
                        }
                    }
                }
            }
            let mut floors = FxHashSet::default();
            for unit in &stock.units[previous..] {
                check_unit(unit, &mut pantries, &mut beds);
                if let Some(&approach) = planted.get(&unit.home) {
                    conflict.get_or_insert_with(|| (unit.clone(), approach));
                }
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
                    .chain((0..unit.lease.capacity()).filter_map(|i| unit.lease.rest_for(i)))
                {
                    assert!(!planted.contains_key(&at), "stopping on a pot at {at:?}");
                    if let Some(foot) = unit.lease.extension(at) {
                        assert!(!planted.contains_key(&foot));
                    }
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
        let (unit, approach) = conflict.expect("a floor pot at an existing address");
        check_floor_edit(&mut world, &unit, approach);
    }
}

// Exercise both caches. The first standing place in a vacant flat becomes usable
// when the pot is picked up and moves out of the way again on return.
fn check_floor_edit(world: &mut Sandbox, unit: &DwellingLot, approach: Point) {
    let home = unit.home;
    let building = unit.building;
    let slots = |world: &mut Sandbox| {
        let lease = world.home_lease(building, home);
        let lot = world
            .units_at(building)
            .iter()
            .find(|u| u.home == home)
            .unwrap();
        assert_eq!(lease.entry().floor_pots, lot.lease.entry().floor_pots);
        lot.slots.clone()
    };
    assert_eq!(slots(world), unit.slots);
    assert!(world.teleport_to_storey(StoreyPosition {
        point: approach,
        ..home
    }));
    assert!(world.lift_plant(home));
    let clear = slots(world);
    assert_eq!(clear[0], home);
    assert_eq!(clear[1..], unit.slots[1..]);
    assert!(world.place_plant(home));
    assert_eq!(slots(world), unit.slots);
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
            stock.survey_town(town.center, b, &fx);
            for unit in &stock.units[prior..] {
                check_unit(unit, &mut pantries, &mut beds);
                assert!(fx.beds.iter().any(|bed| bed.level == unit.home.level));
                assert!(unit.slots.iter().all(|s| fx.walkable(s.level, s.point)));
                let floor = fx.floor(unit.home.level).expect("dwelling");
                for &p in unit.lease.entry().rest.iter() {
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
        counts[unit.lease.capacity()] += 1;
    }
    eprintln!("homes by number of free sleeping places {counts:?}");
    assert!(counts[HOUSEHOLD_CAPACITY] > 0);
}

#[test]
fn expedition_housing_grows_by_real_outposts_and_keeps_existing_leases() {
    for seed in [42, 731, 573114, 99173, 13] {
        let mut world = Sandbox::new(seed);
        for goal in [120, 256] {
            let incumbent = world.households().to_vec();
            world.populate_regional_living_world(goal);
            assert!((goal..=goal + 1).contains(&world.total_saved_agent_count()));
            assert_eq!(&world.households()[..incumbent.len()], incumbent);
            let mut homes = FxHashSet::default();
            let mut slots = FxHashSet::default();
            let mut sleeping = FxHashSet::default();
            let mut pantries = FxHashSet::default();
            for h in world.households() {
                assert!(homes.insert(h.building) && pantries.insert(h.home.point));
                let floor = &world.routines.home_leases[&h.home];
                assert!(floor.capacity() >= h.members.len());
                assert_eq!(h.members.len(), h.member_slots.len());
                for (i, &at) in h.member_slots.iter().enumerate() {
                    assert_eq!(at.level, 0);
                    assert!(slots.insert(at));
                    assert_eq!(world.effective_building_id_at(at.point), Some(h.building));
                    assert!(floor.contains(at) && !floor.entry().passages.contains(&at.point));
                    assert!(sleeping.insert(floor.rest_for(i).unwrap()));
                }
            }
            assert_eq!(1 + slots.len(), world.total_saved_agent_count());
            eprintln!(
                "{seed} goal {goal} housed {} in {} outposts",
                slots.len(),
                homes.len()
            );
        }
    }
}

#[test]
fn expedition_sectors_agree_with_the_streamer_at_negative_and_clipped_borders() {
    use worldgen::{WORLD_LIMIT as END, WorldGen};
    for (seed, origin) in [
        (42, Point::new(0, 0)),
        (573114, Point::new(-104, -52)),
        (99173, Point::new(END, -END)),
    ] {
        let world = WorldGen::new(seed);
        let mut doors = FxHashSet::default();
        for plan in world.nearby_outposts(origin).take(120) {
            assert!(doors.insert(plan.door));
            assert!(plan.door.in_bounds() && plan.supply.in_bounds());
            assert!(world.buildings_in_chunk(plan.door.chunk()).contains(&plan));
        }
        assert_eq!(doors.len(), 120);
    }
}

#[test]
fn a_working_side_belongs_to_one_unit_for_the_duration_of_its_use() {
    use crate::agents::{AgentKinematic, AgentWarm};
    use crate::routines::atomic::AtomicKind;
    let mut upper = 0;
    let mut neighbouring = 0;
    for (v, seed) in [(215, 42), (300, 573114), (400, 99173)] {
        let mut w = Sandbox::new_region_version(seed, v).expect("region");
        w.populate_regional_living_world(600);
        let listed = w.vacant_homes();
        let market = w.housing_market(&[]);
        assert!(!listed.is_empty());
        let unit = market
            .pool
            .iter()
            .map(|l| &l.unit)
            .max_by_key(|u| {
                let other = market
                    .pool
                    .iter()
                    .any(|l| l.unit.building == u.building && l.unit.home != u.home);
                (other, u.home.level)
            })
            .expect("at least one vacancy");
        let home = unit.home;
        let place = unit
            .lease
            .rest_places()
            .find(|&at| at != home)
            .unwrap_or(home);
        upper += usize::from(place.level > 0);
        neighbouring += usize::from(
            listed
                .iter()
                .any(|(p, offer)| *p != home && offer.building == unit.building),
        );
        let id = w
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: place.point.x,
                    pos_y: place.point.y,
                    level: place.level,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 810_002,
                    age_years: 30,
                    ..Default::default()
                },
            )
            .expect("visitor");
        let addresses = |w: &mut Sandbox| {
            w.vacant_homes()
                .into_iter()
                .map(|(p, _)| p)
                .collect::<Vec<_>>()
        };
        let original: Vec<_> = listed.iter().map(|(p, _)| *p).collect();
        assert_eq!(addresses(&mut w), original);
        w.start_agent_atomic(id, AtomicKind::ChangeClothes)
            .expect("using a room");
        let mut expected = original.clone();
        expected.retain(|&p| p != home);
        assert_eq!(addresses(&mut w), expected);
        assert!(w.abort_agent_atomic(id, true));
        assert_eq!(addresses(&mut w), original);
    }
    assert!(upper > 0 && neighbouring > 0);
}
