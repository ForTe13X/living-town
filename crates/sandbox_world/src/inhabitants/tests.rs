use super::*;
use crate::stock::StockContainer;
use worldgen::{
    Terrain,
    regional::{GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION, RegionalWorld},
};

fn shop(seed: u64, id: Point) -> Sandbox {
    let region =
        RegionalWorld::with_version(seed, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION).unwrap();
    let inside = [-1, 1]
        .map(|dy| Point::new(id.x, id.y + dy))
        .into_iter()
        .find(|&p| region.tile(p).terrain == Terrain::Floor)
        .unwrap();
    Sandbox::from_region_at(region, inside).expect("sales floor")
}

fn units(containers: &[StockContainer]) -> u32 {
    containers
        .iter()
        .flat_map(|c| &c.stacks)
        .map(|s| u32::from(s.quantity))
        .sum()
}

#[test]
fn the_picture_is_visible_over_a_low_table_but_blocked_by_shelves_and_partitions() {
    use crate::television::screen_visible;
    use worldgen::{
        PropRole, PropSlot, RoomKind,
        furnishing::seating::TelevisionFixture,
        storeys::{FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
    };
    let seat = Point::new(0, 0);
    let middle = Point::new(1, 0);
    let tv = TelevisionFixture {
        point: Point::new(2, 0),
        facing: 3,
        low_stand: true,
    };
    let mut floor = FloorPlan {
        level: 0,
        edges: vec![],
        cells: [seat, middle, tv.point]
            .map(|point| FloorCell {
                point,
                kind: FloorCellKind::Room(RoomKind::Living),
            })
            .to_vec(),
        props: vec![PropSlot {
            point: middle,
            role: PropRole::Table,
            facing: 0,
        }],
    };
    assert!(screen_visible(&floor, seat, 1, tv));
    assert!(!screen_visible(&floor, seat, 3, tv));
    assert!(!screen_visible(
        &floor,
        seat,
        1,
        TelevisionFixture { facing: 0, ..tv }
    ));
    floor.props[0].role = PropRole::Shelf;
    assert!(!screen_visible(&floor, seat, 1, tv));
    floor.props.clear();
    floor.edges.push(FloorEdge {
        a: seat,
        b: middle,
        kind: FloorEdgeKind::Wall,
    });
    assert!(!screen_visible(&floor, seat, 1, tv));
    floor.edges.clear();
    floor.cells[1].kind = FloorCellKind::Room(RoomKind::Bath);
    assert!(!screen_visible(&floor, seat, 1, tv));
}

fn first_seated_resident(world: &mut Sandbox) -> Resident {
    (0..24)
        .find_map(|_| {
            world.advance_inhabitants();
            world
                .inhabitants()
                .into_iter()
                .find(|r| r.seated_at == Some(r.at))
        })
        .expect("a household break in the actual living room")
}

#[test]
fn a_live_station_draws_a_resident_from_the_nearest_armchair_to_a_sofa_facing_the_screen() {
    use crate::television::TelevisionControl;
    use worldgen::furnishing::seating::SeatForm;
    let region = RegionalWorld::with_version(170219, 56).unwrap();
    let mut off = Sandbox::from_region_at(region, Point::new(40625, -215728)).unwrap();
    let mut live = Sandbox::from_json(&off.to_json().unwrap()).unwrap();
    let station = live
        .control_television(TelevisionControl::Power)
        .unwrap()
        .channel;
    let ordinary = first_seated_resident(&mut off);
    let viewer = first_seated_resident(&mut live);
    assert_eq!(ordinary.id, viewer.id);
    let groups = &live.active_interior().unwrap().seating[&0];
    let form = |point| {
        groups
            .iter()
            .find(|g| g.seats.contains(&point))
            .unwrap()
            .form
    };
    assert_eq!(form(ordinary.at.point), SeatForm::Armchair);
    assert_eq!(form(viewer.at.point), SeatForm::Sofa);
    off.control_television(TelevisionControl::Power).unwrap();
    assert_eq!(off.inhabitants()[0].watching, None);
    assert_eq!(viewer.watching, Some(station));
}

#[test]
fn a_resident_changes_cushion_for_a_live_picture_and_follows_the_controls_from_the_seat() {
    use crate::television::{TelevisionChannel, TelevisionControl as Control};
    let region = RegionalWorld::with_version(170219, 56).unwrap();
    let remote = Point::new(40693, -215675);
    let mut off = Sandbox::from_region_at(region, remote).unwrap();
    let mut live = Sandbox::from_json(&off.to_json().unwrap()).unwrap();
    let screen = live.television_in_reach().unwrap();
    let channel = live.control_television(Control::Power).unwrap().channel;
    assert_eq!(channel, TelevisionChannel::Local);
    live.control_television(Control::SetVolume(0.)).unwrap();

    let ordinary = first_seated_resident(&mut off);
    let viewer = first_seated_resident(&mut live);
    assert_eq!(ordinary.id, viewer.id);
    assert_eq!(ordinary.at.point, Point::new(40692, -215677));
    assert_eq!(viewer.at.point, Point::new(40693, -215677));
    assert_eq!(ordinary.watching, None);
    assert!(
        serde_json::to_value(&ordinary)
            .unwrap()
            .get("watching")
            .is_none()
    );
    off.control_television(Control::Power).unwrap();
    assert_eq!(off.inhabitants()[0].watching, None);
    assert_eq!(viewer.watching, Some(channel));
    assert_eq!(live.audible_television(), None);
    assert_eq!(
        live.station_from_cushion(viewer.at, viewer.facing, 36),
        None
    );
    assert_eq!(
        live.station_from_cushion(viewer.at, viewer.facing, 48),
        Some(channel)
    );
    assert_eq!(
        live.station_from_cushion(
            StoreyPosition {
                level: 1,
                ..viewer.at
            },
            viewer.facing,
            48
        ),
        None
    );
    assert_eq!(
        live.station_from_cushion(viewer.at, (viewer.facing + 2) % 4, 48),
        None
    );

    let tuned = live
        .control_television(Control::NextChannel)
        .unwrap()
        .channel;
    assert_ne!(channel, tuned);
    let observed = |world: &Sandbox| {
        let person = world
            .inhabitants()
            .into_iter()
            .find(|r| r.id == viewer.id)
            .unwrap();
        assert_eq!((person.seated_at, person.at), (Some(viewer.at), viewer.at));
        person.watching
    };
    assert_eq!(observed(&live), Some(tuned));
    let saved = live.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&saved).unwrap();
    assert_eq!(loaded.to_json().unwrap(), saved);
    assert_eq!(observed(&loaded), Some(tuned));
    assert_eq!(loaded.television_state(screen).volume, 0.);
    loaded.control_television(Control::Power).unwrap();
    assert_eq!(observed(&loaded), None);
    loaded.control_television(Control::Power).unwrap();
    assert_eq!(observed(&loaded), Some(tuned));
}

