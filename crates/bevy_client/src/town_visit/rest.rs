//! Discover an installed bed through the same lease and service registry
//! as a resident. The visit issues movement and ordinary fixture controls.
use super::choose_control;
use sandbox_world::{
    Sandbox,
    agents::AgentId,
    ai::affordances::AffordanceKind,
    routines::PlayerFixtureActionKind as Control,
    stock::{ItemKind, StockContainer},
};
use worldgen::storeys::StoreyPosition;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RestStop {
    pub at: StoreyPosition,
    pub standing: StoreyPosition,
}

impl RestStop {
    pub(crate) fn find(world: &Sandbox, actor: AgentId) -> Option<Self> {
        let (bed, standing) = world.home_service(actor, AffordanceKind::Bed)?;
        Some(Self {
            at: bed.at,
            standing,
        })
    }

    fn installed_in(self, world: &Sandbox, site: worldgen::Point, grid: bool) -> bool {
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return false;
        };
        if let Some(town) = region.active_town_building_at(site, world.pinned_legacy_building())
            && town.door_world == site
        {
            return !grid
                && region.shared_town_interior(town.id).is_some_and(|fx| {
                    fx.beds
                        .iter()
                        .any(|a| a.level == self.at.level && a.point == self.at.point)
                });
        }
        grid && world
            .buildings_in_chunk(site.chunk())
            .into_iter()
            .find(|plan| plan.id == site)
            .is_some_and(|plan| {
                region
                    .floor_fixtures(&plan, self.at.level)
                    .bed_at(self.at.point)
                    .is_some_and(|bed| bed.side.standing() == self.standing)
            })
    }

    /// Sample an occupied row with the ordinary bag controls. Different
    /// seeds should also exercise the far end of the shelf. Selection
    /// neither advances the simulation RNG nor depends on the camera.
    pub(crate) fn wardrobe_item(world: &Sandbox, bin: &StockContainer) -> Option<ItemKind> {
        let row = world.seed().checked_rem(bin.stacks.len() as u64)? as usize;
        Some(bin.stacks[row].item)
    }

    pub(crate) fn wardrobe(self, world: &Sandbox, actor: AgentId) -> Option<StoreyPosition> {
        let home = world.household_of(actor)?;
        let sandbox_world::WorldSource::Region(r) = world.worldgen() else {
            return None;
        };
        let plan = world
            .buildings_in_chunk(home.building.chunk())
            .into_iter()
            .find(|p| p.id == home.building)?;
        let level = self.at.level;
        let stand = r
            .floor_fixtures(&plan, level)
            .bed_at(self.at.point)?
            .overhead?
            .standing();
        world.resident_at_home(actor, stand).then_some(stand)
    }

    pub(crate) fn select(self, world: &mut Sandbox) -> bool {
        if world.agent_position(world.active_protagonist_id()) != self.standing {
            return false;
        }
        choose_control(world, |_, prompt| {
            (prompt.at == self.at && prompt.kind == Control::Bed).then_some(())
        })
        .is_some()
    }
}

