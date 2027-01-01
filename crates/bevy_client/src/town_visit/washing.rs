//! Discover a washroom from the same services a household uses. The visit
//! starts at a resident's actual position. Nothing is installed or reserved.
mod public;

use super::choose_control;
use sandbox_world::{
    Sandbox, agents::AgentId, ai::affordances::AffordanceKind,
    routines::PlayerFixtureActionKind as Control,
};
use worldgen::{furnishing::service::WashFitting, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WashVisit {
    Toilet,
    Basin,
    Suite,
    Shower,
    Rinse,
    Bath,
    Laundry,
    PublicBasin,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WashStop {
    pub site: worldgen::Point,
    pub at: StoreyPosition,
    pub standing: StoreyPosition,
    pub action: Control,
    pub fitting: WashFitting,
}

impl WashStop {
    pub(crate) fn select(self, world: &mut Sandbox) -> bool {
        choose_control(world, |_, p| {
            (p.building == self.site && p.at == self.at && p.kind == self.action).then_some(())
        })
        .is_some()
    }
}

impl WashVisit {
    pub(super) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "toilet" => Self::Toilet,
            "basin" => Self::Basin,
            "suite" => Self::Suite,
            "shower" => Self::Shower,
            "rinse" => Self::Rinse,
            "laundry" => Self::Laundry,
            "bath" => Self::Bath,
            _ => return None,
        })
    }

    pub(crate) fn stops(self, world: &Sandbox, actor: AgentId) -> Option<Vec<WashStop>> {
        use AffordanceKind as A;
        let service = |kind, action| {
            let (ad, standing) = world.home_service(actor, kind)?;
            if ad.destination() != standing {
                return None;
            }
            let fitting = world.installed_wash_fitting(ad)?;
            Some(WashStop {
                site: ad.building,
                at: ad.at,
                standing,
                action,
                fitting,
            })
        };
        let sink = || service(A::Vanity, Control::Vanity);
        match self {
            Self::PublicBasin => Some(vec![public::discover(world, Some(actor))?.1]),
            Self::Toilet | Self::Suite => {
                let wc = service(A::Toilet, Control::Toilet)?;
                let basin = sink()?;
                let shared = wc.fitting == WashFitting::Combined && wc.at == basin.at;
                (shared == (self == Self::Suite)).then_some(vec![wc, basin])
            }
            Self::Laundry => {
                let worn = world.agents.apparel_of(actor);
                worn.washable(world.agents.conditions_of(actor))
                    .then_some(vec![service(A::Vanity, Control::LaundryWash)?])
            }
            Self::Basin => Some(vec![sink()?]),
            Self::Rinse => {
                let tap = sink()?;
                let spray = service(A::Shower, Control::Shower)?;
                (spray.fitting == WashFitting::RinseRail
                    && spray.at == tap.at
                    && spray.standing == tap.standing)
                    .then_some(vec![tap, spray])
            }
            Self::Bath | Self::Shower => {
                let wash = service(A::Shower, Control::Shower)?;
                matches!(
                    (self, wash.fitting),
                    (Self::Bath, WashFitting::Tub { .. }) | (Self::Shower, WashFitting::Shower)
                )
                .then_some(vec![wash])
            }
        }
    }
}