#[test]
fn lounge_resident_accepts_food_and_waits_for_a_clear_exit_across_reloads() {
    let region = RegionalWorld::with_version(170219, 55).unwrap();
    let mut world = Sandbox::from_region_at(region, Point::new(38710, -214708)).unwrap();
    world.advance_inhabitants();
    let plan = world.life.plan.clone().unwrap();
    let (bin, food, pantry) = world
        .active_stock()
        .iter()
        .find_map(|bin| {
            let food = bin.stacks.iter().find(|s| s.item.is_food())?;
            let station = plan
                .stations
                .iter()
                .find(|s| s.fixture == bin.at.point && !world.resident_at(plan.key.at(s.stand)))?;
            Some((bin.at, food.item, station.stand))
        })
        .expect("reachable household provisions");
    assert!(world.restore_position(plan.key.at(pantry)));
    assert!(world.take_item(bin, food));
    let resident = (0..160)
        .find_map(|_| {
            world.advance_inhabitants();
            world
                .inhabitants()
                .into_iter()
                .find(|r| r.seated_at.is_some())
        })
        .expect("a resident sits on a fitted cushion");
    let seat = resident.seated_at.unwrap();
    assert!(
        serde_json::to_value(&resident)
            .unwrap()
            .get("watching")
            .is_none()
    );
    let front = plan::offset(seat.point, resident.facing);
    let aside = (0..4)
        .map(|side| plan::offset(front, side))
        .find(|&p| {
            p != seat.point && world.terrain_step_between(front, p) && plan.cells.contains(&p)
        })
        .unwrap();
    assert!(world.restore_position(plan.key.at(aside)));
    let site = world.life.index(plan.key).unwrap();
    let slot = world.life.sites[site]
        .people
        .iter()
        .position(|p| p.point == seat.point)
        .unwrap();
    world.life.sites[site].people[slot].hunger = 20;
    world.life.sites[site].people[slot].hold = 0;
    assert!(!world.offer_meal(resident.id, food));
    assert_eq!(world.inventory().iter().map(|s| s.quantity).sum::<u16>(), 1);

    // Ordinary compact houses have one resident. Exercise the social step with
    // a second available resident directly across the open cushion edge.
    let mut encounter = world.life.sites[site].clone();
    let sitter = encounter.people[slot].clone();
    let mut neighbor = sitter.clone();
    neighbor.point = front;
    neighbor.activity = Activity::Waiting;
    neighbor.lounge_seated = false;
    encounter.people = vec![sitter, neighbor];
    encounter.meetings.clear();
    assert!(world.terrain_step_between(seat.point, front));
    social::meet(&world, &mut encounter, &plan, world.inhabitant_tick(), None);
    assert!(encounter.meetings.is_empty());
    assert_eq!(encounter.people[0].activity, Activity::Resting);
    assert_eq!(encounter.people[0].facing, resident.facing);

    assert!(world.restore_position(plan.key.at(front)));
    // Isolate a negative reply from a failed reach or an empty pocket.
    // Simulate a portion already in hand, keeping the valid seat and stand.
    assert_eq!(world.life.sites[site].people[slot].portion, None);
    world.life.sites[site].people[slot].portion = Some(food);
    let before = (
        world.inventory(),
        world.stock_revision(),
        world.inhabitants(),
    );
    assert_eq!(
        world.try_offer_meal(resident.id, food),
        Some(MealReply::AlreadyServed)
    );
    assert_eq!(
        (
            world.inventory(),
            world.stock_revision(),
            world.inhabitants()
        ),
        before
    );
    assert_eq!(world.life.sites[site].people[slot].portion, Some(food));
    world.life.sites[site].people[slot].portion = None;
    assert!(world.offer_meal(resident.id, food));
    assert!(!world.offer_meal(resident.id, food));
    assert!(world.inventory().is_empty());
    let eating = world
        .inhabitants()
        .into_iter()
        .find(|r| r.id == resident.id)
        .unwrap();
    assert_eq!(
        (eating.seated_at, eating.activity, eating.meals),
        (Some(seat), Activity::Eating, resident.meals + 1)
    );
    let eating_save = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&eating_save).unwrap();
    assert_eq!(eating_save, cold.to_json().unwrap());
    let mut carrying = world.life.clone();
    carrying.sites[site].people[slot].parcel = Some(food);
    assert!(world.restore_life(carrying).is_err());
    for _ in 0..8 {
        world.advance_inhabitants();
        cold.advance_inhabitants();
        assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
        let seated = &world.inhabitants()[slot];
        assert_eq!(
            (seated.at, seated.seated_at, seated.facing),
            (seat, Some(seat), resident.facing)
        );
    }
    assert_eq!(world.life.sites[site].people[slot].hold, 0);
    let blocked_save = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&blocked_save).unwrap();
    for w in [&mut world, &mut cold] {
        assert!(w.restore_position(plan.key.at(aside)));
        w.advance_inhabitants();
        let standing = &w.inhabitants()[slot];
        assert_eq!(
            (standing.at, standing.seated_at),
            (plan.key.at(front), None)
        );
        assert!(!w.is_walkable(seat.point));
    }
    assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
}

#[test]
fn public_reception_seats_cannot_restore_a_domestic_break() {
    use worldgen::{furnishing::seating::seating_groups, regional::WorksTenantKind};
    let region = RegionalWorld::with_version(170219, 55).unwrap();
    let (seat, facing) = region
        .works_districts()
        .iter()
        .flat_map(|d| &d.tenants)
        .filter(|address| address.tenant.kind == WorksTenantKind::Office)
        .find_map(|office| {
            let building = office.plan();
            let floor = building.resolved_storeys.as_ref()?.floor(0)?;
            let group = seating_groups(region.seed(), 55, building, floor)
                .into_iter()
                .next()?;
            Some((group.seats[0], group.facing))
        })
        .expect("fitted reception seats");
    let mut office = Sandbox::from_region_at(region, plan::offset(seat, facing)).unwrap();
    office.advance_inhabitants();
    let layout = office.life.plan.clone().unwrap();
    assert_eq!(layout.lounge_seats.get(&seat), Some(&facing));
    let mut forged = office.life.clone();
    let site = &mut forged.sites[0];
    assert!(!site.duties[0].household);
    let worker = &mut site.people[0];
    worker.lounge_seated = true;
    worker.point = seat;
    worker.facing = facing;
    worker.parcel = None;
    worker.activity = Activity::Resting;
    assert!(office.restore_life(forged).is_err());
}

#[test]
fn site_staff_do_not_take_a_second_step_in_the_crowd() {
    let mut world = shop(42, Point::new(73542, -187609));
    let mut previous = std::collections::BTreeMap::new();
    let mut moves = 0;
    for tick in 0..80 {
        world.advance_inhabitants();
        let staff = world.inhabitants();
        for resident in &staff {
            let id = world.agents.slot_for_stable_id(resident.id).unwrap();
            assert_eq!(world.agent_position(id), resident.at);
            let k = world.agents.get_kinematic_mut(id).unwrap();
            if let Some(old) = previous.insert(id, resident.at)
                && old != resident.at
            {
                moves += 1;
                // Mimic a pre-existing goal left behind after a site step.
                k.goal_x = old.point.x;
                k.goal_y = old.point.y;
            }
        }
        world.step_crowd_tiers(tick % 2 == 0);
        for resident in &staff {
            let id = world.agents.slot_for_stable_id(resident.id).unwrap();
            assert_eq!(world.agent_position(id), resident.at);
            let k = world.agents.get_kinematic(id).unwrap();
            assert_eq!(Point::new(k.goal_x, k.goal_y), resident.at.point);
        }
    }
    assert!(moves > 0);
}