pub(super) fn enter(
    world: &mut Sandbox,
    level: Option<u8>,
    grid: bool,
    wardrobe: bool,
) -> Result<(), String> {
    let candidate = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter().map(move |m| (h, m.agent)))
        .filter_map(|(h, id)| {
            let stop = RestStop::find(world, id)?;
            let start = world.agent_position(id);
            if level.is_some_and(|n| stop.at.level != n as i8)
                || !stop.installed_in(world, h.building, grid)
                || !world.resident_at_home(id, start)
                || !world.resident_at_home(id, stop.standing)
                || world.floor_leg(start, stop.standing).is_none()
                || wardrobe && stop.wardrobe(world, id).is_none()
            {
                return None;
            }
            Some((
                (
                    start == stop.standing,
                    start.level == stop.at.level,
                    stop.standing == stop.at,
                    h.size(),
                    crate::manhattan(world.player(), h.home.point),
                    h.id,
                    id.0,
                ),
                id,
                stop,
            ))
        })
        .min_by_key(|r| r.0);
    let Some((_, id, stop)) = candidate else {
        let floor = level.map_or(String::new(), |n| format!(" on floor {n}"));
        let furniture = if wardrobe {
            "bed under a wardrobe"
        } else {
            "bed"
        };
        return Err(format!(
            "No occupied home with an available {furniture}{floor}"
        ));
    };
    world
        .set_active_protagonist(id)
        .map_err(|e| format!("Cannot switch to the resident {e:?}"))?;
    eprintln!(
        "Bed for resident {} from {:?} at {stop:?}",
        id.0,
        world.agent_position(id)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Options,
        assembly_view::{bed_motion, body_contact},
        build_ordinary_expedition,
        town_visit::follow_to,
    };
    use sandbox_world::WORLD_TICK;

    #[test]
    fn a_wardrobe_can_lend_and_recover_a_real_item_before_the_bed_opens() {
        use crate::gameplay::StockTransfer;
        use bevy::math::Vec3Swizzles;
        let mut shared = false;
        let mut separate = false;
        let mut levels = std::collections::BTreeSet::new();
        for (seed, atlas) in [
            (99173, "--classic-atlas"),
            (42, "--classic-atlas"),
            (573114, ""),
        ] {
            let args = format!(
                "--region {atlas} --residents 560 --seed {seed} --visit grid-wardrobe --hour 17 --weather clear"
            );
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned))
                .expect("wardrobe visit");
            let mut exp =
                build_ordinary_expedition(&options).unwrap_or_else(|e| panic!("{seed} {e:?}"));
            let w = &mut exp.world;
            let id = w.active_protagonist_id();
            let start = w.agent_position(id);
            let stop = RestStop::find(w, id).expect("bed");
            let side = stop.wardrobe(w, id).expect("storage");
            follow_to(w, side);
            let bin = |world: &Sandbox| {
                world
                    .stock_within_reach()
                    .into_iter()
                    .find(|b| b.at == stop.at)
            };
            let before = bin(w).expect("wardrobe on the signed side");
            let saved = w.to_binary().expect("save with the shelf fitted");
            let reload = w.restore_matching_binary(&saved).expect("reload shelf");
            assert_eq!(bin(&reload).as_ref(), Some(&before));
            assert_eq!(stop.wardrobe(&reload, id), Some(side));
            let item = RestStop::wardrobe_item(w, &before).expect("furnished storage");
            if side != stop.standing {
                assert!(!stop.select(w));
            }
            assert!(crate::assembly_view::shelf_grip(w, &before, item).is_none());
            assert!(StockTransfer::Take.apply(&mut exp, &before, item));
            let held = exp.shelf_reach.as_mut().expect("reach the overhead shelf");
            assert_eq!(held.before_contact(&exp.world), Some(&before));
            assert_eq!(held.take_touch(&exp.world), None);
            let cycle =
                std::time::Duration::from_secs_f32(crate::explorer_figure::ShelfReach::DURATION);
            exp.world.advance_time(cycle.mul_f32(0.41));
            assert_eq!(held.take_touch(&exp.world), None);
            assert!(held.carried(&exp.world).is_none());
            exp.world.advance_time(cycle.mul_f32(0.07));
            let hand = held.contact(&exp.world).expect("on the shelf");
            assert!(hand.pressing());
            assert!(held.before_contact(&exp.world).is_none());
            let (unit, hand_index, grip) = held
                .carried(&exp.world)
                .expect("the shelf released one article");
            assert!(unit.taking && unit.kind == item);
            assert_eq!(hand_index, hand.arm);
            assert_eq!(grip, 1.);
            let (lift, source) = held.take_touch(&exp.world).expect("one lift");
            assert_eq!(source, hand.grip);
            assert_ne!(lift, crate::footfall_audio::Cue::ShelfToBag);
            assert_eq!(held.take_touch(&exp.world), None);
            let origin = crate::explorer_position(&exp.world) - crate::ground(exp.render_origin);
            let view =
                crate::room_camera::occupied(&exp, origin, None, None).expect("display view");
            let ray = (view.translation - origin - source).xz().normalize();
            let aisle = crate::ground_rel(side.point, stop.at.point)
                .xz()
                .normalize();
            let front = ray.dot(aisle);
            let clear = ray.perp_dot(source.xz()).abs();
            let eye = view.translation - origin;
            let line = eye - source;
            let t = (-source.xz().dot(line.xz()) / line.xz().length_squared()).clamp(0., 1.);
            let high = (source + line * t).y;
            eprintln!("{seed} front {front:.2} shoulder clearance {clear:.3} height {high:.3}");
            assert!(
                front > 0.55 && (clear > 0.265 || high > 1.72),
                "cabinet end or shoulder in front of grip: {seed} {front} {clear} {high}"
            );
            exp.world.advance_time(cycle.mul_f32(0.60));
            assert!(
                exp.shelf_reach
                    .as_ref()
                    .unwrap()
                    .carried(&exp.world)
                    .is_none()
            );
            let linger =
                crate::room_camera::occupied(&exp, origin, Some((view.translation, 0.14)), None)
                    .expect("between items");
            assert!(
                linger.translation.distance(view.translation) < 0.35,
                "cut between transfers"
            );
            let after = bin(&exp.world).expect("shelf still present");
            assert_ne!(before.stacks, after.stacks);
            let mut stale = crate::explorer_figure::ShelfReach::display(
                &exp.world, source, &before, lift, None,
            );
            assert!(StockTransfer::Return.apply(&mut exp, &after, item));
            let returning = exp.shelf_reach.as_mut().expect("reach to put back");
            let w = &mut exp.world;
            assert_eq!(returning.before_contact(w), Some(&after));
            let (unit, arm, _) = returning.carried(w).expect("still held on approach");
            assert!(!unit.taking && unit.kind == item);
            assert_eq!(arm, hand.arm);
            assert_eq!(
                returning
                    .contact(w)
                    .expect("return to the same pocket")
                    .grip,
                source
            );
            w.advance_time(cycle + WORLD_TICK);
            assert!(returning.carried(w).is_none());
            assert!(stale.released(w));
            assert_eq!(stale.take_touch(w), None);
            // Fast-forward over the hold without missing the return.
            let (land, on_shelf) = returning.take_touch(w).expect("one landing");
            assert_eq!(on_shelf, source);
            use crate::footfall_audio::{Cue, ShelfObject};
            if let Some(object) = ShelfObject::for_item(item) {
                assert_eq!(
                    lift,
                    Cue::Handle {
                        object,
                        setting_down: false
                    }
                );
                assert_eq!(
                    land,
                    Cue::Handle {
                        object,
                        setting_down: true
                    }
                );
            } else {
                assert_eq!(land, lift);
            }
            assert_eq!(returning.take_touch(w), None);
            assert_eq!(bin(w).as_ref(), Some(&before));
            follow_to(w, stop.standing);
            if side != stop.standing {
                assert!(bin(w).is_none());
                assert!(!w.take_item(stop.at, item));
            }
            assert!(stop.select(w));
            assert!(w.rest_on_adjacent_bed());
            assert!(w.player_resting_on(stop.at));
            assert!(bin(w).is_none());
            assert!(!w.take_item(stop.at, item));
            w.advance_time(WORLD_TICK);
            assert!(w.leave_bed());
            follow_to(w, side);
            assert_eq!(bin(w).as_ref(), Some(&before));
            follow_to(w, start);
            eprintln!(
                "{seed} bed {stop:?}, shelf {side:?}, returned {item:?} with hand {hand_index}"
            );
            shared |= side == stop.standing;
            separate |= side != stop.standing;
            levels.insert(side.level);
        }
        assert!(shared && separate);
        assert!(levels.len() > 1);
    }

    #[test]
    fn ordinary_bed_use_continues_across_reload_and_releases_both_cells() {
        let mut steps = 0;
        let mut upper = false;
        let mut flights = 0;
        for (seed, visit) in [
            (42, "grid-bed-0"),
            (573114, "grid-bed-1"),
            (99173, "grid-bed --classic-atlas"),
            (42, "grid-bed-6"),
            (573114, "town-bed"),
            (99173, "town-bed-0"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 19 --weather clear");
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp =
                build_ordinary_expedition(&options).unwrap_or_else(|e| panic!("{visit} {e:?}"));
            let w = &mut exp.world;
            let id = w.active_protagonist_id();
            let stop = RestStop::find(w, id).expect("leased bed");
            let grid = visit.starts_with("grid-");
            let start = w.agent_position(id);
            upper |= stop.at.level > 0;
            assert_eq!(grid, w.active_non_grid_building().is_none());
            assert!(stop.installed_in(w, w.household_of(id).unwrap().building, grid));
            assert!(w.resident_at_home(id, stop.standing));
            if start != stop.standing {
                assert!(!stop.select(w));
            }
            let outward = follow_to(w, stop.standing);
            steps += outward.0;
            flights += outward.1;
            assert!(stop.select(w), "{visit} {stop:?}");
            let offer = w.usable_fixture_for(id).unwrap();
            let before = w.agent_needs(id).fatigue;
            let Some(crate::Interaction::Fixture(used)) =
                crate::try_world_interact(&mut exp, None, None)
            else {
                panic!("{visit} {} {stop:?}", exp.status)
            };
            assert!(
                used.accepted && used.at == stop.at && used.kind == Control::Bed,
                "{used:?}"
            );
            let w = &mut exp.world;
            let active = w.agent_fixture_use(id).expect("live sleep");
            assert_eq!(active.at, stop.at);
            assert_eq!(w.agent_needs(id).fatigue, before);
            assert!(!w.start_player_fixture_action(offer).accepted);
            assert!(w.bed_occupied(stop.at) && w.player_resting_on(stop.at));
            assert_eq!(
                w.agent_fixture_use(id).unwrap().remaining_ticks,
                active.total_ticks
            );
            let half = active.total_ticks / 2;
            w.advance_time(WORLD_TICK * u32::from(half));
            let remaining = active.total_ticks - half;
            assert!(body_contact(w).is_some_and(|c| c.sleep && c.current_floor(w)));
            let rest = bed_motion(w, id).unwrap();
            assert_eq!(rest.phase, 1.);
            assert_eq!(rest.entry().is_none(), grid);
            assert!(rest.contact.horizontal().length() > 0.5);
            let saved = w.to_binary().unwrap();
            let mut loaded = w.restore_matching_binary(&saved).unwrap();
            assert_eq!(
                loaded.agent_fixture_use(id).unwrap().remaining_ticks,
                remaining
            );
            assert!(loaded.bed_occupied(stop.at));
            let restored = bed_motion(&loaded, id).unwrap();
            assert_eq!(restored.phase, rest.phase);
            assert_eq!(restored.entry(), rest.entry());
            assert_eq!(loaded.agent_needs(id).fatigue, w.agent_needs(id).fatigue);
            assert!(loaded.leave_bed());
            assert!(loaded.agent_fixture_use(id).is_none() && !loaded.bed_occupied(stop.at));
            assert_eq!(loaded.agent_position(id), stop.standing);

            // The bed shortcut (J) and the interaction above (E) reserve
            // the same fitting. Switching the controlled resident transfers
            // the camera and input, leaving the sleeper and the claim in place.
            assert!(loaded.rest_on_adjacent_bed(), "{visit} {stop:?}");
            assert_eq!(loaded.agent_fixture_use(id).unwrap().at, stop.at);
            assert!(!loaded.rest_on_adjacent_bed());
            let other = loaded
                .households()
                .iter()
                .flat_map(|h| &h.members)
                .map(|m| m.agent)
                .filter(|&a| a != id && loaded.agents.is_alive(a))
                .min_by_key(|&a| {
                    let pos = loaded.agent_position(a);
                    (
                        pos.level.abs_diff(stop.standing.level),
                        crate::manhattan(pos.point, stop.standing.point),
                        a.0,
                    )
                })
                .expect("another resident");
            let population = loaded.total_saved_agent_count();
            let old = AgentId(0);
            let original = w.agent_position(old);
            loaded
                .set_active_protagonist(old)
                .expect("including a deferred former player");
            assert_eq!(loaded.total_saved_agent_count(), population);
            assert_eq!(loaded.agent_position(old), original);
            assert!(loaded.bed_occupied(stop.at));
            if other != old {
                loaded
                    .set_active_protagonist(other)
                    .expect("nearby resident");
            }
            assert!(!loaded.player_resting_on(stop.at));
            assert!(loaded.bed_occupied(stop.at));
            assert_eq!(loaded.agent_fixture_use(id).unwrap().at, stop.at);
            loaded.set_active_protagonist(id).unwrap();
            assert!(loaded.player_resting_on(stop.at));
            assert!(loaded.leave_bed());
            assert!(!loaded.bed_occupied(stop.at));
            assert_eq!(loaded.agent_position(id), stop.standing);

            w.advance_time(WORLD_TICK * u32::from(remaining));
            assert!(w.agent_fixture_use(id).is_none() && !w.bed_occupied(stop.at));
            assert!(bed_motion(w, id).is_none());
            assert!(w.agent_needs(id).fatigue <= before);
            assert_eq!(w.agent_position(id), stop.standing);
            let back = follow_to(w, start);
            assert_eq!(back.1, outward.1);
            steps += back.0;
            if start != stop.standing && grid {
                assert!(!w.start_player_fixture_action(offer).accepted);
            }
            eprintln!("{visit} {seed} {start:?} {stop:?} {outward:?} {back:?}");
            exp.world = loaded;
            check_interruption(&mut exp, stop, half);
        }
        eprintln!("bed journeys {steps} steps and {flights} outward flights");
        assert!(upper && steps > 0 && flights > 0);
    }

    /// Reuse the restored sleeper in each generated room. Physical
    /// departure and release of the claim have different end points.
    fn check_interruption(exp: &mut crate::Expedition, stop: RestStop, half: u16) {
        use crate::{ExplorerLocomotion, assembly_view::GettingUp, perform_explorer_step};
        use bevy::prelude::IVec2;
        let id = exp.world.active_protagonist_id();
        assert!(exp.world.rest_on_adjacent_bed());
        exp.world.advance_time(WORLD_TICK * u32::from(half));
        let pose = bed_motion(&exp.world, id).expect("restored on the same bed");
        let here = stop.standing.point;
        let anchor = crate::explorer_position(&exp.world) - crate::ground(exp.render_origin);
        let body = crate::explorer_figure::PlayerCc0Pose {
            root_offset: pose.contact.horizontal(),
            ..Default::default()
        };
        let view =
            crate::room_camera::occupied(exp, anchor, None, Some(&body)).expect("sleeping view");
        let stride = crate::STEP_SECONDS;
        let mut loco = ExplorerLocomotion::default();
        let step = |exp: &mut crate::Expedition, loco: &mut ExplorerLocomotion, dir| {
            perform_explorer_step(exp, dir, false, Some(loco), IVec2::ZERO, stride, 4.)
        };
        assert!(!step(exp, &mut loco, IVec2::ZERO));
        assert!(exp.getting_up.is_none() && exp.world.bed_occupied(stop.at));
        let dir = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y]
            .into_iter()
            .find(|d| {
                exp.world
                    .can_step_between(here, crate::offset(here, d.x, d.y))
            })
            .expect("a clear way out");
        assert!(step(exp, &mut loco, dir));
        let cell = exp.world.player();
        assert_eq!(cell, crate::offset(here, dir.x, dir.y));
        assert!(!exp.world.bed_occupied(stop.at));
        assert!(exp.world.agent_fixture_use(id).is_none());
        let exit = GettingUp::current(exp).expect("complete the return");
        assert_eq!(
            exit.planted, here,
            "the physical rise stays at the former cell"
        );
        assert_eq!(exit.motion.phase, pose.phase);
        assert_eq!(exit.motion.contact.offset, pose.contact.offset);
        let next =
            crate::room_camera::occupied(exp, anchor, None, Some(&body)).expect("waking view");
        assert!(
            next.translation.distance(view.translation) < 0.002,
            "left the room before the actor at {stop:?}: {view:?} -> {next:?}"
        );
        assert!(
            next.forward().dot(*view.forward()) > 0.999,
            "lost the bed while standing"
        );
        let passage = loco.passage.unwrap();
        let wait = exp.step_cooldown - stride;
        assert!(wait > 0.);
        let mid = 4. + 0.5 * f64::from(wait);
        assert_eq!(passage.offset(cell, mid), Some(-dir.as_vec2()));
        assert_eq!(passage.velocity(cell, mid), None);
        assert!(passage.approaching(cell, mid));
        GettingUp::advance(exp, wait * 0.5);
        let phase = GettingUp::current(exp).unwrap().motion.phase;
        assert!((phase - pose.phase * 0.5).abs() < 0.001);
        GettingUp::advance(exp, wait * 0.5 + 0.001);
        assert!(exp.getting_up.is_none());
        let moving = 4. + f64::from(wait) + 0.5 * f64::from(stride);
        assert!(
            passage
                .offset(cell, moving)
                .unwrap()
                .distance(-0.5 * dir.as_vec2())
                < 0.001
        );
        assert!(passage.velocity(cell, moving).is_some());
    }
}