pub(crate) fn enter_wash(
    world: &mut Sandbox,
    kind: WashVisit,
    level: Option<u8>,
    grid: bool,
) -> Result<(), String> {
    if kind == WashVisit::PublicBasin {
        return public::enter(world);
    }
    let candidate = world
        .households()
        .iter()
        .filter(|h| level.is_none_or(|n| h.home.level == n as i8))
        .filter(|h| world.building_has_water(h.building))
        .filter_map(|h| {
            let id = h.members.first()?.agent;
            if world.agent_position(id).level != h.home.level {
                return None;
            }
            let route = kind.stops(world, id)?;
            if (route.first()?.at != route.first()?.standing) != grid {
                return None;
            }
            Some((
                (
                    kind == WashVisit::Laundry && h.size() < 2,
                    h.size(),
                    crate::manhattan(world.player(), h.home.point),
                    h.id,
                ),
                id,
                route,
            ))
        })
        .min_by_key(|r| r.0);
    let Some((_, id, route)) = candidate else {
        let floor = level.map_or(String::new(), |n| format!(" on floor {n}"));
        return Err(format!(
            "No occupied home with available {kind:?} plumbing{floor}"
        ));
    };
    world
        .set_active_protagonist(id)
        .map_err(|e| format!("Cannot switch to the resident {e:?}"))?;
    eprintln!(
        "Washroom for resident {} on floor {} at {route:?}",
        id.0,
        world.player_level()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Options,
        assembly_view::{StationTask, body_contact, station_pose},
        build_ordinary_expedition,
        town_visit::breakfast::follow,
    };
    use sandbox_world::WORLD_TICK;

    #[test]
    fn residents_walk_to_fitted_controls_and_leave_every_contact() {
        let mut walked = 0;
        let mut levels = [false; 2];
        for (seed, visit) in [
            (42, "grid-suite"),
            (573114, "grid-rinse"),
            (42, "grid-rinse-0"),
            (99173, "grid-rinse --classic-atlas"),
            (573114, "grid-bath-3"),
            (99173, "grid-shower"),
            (42, "grid-toilet-0"),
            (42, "grid-laundry-0"),
            (573114, "grid-laundry-3"),
            (99173, "grid-laundry --classic-atlas"),
            (573114, "town-laundry"),
            (42, "town-shower"),
            (99173, "town-toilet"),
            (99173, "grid-bath --classic-atlas"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let (kind, floor, grid) = match options.visit {
                Some(crate::StartSite::GridHome(crate::HomeVisit::Wash(kind), floor)) => {
                    (kind, floor, true)
                }
                Some(crate::StartSite::TownHome(crate::HomeVisit::Wash(kind), floor)) => {
                    (kind, floor, false)
                }
                _ => panic!("unexpected visit {visit}"),
            };
            let mut exp = build_ordinary_expedition(&options).expect("occupied home");
            let id = exp.world.active_protagonist_id();
            let start = exp.world.agent_position(id);
            assert_ne!(id, AgentId(0));
            assert!(floor.is_none_or(|n| start.level == n as i8));
            levels[usize::from(start.level > 0)] = true;
            let site = exp.world.household_of(id).unwrap().building;
            let stops = kind.stops(&exp.world, id).unwrap();
            if stops.len() == 2 {
                assert_eq!(
                    stops[0].at == stops[1].at,
                    matches!(kind, WashVisit::Suite | WashVisit::Rinse)
                );
            }
            for stop in stops {
                let w = &mut exp.world;
                assert_eq!(stop.standing != stop.at, grid);
                let washes = w.agent_routine(id).unwrap().laundry_washes_completed;
                let mut approach = None;
                for next in w.local_actor_path(id, stop.standing.point).unwrap() {
                    let from = w.player();
                    assert!(follow(w, next), "{seed} {visit} {next:?}");
                    approach = crate::foot_travel::Passage::begin(
                        None,
                        from,
                        w.player(),
                        bevy::prelude::IVec2::ZERO,
                        0.70,
                        0.70,
                        1.,
                    );
                    w.advance_time(WORLD_TICK);
                    walked += 1;
                }
                assert_eq!(w.agent_position(id), stop.standing);
                assert!(stop.select(w), "{seed} {stop:?}");
                let action = if let Some(mut step) = approach {
                    let before = exp.sounds.len();
                    assert!(step.approaching(exp.world.player(), 1.));
                    assert!(matches!(
                        crate::interact_on_foot(&mut exp, None, None, Some(&mut step)),
                        Some(crate::Interaction::Other)
                    ));
                    // The tile is reserved immediately. Keep the action,
                    // contact and foley off through the last stride.
                    for t in [1., 1.35, 1.7, 1.94] {
                        assert!(step.finish(&mut exp, t, None).is_none());
                        assert!(exp.world.agent_fixture_use(id).is_none());
                        assert!(station_pose(&exp.world).is_none());
                        assert_eq!(exp.sounds.len(), before);
                    }
                    let offer = exp.world.player_usable_fixture_at(stop.standing.point);
                    if exp
                        .world
                        .cycle_player_fixture()
                        .is_some_and(|next| Some(next) != offer)
                    {
                        let mut stale = step;
                        assert!(matches!(
                            stale.finish(&mut exp, 2.05, None),
                            Some(crate::Interaction::Other)
                        ));
                        assert!(exp.world.agent_fixture_use(id).is_none());
                        assert_eq!(exp.sounds.len(), before);
                        assert!(stop.select(&mut exp.world));
                    }
                    let result = step.finish(&mut exp, 2.05, None);
                    assert!(step.finish(&mut exp, 2.06, None).is_none());
                    result
                } else {
                    crate::try_world_interact(&mut exp, None, None)
                };
                let Some(crate::Interaction::Fixture(result)) = action else {
                    panic!("{seed} {stop:?} {}", exp.status);
                };
                assert!(result.accepted && result.kind == stop.action && result.at == stop.at);
                let w = &mut exp.world;
                let action = w.agent_fixture_use(id).unwrap();
                assert_eq!((action.site, action.at), (site, stop.at));
                match stop.action {
                    Control::Toilet => {
                        let seat = body_contact(w).expect("actual pan");
                        assert!(seat.current_floor(w) && !seat.sleep);
                        assert!(station_pose(w).is_none());
                    }
                    Control::Vanity => {
                        let pose = station_pose(w).expect("hand basin");
                        assert_eq!(pose.task, StationTask::Basin);
                        assert!(body_contact(w).is_none());
                        assert!(pose.hands[0].distance(pose.hands[1]) < 0.001);
                    }
                    Control::LaundryWash => {
                        let pose = station_pose(w).expect("fold in the basin");
                        assert_eq!(pose.task, StationTask::Laundry);
                        assert!(w.agents.apparel_of(id).washable(w.agents.conditions_of(id)));
                        assert!(pose.hands[0].distance(pose.hands[1]) > 0.1);
                    }
                    Control::Shower => {
                        let pose = station_pose(w).expect("shower head");
                        assert_eq!(pose.task, StationTask::Shower);
                        if kind == WashVisit::Rinse {
                            assert!(pose.sill.is_none());
                            assert!(pose.approach.distance(pose.feet) < 0.01);
                        } else {
                            let edge = pose.sill.expect("measured front");
                            assert!(edge.x > 0.284 && edge.y >= edge.x);
                            assert_eq!(edge.z > pose.feet.y + 0.001, kind == WashVisit::Bath);
                            assert!(pose.approach.distance(pose.feet) > 0.5);
                        }
                        assert!(pose.spray_center.is_some());
                        assert!(pose.elapsed + pose.remaining > 2. * pose.entry_time());
                    }
                    _ => unreachable!(),
                }
                if grid {
                    crate::room_camera::check_contact_view(&exp);
                }
                let w = &mut exp.world;
                for _ in 0..action.total_ticks {
                    w.advance_time(WORLD_TICK);
                }
                assert!(body_contact(w).is_none() && station_pose(w).is_none());
                assert!(w.agent_fixture_use(id).is_none());
                if stop.action == Control::LaundryWash {
                    assert_eq!(
                        w.agent_routine(id).unwrap().laundry_washes_completed,
                        washes + 1
                    );
                    assert!(w.agents.apparel_of(id).soil_01 < 0.05);
                    assert!(!stop.select(w));
                }
            }
            let w = &mut exp.world;
            for next in w.local_actor_path(id, start.point).unwrap() {
                assert!(follow(w, next), "return from {visit} {next:?}");
                w.advance_time(WORLD_TICK);
                walked += 1;
            }
            assert_eq!(w.agent_position(id), start);
        }
        assert!(walked > 0 && levels == [true, true]);
    }
}