#[test]
fn shop_staff_walk_work_and_conserve_parcels_across_a_cold_load() {
    let mut world = shop(42, Point::new(73542, -187609));
    let initial = units(&world.active_stock());
    let mut resumed = None;
    let mut previous: Vec<Resident> = Vec::new();
    let mut walking = false;
    for _ in 0..100 {
        world.advance_inhabitants();
        let staff = world.inhabitants();
        assert_eq!(staff.len(), 2);
        assert_ne!(staff[0].at, staff[1].at);
        for (old, new) in previous.iter().zip(&staff) {
            assert_eq!((old.id, old.appearance), (new.id, new.appearance));
            if old.at != new.at {
                assert!(world.terrain_step_between(old.at.point, new.at.point));
                walking = true;
            }
        }
        let eaten_or_carried: u32 = staff
            .iter()
            .map(|p| p.meals + u32::from(p.carrying.is_some()))
            .sum();
        assert_eq!(units(&world.active_stock()) + eaten_or_carried, initial);
        if let Some(replay) = resumed.as_mut() {
            let replay: &mut Sandbox = replay;
            replay.advance_inhabitants();
            assert_eq!(staff, replay.inhabitants());
            assert_eq!(world.active_stock(), replay.active_stock());
        } else if staff[1].carrying.is_some() {
            let saved = world.to_json().unwrap();
            let loaded = Sandbox::from_json(&saved).unwrap();
            assert_eq!(loaded.inhabitants(), staff);
            assert_eq!(loaded.to_json().unwrap(), saved);
            resumed = Some(loaded);
        }
        previous = staff;
    }
    assert!(walking && resumed.is_some());
    assert!(previous[0].meals > 0 && previous[0].jobs > 0);
    assert_eq!(previous[1].occupation, "Stock clerk");
    assert!(previous[1].deliveries > 0);
}

#[test]
fn separate_households_remember_their_own_people_and_pantry() {
    let mut world = shop(31122026, Point::new(-52345, 100151));
    let units_plan = world.active_building_plan().unwrap().dwellings.clone();
    assert_eq!(units_plan.len(), 3);
    let access = world.active_shop_access().unwrap();
    let inside: Vec<_> = units_plan
        .iter()
        .map(|u| StoreyPosition {
            level: u.entrance.level,
            point: access.gallery_latch_side(u.entrance).unwrap(),
        })
        .collect();
    assert!(world.restore_position(inside[2]));
    for _ in 0..8 {
        world.advance_inhabitants();
    }
    let original = world.inhabitants().pop().unwrap();
    assert_eq!(original.occupation, "Resident");
    assert!(units_plan[2].cells.contains(&original.at.point));
    assert!(world.restore_position(inside[0]));
    assert!(world.inhabitants().is_empty());
    for _ in 0..16 {
        world.advance_inhabitants();
        let neighbor = world.inhabitants().pop().unwrap();
        assert_ne!(neighbor.id, original.id);
        assert!(units_plan[0].cells.contains(&neighbor.at.point));
    }
    let mut world = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert!(world.restore_position(inside[2]));
    assert_eq!(
        world.inhabitants().as_slice(),
        std::slice::from_ref(&original)
    );
    let before = units(&world.active_stock());
    let neighbors = |w: &Sandbox| {
        w.active_stock()
            .into_iter()
            .filter(|c| !units_plan[2].cells.contains(&c.at.point))
            .collect::<Vec<_>>()
    };
    let other_pantries = neighbors(&world);
    for _ in 0..50 {
        world.advance_inhabitants();
        assert!(
            world
                .inhabitants()
                .iter()
                .all(|p| units_plan[2].cells.contains(&p.at.point))
        );
    }
    let after = &world.inhabitants()[0];
    assert_eq!(after.id, original.id);
    assert!(after.meals > original.meals);
    assert_eq!(
        before - units(&world.active_stock()),
        after.meals - original.meals
    );
    assert_eq!(neighbors(&world), other_pantries);
}

#[test]
fn shop_rejected_purchase_restores_even_an_absent_merchant_account() {
    use crate::economy::accounts::AccountId;
    let mut world = shop(42, Point::new(73542, -187609));
    world.advance_inhabitants();
    let plan = world.life.plan.clone().unwrap();
    let mut fixture = None;
    for bin in world.active_stock() {
        if bin.room != worldgen::RoomKind::Retail
            || !bin
                .stacks
                .iter()
                .any(|s| s.item == ItemKind::Bread && s.quantity > 0)
        {
            continue;
        }
        for s in plan.stations.iter().filter(|s| s.fixture == bin.at.point) {
            if world.restore_position(plan.key.at(s.stand))
                && world.stock_within_reach().iter().any(|f| f.at == bin.at)
            {
                fixture = Some(bin.at);
                break;
            }
        }
        if fixture.is_some() {
            break;
        }
    }
    let at = fixture.expect("staffed store with a reachable loaf");
    world.economy_mut().ensure_player_account(12000);
    let merchant = AccountId::Business(plan.key.building);
    let stock = world.active_stock();
    let revision = world.stock_revision();
    let transfers = world.economy().accounts.total_transfers;
    let trades = world.gameplay_loop().trades_executed;
    // Push the stack to its storage bound without simulating 65535 pickups.
    world.stock.pocket.insert(ItemKind::Bread, u16::MAX);
    for balance in [None, Some(117), Some(i64::MAX)] {
        let accounts = &mut world.economy_mut().accounts;
        if let Some(v) = balance {
            accounts.balances.insert(merchant, v);
        } else {
            accounts.balances.remove(&merchant);
        }
        let before = accounts.balances.clone();
        assert!(world.buy_displayed_bread(Some(at)).is_err());
        assert_eq!(world.economy().accounts.balances, before);
        assert_eq!(world.economy().accounts.total_transfers, transfers);
        assert_eq!(world.gameplay_loop().trades_executed, trades);
        assert_eq!(world.active_stock(), stock);
        assert_eq!(world.stock_revision(), revision);
        assert_eq!(world.stock.pocket[&ItemKind::Bread], u16::MAX);
    }
    world.stock.pocket.remove(&ItemKind::Bread);
    world.economy_mut().accounts.balances.remove(&merchant);
    world
        .buy_displayed_bread(Some(at))
        .expect("that same unit is still for sale");
}

// A real shop with a second person. Find an open aisle rather than
// shifting a resident off a working position to fit the test.
fn beside_listener() -> (Sandbox, Neighbor) {
    let mut w = shop(42, Point::new(73542, -187609));
    for _ in 0..24 {
        w.advance_inhabitants();
        let plan = w.life.plan.clone().unwrap();
        for r in w.inhabitants() {
            if r.carrying.is_some() || r.seated_at.is_some() || r.activity == Activity::Working {
                continue;
            }
            let choices: Vec<_> = (0..4)
                .map(|side| plan::offset(r.at.point, side))
                .filter(|&p| {
                    plan.passable(&w, r.at.point, p)
                        && w.is_walkable(p)
                        && !w.resident_at(plan.key.at(p))
                        && w.terrain_step_between(p, r.at.point)
                })
                .collect();
            if choices.len() < 2 {
                continue;
            }
            let front = plan::offset(r.at.point, r.facing);
            if !choices.contains(&front) || !w.restore_position(plan.key.at(front)) {
                continue;
            }
            if let Some(n) = w
                .conversation_neighbors()
                .into_iter()
                .find(|p| p.id == r.id && p.noticed)
            {
                return (w, n);
            }
        }
    }
    panic!("no reachable listener in the shop");
}

