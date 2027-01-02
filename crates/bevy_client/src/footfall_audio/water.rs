//! The valve follows the same claim as the jet. Fixed-duration pieces
//! overlap at equal power so slowing the simulation needn't restart the tap.
use super::{Cue, Expedition, SpatialInteractionCue, foley::SectionClock};
use bevy::prelude::Vec3;
use sandbox_world::{
    agents::AgentId,
    routines::{
        FixtureUse, WashOutlet,
        atomic::{AtomicKind, ShowerPhase},
    },
};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wash {
    Undress,
    Dress,
    ShowerOn,
    SprayA,
    SprayB,
    ShowerOff,
    TapOn,
    StreamA,
    StreamB,
    TapOff,
    BareA,
    BareB,
    DampA,
    DampB,
}

impl Wash {
    pub(super) const ALL: [Self; 14] = [
        Self::Undress,
        Self::Dress,
        Self::ShowerOn,
        Self::SprayA,
        Self::SprayB,
        Self::ShowerOff,
        Self::TapOn,
        Self::StreamA,
        Self::StreamB,
        Self::TapOff,
        Self::BareA,
        Self::BareB,
        Self::DampA,
        Self::DampB,
    ];
}

struct Stream {
    fixture: StoreyPosition,
    outlet: WashOutlet,
    clock: SectionClock,
    second: bool,
    hands: Option<(AtomicKind, f32)>,
}

impl Stream {
    // The hand motion advances with the actor, while the water runs in real
    // time. A load after the first stroke must not replay the pump.
    fn scrub(&mut self, user: FixtureUse, soap: impl FnOnce() -> bool) -> Option<Cue> {
        if self.outlet != WashOutlet::Basin {
            return None;
        }
        let phase = user.timing.fraction();
        let (activity, before) = self.hands.replace((user.activity, phase))?;
        if activity != user.activity || before >= 0.14 || !(0.14..0.55).contains(&phase) {
            return None;
        }
        match activity {
            AtomicKind::WashHands if soap() => Some(Cue::SoapLatherBubbles),
            AtomicKind::BrushTeeth => Some(Cue::BrushTeeth),
            _ => None,
        }
    }
}

/// A signed crossing can be resumed halfway through either leg. Remember
/// only the most recent timing sample and the operator-local landings.
struct Crossing {
    at: StoreyPosition,
    sampled: f32,
    strikes: Option<[(f32, Vec3); 4]>,
}

impl Crossing {
    fn strike(&mut self, elapsed: f32) -> Option<(Wash, Vec3)> {
        let last = std::mem::replace(&mut self.sampled, elapsed);
        if !(0.0..=0.24).contains(&(elapsed - last)) {
            return None;
        }
        let variants = [Wash::BareA, Wash::BareB, Wash::DampA, Wash::DampB];
        self.strikes?
            .into_iter()
            .zip(variants)
            .find_map(|((time, point), cue)| {
                (last < time && elapsed >= time).then_some((cue, point))
            })
    }
}

#[derive(Default)]
pub(super) struct Listener {
    owner: Option<(AgentId, u64)>,
    phase: Option<ShowerPhase>,
    stream: Option<Stream>,
    source: Option<(Point, Vec3)>,
    crossing: Option<Crossing>,
}

impl Listener {
    pub(super) fn listen(
        &mut self,
        expedition: &Expedition,
        action: Option<FixtureUse>,
        now: f64,
        out: &mut Vec<SpatialInteractionCue>,
    ) {
        out.extend(self.valve(expedition, action, now));
        if let Some(user) = action
            && let Some(stream) = &mut self.stream
            && let Some(cue) = stream.scrub(user, || expedition.world.can_lather(user))
            && let Some((origin, point)) = self.source
        {
            out.push(SpatialInteractionCue {
                cue,
                world_pos: crate::ground_rel(origin, expedition.render_origin) + point,
                enclosure: Some(0.74),
                transmission: 1.,
            });
        }
    }

