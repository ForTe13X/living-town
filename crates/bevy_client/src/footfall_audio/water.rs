//! The valve follows the same claim as the jet. Fixed-duration pieces
//! overlap at equal power so slowing the simulation needn't restart the tap.
use super::{Cue, Expedition, SpatialInteractionCue, foley::SectionClock};
use bevy::prelude::Vec3;
use sandbox_world::{
    agents::AgentId,
    routines::{FixtureUse, WashOutlet, atomic::ShowerPhase},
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
}

impl Wash {
    pub(super) const ALL: [Self; 10] = [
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
    ];
}

struct Stream {
    fixture: StoreyPosition,
    outlet: WashOutlet,
    clock: SectionClock,
    second: bool,
}

#[derive(Default)]
pub(super) struct Listener {
    owner: Option<(AgentId, u64)>,
    phase: Option<ShowerPhase>,
    stream: Option<Stream>,
    source: Option<(Point, Vec3)>,
}

impl Listener {
    pub(super) fn listen(
        &mut self,
        expedition: &Expedition,
        action: Option<FixtureUse>,
        now: f64,
    ) -> Option<SpatialInteractionCue> {
        let world = &expedition.world;
        let id = world.active_protagonist_id();
        let cue = self.advance((id, expedition.view_restore_epoch), action, now)?;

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
    use sandbox_world::{
        ai::affordances::AffordanceKind,
        routines::atomic::{ActionTime, AtomicKind},
    };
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