#[test]
fn shop_attention_personal_steps_require_a_call_and_survive_reentry_without_an_invitation() {
    use crate::agents::AgentId;
    use crate::dialogue::DialogueAction;
    use bonds::{Answer, Friendship, Romance, SocialAction::*, Topics};
    let (mut w, n) = beside_listener();
    let actor = w.agents.slot_for_stable_id(n.id).unwrap();
    assert!(w.conversation_options(n, Topics::default()).is_none());
    assert_eq!(
        w.approach_neighbor(n, Initiative::Notice),
        Some(Reception::Greeted)
    );
    assert!(w.ask_personal(n, AskDay).is_none());
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let preview = w.conversation_options(n, Topics::default()).unwrap();
    assert_eq!(preview.friendship, Friendship::New);
    assert_eq!(preview.romance, Romance::None);
    assert!(w.ask_personal(n, Confide).is_none());
    assert!(w.ask_personal(n, Flirt).is_none());
    let first = w.execute_dialogue_action(actor, DialogueAction::Converse);
    assert!(first.accepted);
    let player = w.agents.get_warm(AgentId(0)).unwrap().stable_id;
    let now = w.inhabitant_tick();
    w.social.record_pair(
        player,
        n.id,
        now,
        crate::relations::RoleBond::Acquaintance,
        3,
        8,
        4,
    );
    let credit = w.social.player_reputation.global_score;
    let base = w.to_binary_serial().unwrap();
    let other = Neighbor {
        id: n.id.wrapping_add(1),
        ..n
    };
    assert!(w.ask_personal(other, AskDay).is_none());
    let offered = w.conversation_options(n, Topics::default()).unwrap();
    assert_eq!(offered.friendship_options.actions[0].lock, None);
    assert_eq!(w.to_binary_serial().unwrap(), base);
    let reply = w.ask_personal(n, AskDay).unwrap();
    assert_eq!(reply.answer, Answer::Welcome);
    let save = w.to_binary_serial().unwrap();
    assert_ne!(save, base);
    assert!(w.ask_personal(n, AskDay).is_none());
    assert!(w.ask_personal(n, Encourage).is_none());
    assert_eq!(w.to_binary_serial().unwrap(), save);
    assert_eq!(w.social.player_reputation.global_score, credit);
    let mut again = w.restore_matching_binary(&save).unwrap();
    assert!(again.listening_to_player().is_none());
    assert!(again.ask_personal(n, Encourage).is_none());
    assert_eq!(
        again.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let menu = again.conversation_options(n, Topics::default()).unwrap();
    assert_eq!(menu.friendship, Friendship::Familiar);
    assert_eq!(menu.romance, Romance::None);
    assert_eq!(
        menu.friendship_options.actions[1].lock,
        Some(bonds::Lock::Later)
    );
    // Attending does not turn a teen or a member of the household
    // into an eligible partner, including after drawing an earlier menu.
    for id in [actor, AgentId(0)] {
        let age = again.agents.get_warm(id).unwrap().age_years;
        again.agents.get_warm_mut(id).unwrap().age_years = 17;
        assert!(
            again
                .conversation_options(n, Topics::default())
                .unwrap()
                .romance_options
                .is_none()
        );
        assert!(again.ask_personal(n, Flirt).is_none());
        again.agents.get_warm_mut(id).unwrap().age_years = age;
    }
    use crate::relations::RoleBond;
    for role in [RoleBond::ClinicianPatient, RoleBond::Household] {
        again.social.record_pair(player, n.id, now, role, 0, 0, 0);
        again
            .social
            .record_pair(player, n.id, now, RoleBond::MerchantCustomer, 4, 2, 2);
        assert_eq!(
            again.social.relations[&n.id].get(player).unwrap().role_bond,
            role
        );
        assert!(
            again
                .conversation_options(n, Topics::default())
                .unwrap()
                .romance_options
                .is_none()
        );
    }
    assert!(
        again
            .conversation_options(n, Topics::default())
            .unwrap()
            .romance_options
            .is_none()
    );
    assert!(again.ask_personal(n, Flirt).is_none());
    let portable = Sandbox::from_json(&w.to_json().unwrap()).unwrap();
    assert_eq!(portable.life.bonds, w.life.bonds);
}

#[test]
fn shop_attention_bad_timing_is_an_answer_and_never_a_saved_yes() {
    use crate::agents::AgentId;
    use bonds::{Answer, Friendship, Romance, SocialAction::*, Topics};
    let (mut w, n) = beside_listener();
    let actor = w.agents.slot_for_stable_id(n.id).unwrap();
    let player = w.agents.get_warm(AgentId(0)).unwrap().stable_id;
    let now = w.inhabitant_tick();
    w.social.record_pair(
        player,
        n.id,
        now,
        crate::relations::RoleBond::Acquaintance,
        44,
        42,
        44,
    );
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let original = w.agent_needs(actor);
    w.agents.set_needs(
        actor,
        crate::needs::NeedsPacked {
            stress: 66,
            ..original
        },
    );
    let history = w.social.relations[&n.id].clone();
    assert_eq!(w.ask_personal(n, Flirt).unwrap().answer, Answer::Later);
    w.agents.set_needs(actor, original);
    assert!(w.ask_personal(n, Flirt).is_none());
    assert_eq!(history, w.social.relations[&n.id]);
    let bytes = w.to_binary_serial().unwrap();
    let mut again = w.restore_matching_binary(&bytes).unwrap();
    assert_eq!(
        again.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let menu = again.conversation_options(n, Topics::default()).unwrap();
    assert_eq!(menu.friendship, Friendship::New);
    assert_eq!(menu.romance, Romance::None);
    assert_eq!(
        menu.romance_options.unwrap().actions[0].lock,
        Some(bonds::Lock::Later)
    );
    assert!(again.ask_personal(n, Flirt).is_none());
    assert!(again.ask_personal(n, HoldHands).is_none());
}

#[test]
fn shop_attention_news_is_a_single_shareable_story_the_visitor_has_not_heard() {
    use crate::agents::AgentId;
    use crate::dialogue::DialogueAction;
    use crate::memory::{EpisodicMemory, MAX_GOSSIP_HOPS, MemoryKind::*};
    use bonds::{Reason, SocialAction, Topics};
    let (mut w, n) = beside_listener();
    let npc = w.agents.slot_for_stable_id(n.id).unwrap();
    let me = AgentId(0);
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    w.perception.memories = Default::default();
    let read = |world: &Sandbox| {
        let row = world
            .conversation_options(n, Topics::default())
            .unwrap()
            .talk
            .actions[2];
        assert_eq!(row.action, SocialAction::News);
        assert!(row.lock.is_none());
        row.reason
    };
    let now = w.inhabitant_tick();
    let story = |kind, subject_id, salience, gossip_hops| EpisodicMemory {
        tick: now,
        place: n.at,
        subject_id,
        kind,
        salience,
        gossip_hops,
    };
    let live = |w: &Sandbox| w.conversation_stamp(n, Topics::default()).unwrap();
    let empty = live(&w);
    let known = story(WitnessedTrespass, 2, 98, 1);
    w.record_agent_memory(me, known);
    w.record_agent_memory(me, story(ContractPosted, 3, 90, 0));
    for mem in [
        story(Sighting, 0, 100, 0),
        story(MetPerson, 1, 100, 0),
        known,
        story(HeardRumor, 4, 97, MAX_GOSSIP_HOPS),
        story(HeardAlarm, 5, 24, 0),
    ] {
        w.record_agent_memory(npc, mem);
    }
    assert_eq!(read(&w), None);
    assert!(
        live(&w) == empty,
        "a private event must not refresh a suggestion"
    );
    let quiet = w.execute_dialogue_action(npc, DialogueAction::AskRumors);
    assert!(quiet.accepted && quiet.rumors.is_empty());
    assert_eq!(read(&w), None);
    assert_eq!(w.agent_memories(npc).len(), 5);
    let none = live(&w);
    let fresh = story(HeardAlarm, 6, 75, 0);
    w.record_agent_memory(npc, story(MissingStockDiscovered, 7, 25, 1));
    assert!(
        live(&w) != none,
        "a shareable story must refresh the card before the next tick"
    );
    let with_story = live(&w);
    w.record_agent_memory(npc, fresh);
    assert!(
        live(&w) == with_story,
        "the card offers one action regardless of count"
    );
    assert_eq!(w.inhabitant_tick(), now);
    assert_eq!(read(&w), Some(Reason::HasNews));
    let chat = w.execute_dialogue_action(npc, DialogueAction::Converse);
    assert!(chat.accepted && chat.rumors.is_empty());
    assert_eq!(w.agent_memories(me).len(), 2);
    assert_eq!(read(&w), Some(Reason::HasNews));
    let first = w.execute_dialogue_action(npc, DialogueAction::AskRumors);
    assert_eq!(first.rumors, ["I heard a loud alarm nearby."]);
    assert_eq!(w.agent_memories(me).len(), 3);
    assert!(w.agent_memories(me).contains(&fresh.retold(now)));
    let last = live(&w);
    let next = w.execute_dialogue_action(npc, DialogueAction::AskRumors);
    assert!(live(&w) != last);
    assert_eq!(next.rumors, ["Someone noticed missing shelf stock nearby."]);
    assert_eq!(w.agent_memories(me).len(), 4);
    assert_eq!(read(&w), None);
    let save = w.to_binary_serial().unwrap();
    let restored = w.restore_matching_binary(&save).unwrap();
    assert!(restored.shop_news(npc).is_none());
    assert!(restored.conversation_stamp(n, Topics::default()).is_none());
}

#[test]
fn shop_attention_anchors_one_person_and_never_serializes_a_conversation() {
    use crate::dialogue::DialogueAction;
    let (mut world, n) = beside_listener();
    let slot = world.agents.slot_for_stable_id(n.id).unwrap();
    let bytes = world.to_binary_serial().unwrap();
    let wrong = Neighbor {
        at: StoreyPosition {
            level: n.at.level + 1,
            ..n.at
        },
        ..n
    };
    assert_eq!(world.approach_neighbor(wrong, Initiative::Call), None);
    assert_eq!(
        world.approach_neighbor(n, Initiative::Notice),
        Some(Reception::Greeted)
    );
    assert_eq!(world.listening_to_player(), Some(n));
    assert_eq!(world.to_binary_serial().unwrap(), bytes);
    let copy = world.restore_matching_binary(&bytes).unwrap();
    assert!(copy.listening_to_player().is_none());
    for _ in 0..3 {
        world.advance_inhabitants();
    }
    assert!(world.listening_to_player().is_none());
    let mut world = copy;
    assert_eq!(
        world.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let start = world.inhabitant_tick();
    let other = world
        .inhabitants()
        .into_iter()
        .find(|r| r.id != n.id)
        .unwrap();
    let mut moved = false;
    for _ in 0..18 {
        world.advance_inhabitants();
        assert_eq!(world.listening_to_player(), Some(n));
        assert_eq!(world.agent_position(slot), n.at);
        assert!(world.resident_at(n.at));
        assert!(!world.can_step_between(world.player(), n.at.point));
        moved |= world
            .inhabitants()
            .iter()
            .any(|r| r.id == other.id && r.at != other.at);
    }
    assert!(moved);
    assert_eq!(world.inhabitant_tick(), start + 18);
    let first = world.execute_dialogue_action(slot, DialogueAction::Converse);
    assert!(first.accepted);
    assert_eq!(first.reputation_delta, 2);
    let player = world
        .agents
        .get_warm(crate::agents::AgentId(0))
        .unwrap()
        .stable_id;
    let prior = *world.social.relations[&n.id].get(player).unwrap();
    let save = world.to_binary_serial().unwrap();
    let mut restored = world.restore_matching_binary(&save).unwrap();
    assert!(restored.listening_to_player().is_none());
    assert_eq!(restored.agent_position(slot), n.at);
    assert_eq!(restored.to_binary_serial().unwrap(), save);
    world.end_conversation();
    assert!(world.listening_to_player().is_none());
    // The legacy dialogue shortcut used to save a ten-tick hold. Standing
    // activities permit at most four after a load.
    let news = restored.execute_dialogue_action(slot, DialogueAction::AskRumors);
    assert!(news.accepted);
    assert_eq!(news.reputation_delta, 0);
    assert_eq!(restored.social.relations[&n.id].get(player), Some(&prior));
    let fresh = restored.to_binary_serial().unwrap();
    restored.restore_matching_binary(&fresh).unwrap();
}

#[test]
fn shop_attention_ignoring_and_leaving_cannot_freeze_or_move_other_people() {
    use crate::relations::RoleBond;
    let (mut w, n) = beside_listener();
    let actor = w.agents.slot_for_stable_id(n.id).unwrap();
    // Withdraw a real loaf before the encounter so the entire slot,
    // including stock conservation, can be loaded back after a rejection.
    let plan = w.life.plan.clone().unwrap();
    let at = plan.key.at(w.player());
    assert!(w.active_stock().into_iter().any(|bin| {
        bin.stacks
            .iter()
            .any(|stack| stack.item == ItemKind::Bread && stack.quantity > 0)
            && plan
                .stations
                .iter()
                .filter(|s| s.fixture == bin.at.point)
                .any(|s| {
                    w.restore_position(plan.key.at(s.stand)) && w.take_item(bin.at, ItemKind::Bread)
                })
    }));
    assert!(w.restore_position(at));
    w.sync_player_to_agent();
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Greeted)
    );
    let normal = w.agent_needs(actor);
    w.agents.set_needs(
        actor,
        crate::needs::NeedsPacked {
            stress: 96,
            ..normal
        },
    );
    let old = w.to_binary_serial().unwrap();
    // The original yes has expired. A shortcut cannot use a stale
    // listener to talk, ask for news or serve food before a second call.
    assert!(w.listening_to_player().is_none());
    assert!(
        w.conversation_options(n, bonds::Topics::default())
            .is_none()
    );
    assert!(w.offer_carried_bread(Some(n.id)).is_err());
    assert!(
        !w.execute_dialogue_action(actor, crate::dialogue::DialogueAction::AskRumors)
            .accepted
    );
    assert_eq!(w.to_binary_serial().unwrap(), old);
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Ignored)
    );
    assert!(w.listening_to_player().is_none());
    assert!(w.offer_carried_bread(Some(n.id)).is_err());
    let silence = w.execute_dialogue_action(actor, crate::dialogue::DialogueAction::Converse);
    assert!(!silence.accepted);
    assert_eq!(silence.reputation_delta, 0);
    assert_eq!(w.try_offer_meal(n.id, ItemKind::Bread), None);
    assert_eq!(w.to_binary_serial().unwrap(), old);
    w.agents.set_needs(actor, normal);
    let player = w
        .agents
        .get_warm(crate::agents::AgentId(0))
        .unwrap()
        .stable_id;
    w.social.record_pair(
        player,
        n.id,
        w.inhabitant_tick(),
        RoleBond::Rival,
        0,
        -25,
        -25,
    );
    let ledger = w.player_cents();
    let other = w.inhabitants().into_iter().find(|r| r.id != n.id).unwrap();
    assert_eq!(w.approach_neighbor(n, Initiative::Notice), None);
    let saved = w.to_binary_serial().unwrap();
    let mut fenced = w.restore_matching_binary(&saved).unwrap();
    for facing in 0..4 {
        let point = plan::offset(n.at.point, facing);
        if point != w.player() {
            fenced.set_resident_presence(StoreyPosition { point, ..n.at }, true);
        }
    }
    assert_eq!(
        fenced.approach_neighbor(n, Initiative::Call),
        Some(Reception::Dismissed {
            stepped_away: false
        })
    );
    assert_eq!(fenced.agent_position(actor), n.at);
    assert!(fenced.listening_to_player().is_none());
    assert_eq!(
        w.approach_neighbor(n, Initiative::Call),
        Some(Reception::Dismissed { stepped_away: true })
    );
    assert!(w.listening_to_player().is_none());
    let after = w.agent_position(actor);
    assert!(w.terrain_step_between(n.at.point, after.point));
    assert!(!w.resident_at(n.at));
    assert!(w.resident_at(after));
    assert_eq!(w.player_cents(), ledger);
    assert!(w.inhabitants().into_iter().any(|r| r == other));
    assert_eq!(w.approach_neighbor(n, Initiative::Call), None);
    let bytes = w.to_binary_serial().unwrap();
    let mut copy = w.restore_matching_binary(&bytes).unwrap();
    assert_eq!(copy.agent_position(actor), after);
    assert_eq!(copy.inhabitants(), w.inhabitants());
    assert!(!plan.is_doorway_tile(after.point));
    // The visitor can follow into the now vacant cell. Repeated presses
    // must not let them shepherd this resident forward a second time.
    let mut followed = w.restore_matching_binary(&bytes).unwrap();
    assert!(followed.restore_position(n.at));
    let again = followed
        .conversation_neighbors()
        .into_iter()
        .find(|p| p.id == n.id)
        .unwrap();
    assert_eq!(
        followed.approach_neighbor(again, Initiative::Call),
        Some(Reception::Dismissed {
            stepped_away: false
        })
    );
    assert_eq!(followed.agent_position(actor), after);
    assert!(followed.listening_to_player().is_none());
    // Their ordinary task timer survives loading. No player interaction
    // survives, and the shift advances in both worlds.
    let start = w.inhabitant_tick();
    for _ in 0..4 {
        w.advance_inhabitants();
        copy.advance_inhabitants();
        assert!(w.listening_to_player().is_none());
        assert_eq!(copy.inhabitants(), w.inhabitants());
        assert_eq!(w.agent_position(actor), after);
    }
    assert_eq!(w.inhabitant_tick(), start + 4);
    assert_eq!(w.agents.kinematics[actor.0 as usize].hold, 0);
}

