//! Bridge the occupants of the actual rendered floor to the living cast.
//! Slots can move on load. Only stable identities cross the presentation
//! boundary. The active protagonist has a separate rig.
use super::{Scene, Section, bedside};
use crate::{
    Expedition,
    assembly_view::{body_contact_for, ground_rel, non_grid::non_grid_floor_y},
    character_cast::{
        LivingResidentCastBridge, ObservedLivingResident, held_prop_for_carried_item,
        living_height_scale,
    },
    explorer_figure::resident_pose,
};
use sandbox_world::{
    agents::{AgentId, FLAG_ALIVE, FLAG_SLEEPING, atomic_code},
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use std::f32::consts::{FRAC_PI_2, PI};
use worldgen::{BuildingKind, Point, storeys::StoreyPosition};

pub(super) fn town(exp: &Expedition, bridge: &mut LivingResidentCastBridge) {
    bridge.active = false;
    bridge.residents.clear();
    bridge.contacts.clear();
    let w = &exp.world;
    if exp.force_exterior {
        return;
    }
    let (Some(b), Some(fx)) = (w.active_non_grid_building(), w.active_non_grid_fixtures()) else {
        return;
    };
    let (level, _) = exp.town_floor_view();
    let floor_y = non_grid_floor_y(w, &b, level);
    project(exp, bridge, None, |_, _, at| {
        (at.level == level && fx.walkable(level, at.point)).then_some(floor_y)
    });
}

/// The scheduled cast owns scripted site positions (including staff too
/// far away for the detailed rig). Add the regional population once, using
/// the same cutaway as the room, and refresh contacts between whole ticks.
pub(super) fn grid(
    exp: &Expedition,
    section: Section,
    kind: BuildingKind,
    scene: &Scene,
    bridge: &mut LivingResidentCastBridge,
    visible: impl Fn(Point) -> bool,
) {
    bridge
        .residents
        .retain(|obs| scene.resident_positions.contains_key(&obs.resident_id));
    bridge.contacts.clear();
    if exp.force_exterior {
        bridge.active = false;
        return;
    }
    let w = &exp.world;
    project(exp, bridge, Some(scene), |id, sid, at| {
        if !super::on_active_floor(w, at)
            || !section.observes(w, at)
            || !visible(at.point)
            || scene.site_people.contains(&sid)
        {
            return None;
        }
        let use_ = w.agent_fixture_use(id);
        if use_.is_some_and(|u| !section.observes(w, u.at))
            || (use_.is_none() && w.household_of(id).is_none())
        {
            return None;
        }
        Some(section.finished(at, kind).y)
    });
}

fn project(
    exp: &Expedition,
    bridge: &mut LivingResidentCastBridge,
    grid: Option<&Scene>,
    place: impl Fn(AgentId, u64, StoreyPosition) -> Option<f32>,
) {
    let w = &exp.world;
    let actors = w.agent_store();
    let controlled = w.active_protagonist_id();
    for (slot, (kin, warm)) in actors.kinematics().iter().zip(actors.warm()).enumerate() {
        if kin.flags & FLAG_ALIVE == 0 || warm.stable_id == 0 {
            continue;
        }
        let id = AgentId(slot as u32);
        let cell = Point::new(kin.pos_x, kin.pos_y);
        if id == controlled {
            continue;
        }
        let at = StoreyPosition {
            point: cell,
            level: kin.level,
        };
        let Some(floor_y) = place(id, warm.stable_id, at) else {
            continue;
        };
        let Some(dna) = actors.dna_or_derive(id) else {
            continue;
        };
        let current_atomic = actors.current_atomic_of(id);
        let sleeping = kin.flags & FLAG_SLEEPING != 0 || current_atomic == atomic_code::SLEEP;
        let mut world_pos = ground_rel(cell, exp.render_origin).with_y(floor_y);
        let mut yaw_rad = PI - FRAC_PI_2 * f32::from(kin.facing);
        let mut posture = if sleeping {
            ActorPosture::SupineBed
        } else {
            ActorPosture::from_atomic_code(current_atomic)
        };
        let carrying_item = warm.carrying_item();
        let mut held_prop = held_prop_for_carried_item(carrying_item, posture);
        let working = w.agent_work_session(id).is_some();
        let scale = living_height_scale(dna.seed);
        if let Some(pose) = resident_pose(w, id, scale, yaw_rad) {
            world_pos += pose.root_offset;
            yaw_rad = pose.root_yaw;
            posture = pose.sim_posture;
            held_prop = ActorHeldProp::None;
            bridge.contacts.insert(warm.stable_id, pose);
        } else if sleeping {
            held_prop = ActorHeldProp::None;
            if let Some(bed) = body_contact_for(w, id).filter(|c| c.sleep) {
                yaw_rad = bed.yaw;
                world_pos +=
                    bedside::at_hips(bed.horizontal().with_y(bed.hips_y()), yaw_rad, scale);
            } else {
                let head = match w.actor_activity_of(id) {
                    sandbox_world::PlayerActivity::BedRest(rest) => rest.head,
                    _ => w
                        .agent_fixture_use(id)
                        .filter(|u| {
                            u.service == sandbox_world::ai::affordances::AffordanceKind::Bed
                        })
                        .map_or(at, |u| u.at),
                };
                if let Some(&surface) = grid.and_then(|s| s.bed_surfaces.get(&head)) {
                    world_pos = ground_rel(head.point, exp.render_origin)
                        .with_y(bedside::cc0_supine_root_y(surface + 0.105, scale));
                } else {
                    world_pos.y = bedside::cc0_supine_root_y(floor_y + 0.125 * scale, scale);
                }
            }
        }
        bridge.residents.push(ObservedLivingResident {
            resident_id: warm.stable_id,
            dna,
            posture,
            held_prop,
            carrying_item,
            sleeping,
            current_atomic,
            work_role_code: w.agent_work_role_code(id),
            world_pos,
            yaw_rad,
            phase_offset_s: (warm.stable_id & 31) as f32 * 0.11,
            visible: true,
            working,
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            is_patient: false,
            wardrobe_override: None,
        });
    }
    let viewer = ground_rel(w.player(), exp.render_origin).with_y(crate::explorer_elevation(w));
    bridge.residents.sort_unstable_by(|a, b| {
        a.world_pos
            .distance_squared(viewer)
            .total_cmp(&b.world_pos.distance_squared(viewer))
            .then(a.resident_id.cmp(&b.resident_id))
    });
    bridge.active = !bridge.residents.is_empty();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::{station_pose, station_pose_for};
    use sandbox_world::{
        WORLD_TICK,
        agents::{AgentKinematic, AgentWarm},
    };

    #[test]
    fn only_workers_on_this_floor_own_their_controls_across_a_rebase_and_power_cut() {
        for (seed, slug) in [
            (42, "town-bakery"),
            (573114, "town-machine-1"),
            (99173, "town-textile"),
        ] {
            let mut w = crate::StartSite::parse(slug).unwrap().start(seed).unwrap();
            w.ensure_player_agent();
            w.set_clock_minute_of_day(10 * 60);
            let p = w.player();
            let prompt = w.player_usable_fixture_at(p).expect("machine");
            let level = w.player_level();
            let door = w.active_non_grid_fixtures().unwrap().door;
            let sid = seed + 90_000;
            let occupant = |level, stable_id| {
                (
                    AgentKinematic {
                        pos_x: p.x,
                        pos_y: p.y,
                        level,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id,
                        age_years: 31,
                        ..Default::default()
                    },
                )
            };
            assert!(
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .any(|(dx, dz)| {
                        let to = Point::new(p.x + dx, p.y + dz);
                        to != door
                            && w.active_non_grid_fixtures()
                                .unwrap()
                                .allows_step(level, p, to)
                            && w.step(dx, dz)
                    })
            );
            let (k, warm) = occupant(level, sid);
            let operator = w.agents.spawn(k, warm).unwrap();
            if level > 0 {
                let (k, warm) = occupant(0, sid + 1);
                w.agents.spawn(k, warm).unwrap();
            }
            let job = w.start_fixture_action(operator, prompt);
            assert!(job.accepted, "{slug} {job:?}");
            w.advance_time(WORLD_TICK * 2);
            assert!(station_pose(&w).is_none());
            let contact = station_pose_for(&w, operator).unwrap();
            let mut exp = Expedition::test_instance(w);
            let mut cast = LivingResidentCastBridge::default();
            let mut last = None;
            for shift in [(0, 0), (48, -96)] {
                let base = p.chunk().origin();
                exp.render_origin = Point::new(base.x + shift.0, base.y + shift.1);
                town(&exp, &mut cast);
                assert!(cast.active);
                assert_eq!(cast.residents.len(), 1);
                assert_eq!(cast.contacts.len(), 1);
                let obs = &cast.residents[0];
                assert_eq!(obs.resident_id, sid);
                assert!(obs.working);
                assert_eq!(obs.posture, ActorPosture::OperateMachine);
                assert_eq!(obs.held_prop, ActorHeldProp::None);
                assert!(cast.contacts[&sid].root_offset.distance(contact.feet) < 0.0001);
                let local = obs.world_pos - ground_rel(p, exp.render_origin);
                let reference = *last.get_or_insert(local);
                assert!(reference.distance(local) < 0.0001);
                assert!(local.with_y(0.).distance(contact.feet) < 0.0001);
                assert!((obs.yaw_rad - contact.yaw).cos() > 0.9999);
            }
            exp.world.set_district_power(Some(door), false);
            exp.world.advance_time(WORLD_TICK);
            town(&exp, &mut cast);
            assert!(cast.contacts.is_empty());
            exp.force_exterior = true;
            town(&exp, &mut cast);
            assert!(!cast.active && cast.residents.is_empty());
        }
    }

    #[test]
    fn a_housemate_keeps_the_controls_when_the_player_switches_and_rebases() {
        use crate::{Options, build_ordinary_expedition, town_visit::breakfast::follow};
        use sandbox_world::{PlayerFixtureActionKind as Action, ai::affordances::AffordanceKind};
        let (mut ground, mut upper) = (false, false);
        for (seed, extra) in [(42, ""), (573114, ""), (99173, "--classic-atlas")] {
            let args = format!(
                "--region --visit grid-toilet --seed {seed} --hour 7 --weather clear {extra}"
            );
            let opts = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = build_ordinary_expedition(&opts).expect("grid neighbourhood");
            let w = &mut exp.world;
            let (id, viewer, building, at, stand) = w
                .households()
                .iter()
                .filter_map(|h| {
                    let id = h.members.first()?.agent;
                    let viewer = h.members.get(1)?.agent;
                    let (ad, at) = w.home_service(id, AffordanceKind::Vanity)?;
                    let p = w.agent_position(viewer);
                    (p.level == at.level
                        && at != p
                        && ad.standing() == Some(at)
                        && w.building_has_water(h.building)
                        && w.local_actor_path(id, at.point).is_some())
                    .then_some((id, viewer, h.building, ad.at, at))
                })
                .max_by_key(|t| {
                    (
                        !ground && t.4.level == 0,
                        !upper && t.4.level > 0,
                        t.4.level,
                    )
                })
                .expect("a shared home with a mounted basin");
            ground |= stand.level == 0;
            upper |= stand.level > 0;
            let sid = w.agents.get_warm(id).unwrap().stable_id;
            let observer = w.agents.get_warm(viewer).unwrap().stable_id;
            if w.active_protagonist_id() != id {
                w.set_active_protagonist(id).unwrap();
            }
            for next in w.local_actor_path(id, stand.point).unwrap() {
                assert!(follow(w, next));
            }
            let mut clothes = w.agents.apparel_of(id);
            clothes.soil_01 = 0.8;
            w.agents.set_apparel(id, clothes);
            let mut p = w.usable_fixture_for(id).expect("control");
            for _ in 0..12 {
                if p.at == at && p.kind == Action::LaundryWash {
                    break;
                }
                p = w.cycle_player_fixture().unwrap();
            }
            assert_eq!((p.at, p.kind), (at, Action::LaundryWash));
            assert!(w.start_fixture_action(id, p).accepted);
            w.advance_time(WORLD_TICK * 3);
            let pad = crate::explorer_position(w).y;
            let claimed = station_pose(w).expect("gripping the cloth");
            w.set_active_protagonist(viewer)
                .expect("observe the same household");
            assert_eq!(w.active_building_plan().unwrap().id, building);
            let kind = w.active_building_kind().unwrap();
            let mut cast = LivingResidentCastBridge::default();
            let mut scene = Scene::default();
            for shift in [(0, 0), (48, -96)] {
                let base = stand.point.chunk().origin();
                exp.render_origin = Point::new(base.x + shift.0, base.y + shift.1);
                let section = Section::active(&exp.world, exp.render_origin, None, None)
                    .expect("visible floor");
                for _ in 0..2 {
                    grid(&exp, section, kind, &scene, &mut cast, |_| true);
                }
                assert!(cast.active);
                assert!(!cast.residents.iter().any(|o| o.resident_id == observer));
                let mut people = cast.residents.iter().filter(|o| o.resident_id == sid);
                let subject = people.next().expect("operator seen by housemate");
                assert!(people.next().is_none());
                assert_eq!(subject.posture, ActorPosture::WashHands);
                assert_eq!(subject.held_prop, ActorHeldProp::None);
                let mount = section.finished(at, kind);
                let deck = section.base(at, kind);
                assert!((mount.y - pad).abs() < 0.0001);
                assert!(
                    (mount.y - deck.y - crate::assembly_view::room_floors::FINISH_HEIGHT).abs()
                        < 0.0001
                );
                let cell = ground_rel(stand.point, exp.render_origin).with_y(pad);
                let target = cell + claimed.feet;
                assert!(
                    subject.world_pos.distance(target) < 0.001,
                    "v{} {seed} at {stand:?}, expected {target:?}, found {:?}",
                    exp.world.generation_version(),
                    subject.world_pos
                );
                assert!(cast.contacts.contains_key(&sid));
                let layer = Section {
                    level: section.level + 1,
                    ..section
                };
                grid(&exp, layer, kind, &scene, &mut cast, |_| true);
                assert!(!cast.contacts.contains_key(&sid));
                grid(&exp, section, kind, &scene, &mut cast, |q| q != stand.point);
                assert!(!cast.contacts.contains_key(&sid));
                scene.site_people.insert(sid);
                grid(&exp, section, kind, &scene, &mut cast, |_| true);
                assert!(!cast.residents.iter().any(|o| o.resident_id == sid));
                scene.site_people.clear();
            }
            exp.world.set_district_water(Some(building), false);
            let section = Section::active(&exp.world, exp.render_origin, None, None).unwrap();
            grid(&exp, section, kind, &scene, &mut cast, |_| true);
            assert!(!cast.contacts.contains_key(&sid));
            assert!(cast.residents.iter().any(|o| o.resident_id == sid));
            eprintln!(
                "v{} {seed} hand-washing on floor {} observed by a second household member",
                exp.world.generation_version(),
                stand.level
            );
        }
        assert!(ground && upper);
    }
}