    fn valve(
        &mut self,
        expedition: &Expedition,
        action: Option<FixtureUse>,
        now: f64,
    ) -> Option<SpatialInteractionCue> {
        let world = &expedition.world;
        let id = world.active_protagonist_id();
        let valve = self.advance((id, expedition.view_restore_epoch), action, now);
        if let Some(user) = action.filter(|u| u.shower_phase().is_some()) {
            let elapsed = user.timing.fraction()
                * f32::from(user.total_ticks)
                * sandbox_world::WORLD_TICK.as_secs_f32();
            if let Some(crossing) = self.crossing.as_mut().filter(|c| c.at == user.at) {
                if let Some((cue, foot)) = crossing.strike(elapsed)
                    && valve.is_none()
                {
                    // Do not move the sound of an open valve to a wet foot.
                    return Some(SpatialInteractionCue {
                        cue: Cue::Wash(cue),
                        world_pos: crate::ground_rel(world.player(), expedition.render_origin)
                            + foot,
                        enclosure: Some(0.74),
                        transmission: 1.,
                    });
                }
            } else {
                self.crossing = Some(Crossing {
                    at: user.at,
                    sampled: elapsed,
                    strikes: crate::assembly_view::station_pose(world)
                        .and_then(crate::explorer_figure::tray_contacts),
                });
            }
        } else {
            self.crossing = None;
        }
        let cue = valve?;

        // Station targets are local to the actor's signed cell. Retain the
        // emitter after supply loss, but always refresh the render origin.
        let player = world.player();
        let nozzle = self.source.is_none() || matches!(cue, Wash::ShowerOn | Wash::TapOn);
        if matches!(cue, Wash::Undress | Wash::Dress) {
            self.source = Some((player, Vec3::Y * 1.12));
        } else if nozzle {
            let offset = if let Some(pose) = crate::assembly_view::station_pose(world) {
                pose.spray_center
                    .unwrap_or_else(|| pose.hands[0].midpoint(pose.hands[1]))
            } else {
                let user = action?;
                let height = if user.running_water() == Some(WashOutlet::Shower) {
                    2.0
                } else {
                    0.9
                };
                crate::ground_rel(user.at.point, player) + Vec3::Y * height
            };
            self.source = Some((player, offset));
        }
        let (origin, point) = self.source?;
        Some(SpatialInteractionCue {
            cue: Cue::Wash(cue),
            world_pos: crate::ground_rel(origin, expedition.render_origin) + point,
            enclosure: Some(0.74),
            transmission: 1.,
        })
    }