#[test]
fn offer_transfers_one_carried_meal_to_the_nearby_recipient() {
    let mut world = shop(42, Point::new(73542, -187609));
    world.advance_inhabitants();
    let plan = world.life.plan.clone().unwrap();
    let (bin, stand) = world
        .active_stock()
        .into_iter()
        .find_map(|bin| {
            if !bin.stacks.iter().any(|s| s.item.is_food()) {
                return None;
            }
            let s = plan.stations.iter().find(|s| s.fixture == bin.at.point)?;
            Some((bin, s.stand))
        })
        .unwrap();
    let food = bin.stacks.iter().find(|s| s.item.is_food()).unwrap().item;
    assert!(world.restore_position(plan.key.at(stand)));
    assert!(world.take_item(bin.at, food));
    let recipient = (0..12)
        .find_map(|_| {
            world.advance_inhabitants();
            world.inhabitants().into_iter().find(|r| r.hunger >= 10)
        })
        .unwrap();
    let beside = (0..4)
        .map(|side| plan::offset(recipient.at.point, side))
        .find(|&p| {
            plan.cells.contains(&p)
                && !world.resident_at(plan.key.at(p))
                && world.terrain_step_between(p, recipient.at.point)
                && world.is_walkable(p)
        })
        .unwrap();
    assert!(world.restore_position(plan.key.at(beside)));
    assert!(!world.can_step_between(beside, recipient.at.point));
    assert!(!world.step(
        recipient.at.point.x - beside.x,
        recipient.at.point.y - beside.y
    ));
    assert!(!world.offer_meal(recipient.id, ItemKind::Soap));
    assert!(world.offer_meal(recipient.id, food));
    assert!(!world.offer_meal(recipient.id, food));
    assert!(world.inventory().is_empty());
    assert_eq!(world.meals_eaten(), 0);
    let fed = world
        .inhabitants()
        .into_iter()
        .find(|r| r.id == recipient.id)
        .unwrap();
    assert_eq!(
        (fed.activity, fed.hunger, fed.meals),
        (Activity::Eating, 0, recipient.meals + 1)
    );
    assert_eq!(
        Sandbox::from_json(&world.to_json().unwrap())
            .unwrap()
            .inhabitants(),
        world.inhabitants()
    );
}

#[test]
fn occupied_threshold_cannot_close_and_old_player_overlap_recovers() {
    let mut world = shop(31122026, Point::new(-52345, 100151));
    let access = world.active_shop_access().unwrap().clone();
    let door = access.stockroom_door;
    world.advance_inhabitants();
    let plan = world.life.plan.clone().unwrap();
    let beside = (0..4)
        .map(|f| plan::offset(door, f))
        .find(|&q| {
            plan.cells.contains(&q) && world.is_walkable(q) && !world.resident_at(plan.key.at(q))
        })
        .unwrap();
    assert!(world.restore_position(plan.key.at(beside)));
    assert_eq!(world.interact(door), crate::ActionResult::DoorOpened);
    // Resume the exact moment a worker is crossing an open stockroom door.
    let mut saved: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    saved["life"]["sites"][0]["people"][0]["point"] = serde_json::json!(door);
    let mut loaded = Sandbox::from_json(&saved.to_string()).unwrap();
    assert!(loaded.resident_at(plan.key.at(door)));
    assert_eq!(loaded.interact(door), crate::ActionResult::DoorOccupied);
    assert!(loaded.door_open(door));
    assert!(!loaded.step(door.x - beside.x, door.y - beside.y));
    saved["player"] = serde_json::json!(door);
    let recovered = Sandbox::from_json(&saved.to_string()).unwrap();
    assert_eq!(recovered.player(), door);
    assert!(!recovered.resident_at(plan.key.at(door)));
    let prior = &loaded.inhabitants()[0];
    let moved = &recovered.inhabitants()[0];
    assert_eq!(
        (prior.id, prior.meals, prior.carrying),
        (moved.id, moved.meals, moved.carrying)
    );
    assert!(recovered.terrain_step_between(door, moved.at.point));
    let saved = recovered.to_json().unwrap();
    assert_eq!(
        Sandbox::from_json(&saved).unwrap().to_json().unwrap(),
        saved
    );

    // A resident waiting on a landing blocks a transfer even when their
    // floor is dormant. The snapshot's position index spans all storeys.
    let stairs = *loaded
        .active_storeys()
        .unwrap()
        .stairs
        .iter()
        .find(|s| s.lower.level == 0)
        .unwrap();
    assert!(loaded.restore_position(stairs.upper));
    let mut saved: serde_json::Value = serde_json::from_str(&loaded.to_json().unwrap()).unwrap();
    saved["life"]["sites"][0]["people"][0]["point"] = serde_json::json!(stairs.lower.point);
    let mut loaded = Sandbox::from_json(&saved.to_string()).unwrap();
    assert!(loaded.resident_at(stairs.lower));
    assert!(loaded.stair_destination(false).is_none());
    assert!(!loaded.use_stairs(false));
}

#[test]
fn hungry_bookshop_staff_use_open_aisles_and_cannot_eat_merchandise() {
    let mut world = shop(31122026, Point::new(-52345, 100151));
    let door = world.active_shop_access().unwrap().stockroom_door;
    let remaining = units(&world.active_stock());
    world.advance_inhabitants();
    let layout = world.life.plan.clone().unwrap();
    let floor = world.active_interior().unwrap().floor(0).unwrap();
    let beside = (0..4)
        .map(|s| plan::offset(door, s))
        .find(|&q| {
            layout.cells.contains(&q)
                && matches!(
                    floor.cell(q),
                    Some(worldgen::storeys::FloorCellKind::Room(_))
                )
        })
        .unwrap();
    assert!(!layout.passable(&world, beside, door));
    assert!(world.restore_position(layout.key.at(beside)));
    assert_eq!(world.interact(door), crate::ActionResult::DoorOpened);
    assert!(layout.passable(&world, beside, door));
    assert_eq!(world.interact(door), crate::ActionResult::DoorClosed);
    assert!(!layout.passable(&world, beside, door));
    for _ in 0..45 {
        world.advance_inhabitants();
        assert!(
            world
                .inhabitants()
                .iter()
                .all(|r| r.at.point != door && r.meals == 0)
        );
    }
    let staff = world.inhabitants();
    assert!(staff[0].hunger > 75 && staff[0].jobs > 0);
    assert_eq!(
        units(&world.active_stock()) + staff.iter().filter(|r| r.carrying.is_some()).count() as u32,
        remaining
    );
}