    fn advance(
        &mut self,
        owner: (AgentId, u64),
        action: Option<FixtureUse>,
        now: f64,
    ) -> Option<Wash> {
        let changed = self.owner.replace(owner) != Some(owner);
        if changed {
            self.phase = None;
            self.stream = None;
            self.source = None;
            self.crossing = None;
        }

        let phase = action.and_then(FixtureUse::shower_phase);
        let previous = std::mem::replace(&mut self.phase, phase);
        let Some((user, outlet)) = action.and_then(|u| u.running_water().map(|o| (u, o))) else {
            if let Some(old) = self.stream.take() {
                return Some(match old.outlet {
                    WashOutlet::Shower => Wash::ShowerOff,
                    WashOutlet::Basin => Wash::TapOff,
                });
            }
            if phase == previous || changed {
                return None;
            }
            return match phase? {
                ShowerPhase::Undressing => Some(Wash::Undress),
                ShowerPhase::Dressing => Some(Wash::Dress),
                _ => None,
            };
        };

        let Some(active) = self
            .stream
            .as_mut()
            .filter(|s| s.fixture == user.at && s.outlet == outlet)
        else {
            // Loading mid-rinse resumes the water without replaying the
            // opening click or the start of the change of clothes.
            self.stream = Some(Stream {
                fixture: user.at,
                outlet,
                clock: SectionClock::started(now),
                second: changed,
                hands: None,
            });
            return Some(match (outlet, changed) {
                (WashOutlet::Shower, false) => Wash::ShowerOn,
                (WashOutlet::Basin, false) => Wash::TapOn,
                (WashOutlet::Shower, true) => Wash::SprayA,
                (WashOutlet::Basin, true) => Wash::StreamA,
            });
        };
        if !active.clock.due(now) {
            return None;
        }
        let second = active.second;
        active.second = !second;
        Some(match (outlet, second) {
            (WashOutlet::Shower, false) => Wash::SprayA,
            (WashOutlet::Shower, true) => Wash::SprayB,
            (WashOutlet::Basin, false) => Wash::StreamA,
            (WashOutlet::Basin, true) => Wash::StreamB,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::{ai::affordances::AffordanceKind, routines::atomic::ActionTime};
    use std::time::Duration;
    use worldgen::Point;

    fn claim(ms: u64) -> FixtureUse {
        let point = Point::new(-23, 45);
        FixtureUse {
            actor: AgentId(3),
            at: StoreyPosition { point, level: 6 },
            site: point,
            service: AffordanceKind::Shower,
            activity: AtomicKind::TakeShower,
            total_ticks: 8,
            remaining_ticks: 1,
            timing: ActionTime {
                elapsed: Duration::from_millis(ms),
                remaining: Duration::from_millis(5_200 - ms),
            },
        }
    }

    #[test]
    fn shower_has_one_change_and_one_valve_cycle_at_every_refresh_rate() {
        for hz in [15, 30, 60, 144, 240] {
            let mut listener = Listener::default();
            let owner = (AgentId(3), 0);
            assert_eq!(listener.advance(owner, None, 0.), None);
            let played: Vec<_> = (0..=hz * 6)
                .filter_map(|i| {
                    let now = f64::from(i) / f64::from(hz);
                    let ms = (now * 1000.) as u64;
                    let user = (ms < 5200).then(|| claim(ms));
                    let cue = listener.advance(owner, user, now)?;
                    if matches!(cue, Wash::SprayA | Wash::SprayB | Wash::ShowerOn) {
                        assert_eq!(
                            user.and_then(FixtureUse::shower_phase),
                            Some(ShowerPhase::Rinsing)
                        );
                    }
                    Some(cue)
                })
                .collect();
            assert_eq!(
                played,
                [
                    Wash::Undress,
                    Wash::ShowerOn,
                    Wash::SprayA,
                    Wash::SprayB,
                    Wash::SprayA,
                    Wash::SprayB,
                    Wash::ShowerOff,
                    Wash::Dress
                ],
                "at {hz} Hz"
            );
        }
    }
    #[test]
    fn the_first_wet_stroke_follows_progress_even_while_the_tap_loops() {
        for (activity, stocked, expected) in [
            (AtomicKind::WashHands, true, Some(Cue::SoapLatherBubbles)),
            (AtomicKind::WashHands, false, None),
            (AtomicKind::BrushTeeth, false, Some(Cue::BrushTeeth)),
            (AtomicKind::DrinkWater, true, None),
        ] {
            let mut listener = Listener::default();
            let mut strikes = Vec::new();
            for (i, ms) in [0, 200, 200, 850, 850, 1050, 2000, 3400]
                .into_iter()
                .enumerate()
            {
                let mut user = claim(ms);
                user.service = AffordanceKind::Vanity;
                user.activity = activity;
                let epoch = u64::from(i >= 6);
                listener.advance((user.actor, epoch), Some(user), i as f64);
                strikes.extend(
                    listener
                        .stream
                        .as_mut()
                        .expect("tap")
                        .scrub(user, || stocked),
                );
            }
            assert_eq!(strikes, expected.into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn only_a_crossed_rim_sounds_and_a_reload_skips_old_contacts() {
        use crate::assembly_view::{StationPose, StationTask};
        use crate::explorer_figure::tray_contacts;
        let pose = StationPose {
            task: StationTask::Shower,
            feet: Vec3::new(0.12, 0.094, -0.965),
            cell: Vec3::ZERO,
            approach: Vec3::ZERO,
            hands: [Vec3::ZERO; 2],
            spray_center: None,
            hob: None,
            sill: Some(Vec3::new(0.295, 0.428, 0.46)),
            yaw: 0.,
            elapsed: 0.,
            remaining: 5.2,
        };
        let flat = StationPose { sill: None, ..pose };
        assert!(tray_contacts(flat).is_none());
        let strikes = tray_contacts(pose);
        let emit = |start, hz| {
            let mut c = Crossing {
                at: claim(0).at,
                sampled: start,
                strikes,
            };
            (0..=hz * 6)
                .filter_map(|i| c.strike(start + i as f32 / hz as f32))
                .map(|(cue, foot)| (cue, foot.y > 0.))
                .collect::<Vec<_>>()
        };
        for hz in [15, 30, 60, 144, 240] {
            let all = emit(0., hz);
            assert_eq!(
                all,
                [
                    (Wash::BareA, true),
                    (Wash::BareB, true),
                    (Wash::DampA, false),
                    (Wash::DampB, false),
                ]
            );
            assert_eq!(emit(2.6, hz), all[2..]);
        }
        let mut c = Crossing {
            at: claim(0).at,
            sampled: 0.,
            strikes,
        };
        assert_eq!(c.strike(2.6), None, "stalled frame");
    }

    #[test]
    fn restoring_a_wet_claim_resumes_flow_and_losing_supply_ends_it_once() {
        let mut listener = Listener::default();
        let actor = AgentId(3);
        for (outlet, first, last) in [
            (WashOutlet::Shower, Wash::SprayA, Wash::ShowerOff),
            (WashOutlet::Basin, Wash::StreamA, Wash::TapOff),
        ] {
            let mut user = claim(2400);
            if outlet == WashOutlet::Basin {
                user.activity = AtomicKind::WashHands;
                user.service = AffordanceKind::Vanity;
            }
            let key = (actor, outlet as u64 + 1);
            assert_eq!(listener.advance(key, Some(user), 0.), Some(first));
            assert!(listener.advance(key, Some(user), 2.9).is_some());
            assert_eq!(listener.advance(key, Some(user), 2.91), None);
            assert_eq!(listener.advance(key, None, 3.), Some(last));
            assert_eq!(listener.advance(key, None, 4.), None);
        }
    }
}