#[test]
fn stock_clerk_returns_parcel_when_customer_fills_counter_during_delivery() {
    let mut world = shop(31122026, Point::new(-52345, 100151));
    let initial = units(&world.active_stock());
    for _ in 0..12 {
        world.advance_inhabitants();
        if world.inhabitants()[1].carrying.is_some() {
            break;
        }
    }
    let clerk = world.inhabitants()[1].clone();
    assert!(clerk.carrying.is_some());
    let layout = world.life.plan.clone().unwrap();
    let bins = world.active_stock();
    let counter = bins
        .iter()
        .find(|c| c.room == worldgen::RoomKind::Retail && c.role == worldgen::PropRole::Counter)
        .unwrap();
    let counter_stand = layout
        .stations
        .iter()
        .find(|s| s.fixture == counter.at.point)
        .unwrap()
        .stand;
    let mut full = false;
    'shelves: for shelf in &bins {
        if shelf.role != worldgen::PropRole::Shelf || shelf.room != worldgen::RoomKind::Retail {
            continue;
        }
        let Some(source) = layout.stations.iter().find(|s| s.fixture == shelf.at.point) else {
            continue;
        };
        for stack in &shelf.stacks {
            for _ in 0..stack.quantity {
                assert!(world.withdraw_stock(
                    layout.key.building,
                    shelf.at,
                    layout.key.at(source.stand),
                    stack.item
                ));
                if !world.deposit_stock(
                    layout.key.building,
                    counter.at,
                    layout.key.at(counter_stand),
                    stack.item,
                ) {
                    assert!(world.deposit_stock(
                        layout.key.building,
                        shelf.at,
                        layout.key.at(source.stand),
                        stack.item
                    ));
                    full = true;
                    break 'shelves;
                }
            }
        }
    }
    assert!(full);
    let mut world = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    for _ in 0..12 {
        world.advance_inhabitants();
    }
    let after = &world.inhabitants()[1];
    assert!(after.carrying.is_none());
    assert_eq!(after.deliveries, clerk.deliveries);
    assert_eq!(units(&world.active_stock()), initial);
}

#[test]
fn opening_a_saved_workshop_stockroom_supplies_the_mechanics_bench() {
    // Original v5 workshop expedition, on its ground-floor stair landing.
    let mut world = Sandbox::new_region_at_version(42, 5, Point::new(62886, -212282)).unwrap();
    let door = Point::new(62893, -212276);
    let bench = |world: &Sandbox| {
        world
            .active_stock()
            .into_iter()
            .find(|c| {
                c.room == worldgen::RoomKind::Workshop && c.role == worldgen::PropRole::Counter
            })
            .unwrap()
    };
    let initial = units(&world.active_stock());
    let tools = bench(&world);
    for _ in 0..16 {
        world.advance_inhabitants();
    }
    assert_eq!(world.inhabitants()[1].occupation, "Stores clerk");
    assert_eq!(world.inhabitants()[1].deliveries, 0);
    assert_eq!(bench(&world), tools);
    let plan = world.life.plan.clone().unwrap();
    let beside = (0..4)
        .map(|f| plan::offset(door, f))
        .find(|&p| {
            plan.cells.contains(&p) && !world.resident_at(plan.key.at(p)) && world.is_walkable(p)
        })
        .unwrap();
    assert!(world.restore_position(plan.key.at(beside)));
    assert_eq!(world.interact(door), crate::ActionResult::DoorOpened);
    assert!(world.restore_position(plan.key.at(Point::new(62886, -212282))));
    for _ in 0..80 {
        world.advance_inhabitants();
    }
    let staff = world.inhabitants();
    assert!(staff[1].deliveries > 0);
    assert_eq!(
        units(&[bench(&world)]),
        units(&[tools]) + staff[1].deliveries
    );
    assert_eq!(
        units(&world.active_stock()) + u32::from(staff[1].carrying.is_some()),
        initial
    );
}

#[test]
fn ordinary_expeditions_replenish_from_their_authored_workshops() {
    let mut team_sizes = BTreeSet::new();
    for seed in [4, 17, 98] {
        let mut world = Sandbox::new(seed);
        let entrance = world.first_outpost();
        let building = world
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|b| b.id == entrance)
            .unwrap();
        let inside = building
            .room_tiles
            .iter()
            .map(|&(p, _)| p)
            .find(|&p| p != entrance && world.is_walkable(p))
            .unwrap();
        assert!(world.restore_position(StoreyPosition {
            point: inside,
            level: 0
        }));
        let initial = units(&world.active_stock());
        for _ in 0..100 {
            world.advance_inhabitants();
        }
        let people = world.inhabitants();
        team_sizes.insert(people.len());
        assert_eq!(
            people[0].interior_use,
            worldgen::furnishing::InteriorUse::Workshop
        );
        if people.len() == 2 {
            assert!(people[1].deliveries > 0, "seed {seed}, {people:?}");
        }
        assert_eq!(
            units(&world.active_stock())
                + people
                    .iter()
                    .map(|p| p.meals + u32::from(p.carrying.is_some()))
                    .sum::<u32>(),
            initial
        );
        let loaded = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
        assert_eq!(people, loaded.inhabitants());
    }
    assert_eq!(team_sizes, BTreeSet::from([1, 2]));
}

#[test]
fn public_reading_rooms_replenish_desks_from_reachable_stacks() {
    let region = RegionalWorld::new(97).unwrap();
    let building = region.civic_sites().first().unwrap().plan();
    let p = building
        .room_tiles
        .iter()
        .filter(|(_, r)| *r == worldgen::RoomKind::Reading)
        .map(|&(p, _)| p)
        .find(|&p| !building.props.iter().any(|s| s.point == p))
        .unwrap();
    let mut world = Sandbox::from_region_at(region, p).unwrap();
    let initial = units(&world.active_stock());
    for _ in 0..150 {
        world.advance_inhabitants();
    }
    let staff = world.inhabitants();
    let archivist = staff.iter().find(|p| p.occupation == "Archivist").unwrap();
    assert_eq!(
        archivist.interior_use,
        worldgen::furnishing::InteriorUse::Reading
    );
    assert!(staff.iter().any(|p| p.deliveries > 0), "{staff:?}");
    assert_eq!(
        units(&world.active_stock())
            + staff
                .iter()
                .map(|p| p.meals + u32::from(p.carrying.is_some()))
                .sum::<u32>(),
        initial
    );
}

#[test]
fn mixed_hotel_staff_work_their_departments_and_keep_their_posts_after_reload() {
    use worldgen::{RoomKind, furnishing::InteriorUse, storeys::FloorCellKind};
    let region = RegionalWorld::new(42).unwrap();
    let building = region.first_hotel().unwrap().plan();
    let floor = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let at = floor
        .cells
        .iter()
        .find(|c| {
            c.kind == FloorCellKind::Room(RoomKind::Meeting)
                && !floor.props.iter().any(|s| s.point == c.point)
        })
        .unwrap()
        .point;
    let stores = worldgen::furnishing::storage_departments(floor, &building.dwellings);
    assert!(stores.values().any(|&use_| use_ != InteriorUse::Retail));
    let mut world = Sandbox::from_region_at(region, at).unwrap();
    let specialty = world.retail_specialty().unwrap();
    let stock = world.active_stock();
    for (&point, use_) in &stores {
        let bin = stock.iter().find(|c| c.at.point == point).unwrap();
        let items = crate::stock::supply_items(use_.supplies(RoomKind::Storage, specialty));
        assert!(bin.stacks.iter().all(|s| items.contains(&s.item)));
    }
    world.advance_inhabitants();
    let people = world.inhabitants();
    for (use_, occupation) in [
        (InteriorUse::Catering, "Cook"),
        (InteriorUse::Meeting, "Coordinator"),
        (InteriorUse::Retail, "Shopkeeper"),
    ] {
        let person = people
            .iter()
            .find(|p| p.interior_use == use_ && p.occupation == occupation)
            .unwrap_or_else(|| panic!("missing {occupation} in {people:?}"));
        let floor = world.active_interior().unwrap().floor(0).unwrap();
        let fixture = floor.props.iter().any(|s| {
            matches!(floor.cell(s.point), Some(FloorCellKind::Room(r)) if InteriorUse::of_fixture(r, s.role) == use_)
                && s.point.x.abs_diff(person.at.point.x) + s.point.y.abs_diff(person.at.point.y) <= 2
        });
        assert!(fixture, "{person:?}");
    }
    let save = world.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&save).unwrap();
    for _ in 0..16 {
        world.advance_inhabitants();
        loaded.advance_inhabitants();
    }
    assert_eq!(world.inhabitants(), loaded.inhabitants());
    assert_eq!(world.active_stock(), loaded.active_stock());

    // The previous roster revision saved exactly two people and derived
    // their jobs from the strongest use. Restore those specific identities.
    let mut older: serde_json::Value = serde_json::from_str(&save).unwrap();
    older.as_object_mut().unwrap().remove("stock");
    let site = &mut older["life"]["sites"][0];
    site["roster"] = 1.into();
    site["people"].as_array_mut().unwrap().truncate(2);
    for person in site["people"].as_array_mut().unwrap() {
        person["meals"] = 0.into();
        person["parcel"] = serde_json::Value::Null;
        person["activity"] = "Waiting".into();
    }
    let previous = Sandbox::from_json(&older.to_string()).unwrap();
    let expected =
        crate::stock::supply_items(InteriorUse::Retail.supplies(RoomKind::Storage, specialty));
    let previous_stock = previous.active_stock();
    for bin in previous_stock
        .iter()
        .filter(|c| c.room == RoomKind::Storage)
    {
        assert!(bin.stacks.iter().all(|s| expected.contains(&s.item)));
    }
    let again = Sandbox::from_json(&previous.to_json().unwrap()).unwrap();
    assert_eq!(again.active_stock(), previous_stock);
    let previous = previous.inhabitants();
    assert_eq!(previous.len(), 2);
    assert_eq!(previous[0].id, people[0].id);
    assert_eq!(previous[1].id, people[1].id);
    assert_eq!(previous[0].occupation, "Shopkeeper");
    assert_eq!(previous[1].occupation, "Stock clerk");
}

#[test]
fn lower_floor_workshop_can_supply_its_bench_across_a_cellar_door() {
    use worldgen::{regional::CELLAR_REGION_GENERATOR_VERSION, storeys::FloorCellKind};
    let region = RegionalWorld::with_version(731, CELLAR_REGION_GENERATOR_VERSION).unwrap();
    let center = region.spawn().chunk();
    let building = (-6..=6)
        .flat_map(|y| (-6..=6).map(move |x| worldgen::ChunkCoord::new(center.x + x, center.y + y)))
        .flat_map(|c| region.buildings_in_chunk(c))
        .find(|b| {
            b.resolved_storeys
                .as_ref()
                .is_some_and(|s| s.floor(-1).is_some())
        })
        .unwrap();
    let storeys = building.resolved_storeys.as_ref().unwrap();
    let stair = storeys.stairs.iter().find(|s| s.lower.level == -1).unwrap();
    let mut world = Sandbox::from_region_at(region, stair.upper.point).unwrap();
    assert!(world.use_stairs(false));
    let floor = storeys.floor(-1).unwrap();
    for c in floor.cells.iter().filter(|c| c.kind == FloorCellKind::Door) {
        let side = (0..4)
            .map(|f| plan::offset(c.point, f))
            .find(|&q| {
                world.is_walkable(q) && matches!(floor.cell(q), Some(FloorCellKind::Room(_)))
            })
            .unwrap();
        assert!(world.restore_position(StoreyPosition {
            level: -1,
            point: side
        }));
        assert_eq!(world.interact(c.point), crate::ActionResult::DoorOpened);
    }
    assert!(world.restore_position(stair.lower));
    let before = units(&world.active_stock());
    for _ in 0..120 {
        world.advance_inhabitants();
    }
    let staff = world.inhabitants();
    assert!(staff.iter().all(|p| p.at.level == -1));
    assert!(staff.iter().any(|p| p.deliveries > 0), "{staff:?}");
    assert_eq!(
        units(&world.active_stock())
            + staff
                .iter()
                .map(|p| p.meals + u32::from(p.carrying.is_some()))
                .sum::<u32>(),
        before
    );
    let restored = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(restored.inhabitants(), staff);
}

#[test]
fn a_visit_and_a_lease_share_one_signed_residential_address() {
    use crate::urban_demographics::DwellingOffer;

    let mut private_stairs = 0;
    for (seed, version) in [(42, 300), (731, 300), (573114, 300), (99173, 215)] {
        let mut leased = Sandbox::new_region_version(seed, version).unwrap();
        let mut visited = Sandbox::new_region_version(seed, version).unwrap();
        leased.populate_regional_living_world(128);
        let mut homes = Vec::new();
        for hh in leased.households() {
            homes.push((hh.building, hh.home, hh.home));
            if let Some((_, bed)) = leased.home_service(
                hh.members[0].agent,
                crate::ai::affordances::AffordanceKind::Bed,
            ) && bed.level != hh.home.level
            {
                homes.push((hh.building, hh.home, bed));
            }
        }
        homes.sort_by_key(|(_, home, at)| home.level == at.level);
        let mut known = Vec::new();
        for (building, home, at) in homes {
            if !visited.teleport_to_storey(at) {
                continue;
            }
            let Some(key) = Address::current(&visited) else {
                continue;
            };
            let offer = DwellingOffer {
                building,
                bedrooms: 2,
                monthly_rent_usd: 600.,
                transect: worldgen::regional::TransectZone::T4GeneralUrban,
                dist_transit_m: 60.,
                dist_school_m: 100.,
                dist_park_m: 80.,
                culture_tag: 0,
            };
            let has_listing = |w: &mut Sandbox| {
                w.listings(std::slice::from_ref(&offer))
                    .iter()
                    .any(|listing| listing.unit.lease.contains(home))
            };
            if !has_listing(&mut visited) {
                continue;
            }
            visited.advance_inhabitants();
            if !visited.life.has_occupants(key) {
                continue;
            }
            assert!(!has_listing(&mut visited));
            assert!(leased.teleport_to_storey(at));
            assert_eq!(Address::current(&leased), Some(key));
            leased.advance_inhabitants();
            assert!(key.leased(&leased));
            assert!(!leased.life.has_occupants(key));
            private_stairs += usize::from(at.level != home.level);
            known.push((building, home, at, key, visited.resident_count_here()));
            if known.len() >= 4 && known.iter().any(|(_, h, p, _, _)| h == p && p.level > 0) {
                break;
            }
        }
        assert!(
            !known.is_empty(),
            "no matching residential rosters for {seed}"
        );
        visited.populate_regional_living_world(160);
        for (building, home, at, key, size) in known {
            assert!(visited.teleport_to_storey(at));
            assert!(!visited.households().iter().any(|h| h.home == home));
            assert_eq!(visited.resident_count_here(), size);
            assert!(
                !key.leased(&visited),
                "duplicate at {seed} {building:?} {home:?}"
            );
        }
    }
    assert!(
        private_stairs > 0,
        "must exercise more than the pantry floor"
    );
}
