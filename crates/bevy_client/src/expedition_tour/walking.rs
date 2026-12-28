//! Drive the normal movement queue one walking leg at a time. A path
//! describes intent. Only the observed position can finish a leg.
use super::*;

const MAX_NO_PROGRESS_SECS: f32 = 4.0;
const REPLAN_INTERVAL: f32 = 0.6;

#[derive(Default)]
pub(super) struct FootLeg {
    last: Option<Point>,
    best_remaining: Option<usize>,
    stalled: f32,
    retry: f32,
    attempts: u8,
}

impl FootLeg {
    pub(super) fn advance(
        &mut self,
        exp: &mut Expedition,
        mut nav: Option<&mut HorizonNavState>,
        goal: Point,
        dt: f32,
    ) -> Result<bool, &'static str> {
        if exp.world.driving_vehicle().is_some() || exp.world.player_level() != 0 {
            return Err("unexpected_travel_mode");
        }
        let p = exp.world.player();
        if let Some(nav) = nav.as_deref_mut() {
            nav.long_route = None;
        }
        if p == goal {
            exp.path.clear();
            return Ok(true);
        }
        self.stalled += dt;
        self.retry -= dt;
        if self.last.replace(p) != Some(p)
            && self.best_remaining.is_none_or(|n| exp.path.len() < n)
            && exp.path.back() == Some(&goal)
        {
            self.best_remaining = Some(exp.path.len());
            self.stalled = 0.0;
        }
        if self.stalled > MAX_NO_PROGRESS_SECS {
            return Err("footpath_stalled");
        }
        let lost = exp.path.back() != Some(&goal)
            || exp
                .path
                .front()
                .is_none_or(|&q| crate::manhattan(p, q) != 1);
        if lost {
            exp.path.clear();
            if self.retry > 0.0 {
                return Ok(false);
            }
            if self.attempts >= 5 {
                return Err("footpath_blocked");
            }
            self.attempts += 1;
            self.retry = REPLAN_INTERVAL;
            let id = exp.world.active_protagonist_id();
            // Ask the shared actor planner for a complete current-floor
            // route, including legal interactions with closed doors.
            let steps = sandbox_world::nav::local_astar_weighted(
                p,
                goal,
                false,
                None,
                16_384,
                sandbox_world::nav::SIDEWALK_BASE_STEP_COST,
                None,
                |a, b| {
                    if exp.world.can_step_between(a, b) {
                        return Some(
                            exp.world
                                .actor_step_cost(id, a, b, goal)
                                .unwrap_or(sandbox_world::nav::SIDEWALK_BASE_STEP_COST),
                        );
                    }
                    if exp.world.interaction_feature(b) == Some(Feature::Door)
                        && !exp.world.door_open(b)
                        || exp.world.interaction_feature(a) == Some(Feature::Door)
                            && !exp.world.door_open(a)
                    {
                        return exp.world.actor_step_cost(id, a, b, goal);
                    }
                    None
                },
            );
            if let Some(path) = steps.filter(|path| path.last() == Some(&goal)) {
                self.best_remaining = Some(path.len());
                exp.path.extend(path);
            } else {
                return Ok(false);
            }
        }
        if let Some(&next) = exp.path.front()
            && exp.world.interaction_feature(next) == Some(Feature::Door)
            && !exp.world.door_open(next)
        {
            let _ = crate::interact(exp, next);
            crate::trigger_door_reach(exp, nav, next);
        }
        Ok(false)
    }
}

pub(super) fn look_toward(exp: &mut Expedition, goal: Point, dt: f32) {
    let p = exp.world.player();
    let dx = (goal.x - p.x) as f32;
    let dz = (goal.y - p.y) as f32;
    if dx.hypot(dz) > 0.5 {
        let yaw = (-dx).atan2(-dz).to_degrees();
        let current = exp.archviz_yaw_deg.unwrap_or(yaw);
        exp.archviz_yaw_deg = Some(smooth_yaw_deg(current, yaw, 1.0 - (-dt * 4.5).exp()));
        exp.archviz_pitch_deg = 0.0;
    }
}

impl ExpeditionTourState {
    pub(super) fn walk(
        &mut self,
        exp: &mut Expedition,
        nav: Option<&mut HorizonNavState>,
        goal: Point,
        dt: f32,
    ) -> bool {
        match self.walking.advance(exp, nav, goal, dt) {
            Ok(done) => done,
            Err(reason) => {
                self.stop(reason);
                false
            }
        }
    }

    pub(super) fn stop(&mut self, reason: &'static str) {
        self.arrived = false;
        self.stop_reason = reason;
        self.transition(ExpeditionTourPhase::Complete);
    }

    pub(super) fn next_stop_stage(&mut self, stage: MidTownStopStage) {
        self.mid_stop_stage = stage;
        self.mid_stop_stage_elapsed_secs = 0.0;
        self.walking = FootLeg::default();
    }
}

impl ExpeditionTourState {
    pub(super) fn board(
        &mut self,
        exp: &mut Expedition,
        nav: Option<&mut HorizonNavState>,
        resume: bool,
    ) {
        let Some(nav) = nav else {
            self.stop("no_navigation");
            return;
        };
        let id = exp.world.active_protagonist_id();
        if !exp.world.board_vehicle_for(id, self.plan.car_vehicle_id) {
            self.stop("unreachable_vehicle");
            return;
        }
        let car = exp.world.player();
        let route = if resume {
            self.reboarded_vehicle = Some(self.plan.car_vehicle_id);
            let Some(mid) = self.plan.mid_stop.as_ref() else {
                self.stop("missing_stop");
                return;
            };
            &mid.leg2_route
        } else {
            &self.plan.drive_route
        };
        nav.long_route = if route.start == car && !route.local_window.is_empty() {
            Some(route.clone())
        } else {
            exp.world
                .plan_long_horizon_route(car, route.goal, LongRouteMode::Car)
        };
        if nav.long_route.is_none() {
            self.stop("no_route");
            return;
        }
        exp.path.clear();
        exp.archviz_yaw_deg = None;
        exp.archviz_pitch_deg = 0.0;
        self.prev_player = car;
        self.prev_drive_pt = None;
        self.recent_drive_pts.clear();
        self.recent_drive_pts.push_back(car);
        self.replan_attempts = 0;
        self.begin_leg_tracking(exp.origin_shifts);
        self.transition(if resume {
            ExpeditionTourPhase::OdysseyLeg2Drive
        } else if self.plan.mid_stop.is_some() {
            ExpeditionTourPhase::OdysseyLeg1Drive
        } else {
            ExpeditionTourPhase::CrossWorldDrive
        });
    }

    pub(super) fn enter_stop(
        &mut self,
        exp: &mut Expedition,
        nav: Option<&mut HorizonNavState>,
        dt: f32,
    ) {
        let Some(mid) = self.plan.mid_stop.as_ref() else {
            self.stop("missing_stop");
            return;
        };
        let (goal, building) = (mid.interior_target_pt, mid.building_id);
        walking::look_toward(exp, goal, dt);
        if !self.walk(exp, nav, goal, dt) {
            return;
        }
        let world = &exp.world;
        if !world.is_indoors()
            || building.is_some_and(|b| world.active_non_grid_building().map(|a| a.id) != Some(b))
        {
            self.stop("wrong_building");
            return;
        }
        self.mid_stop_indoor_verified = true;
        self.next_stop_stage(MidTownStopStage::PerformFixtureAction);
    }

    pub(super) fn use_stop(
        &mut self,
        exp: &mut Expedition,
        trauma: Option<&mut CameraTrauma>,
        dt: f32,
    ) {
        let Some(mid) = self.plan.mid_stop.as_ref() else {
            self.stop("missing_stop");
            return;
        };
        let world = &mut exp.world;
        let position = world.player();
        if position != mid.interior_target_pt
            || !world.is_indoors()
            || world.player_level() != 0
            || mid
                .building_id
                .is_some_and(|id| world.active_non_grid_building().map(|a| a.id) != Some(id))
        {
            self.stop("left_fixture");
            return;
        }
        if self.mid_stop_fixture_action.is_none() {
            let Some(offer) = world.player_usable_fixture_at(position).filter(|f| {
                Some(f.building) == mid.door_pt && f.at.level == 0 && f.at.point == position
            }) else {
                self.stop("missing_fixture");
                return;
            };
            let result = world.start_player_fixture_action(offer);
            exp.status = result.summary;
            if !result.accepted {
                self.stop("fixture_rejected");
                return;
            }
            self.mid_stop_receipt = Some(json!({
                "building_id":mid.building_id,
                "address":offer.building,
                "at":offer.at,
                "player_point":position,
                "kind":format!("{:?}",offer.kind),
                "cost_cents":result.cost_cents,
                "earned_cents":result.earned_cents,
            }));
            self.mid_stop_fixture_action = Some(offer.kind.prompt_label().to_owned());
            if let Some(t) = trauma {
                t.add_interaction_recoil(Vec3::new(0.0, -0.010, 0.0), 0.08);
            }
        }
        exp.archviz_yaw_deg =
            Some((exp.archviz_yaw_deg.unwrap_or(0.0) + dt * 16.0).rem_euclid(360.0));
        exp.archviz_pitch_deg = 0.0;
        if self.mid_stop_stage_elapsed_secs >= MID_STOP_INDOOR_HOLD_SECS {
            exp.status = format!(
                "Leaving {} for {}.",
                mid.town_label, self.plan.goal_landmark.title
            );
            self.next_stop_stage(MidTownStopStage::WalkOutAndReboard);
        }
    }
}

/// Install the car first. Highway samples are frequently the centre of
/// the proposed vehicle, which becomes solid as soon as it is parked.
/// Discover a real walk to its side from the unoccupied verge.
pub(super) fn stage_departure(
    world: &mut Sandbox,
    plan: &mut ExpeditionTourPlan,
) -> Result<(), String> {
    plan.car_vehicle_id =
        world
            .parking
            .ensure_curb_vehicle(plan.car_curb_pt, plan.car_facing, VehicleKind::Car);
    let goal = plan.boarding_point;
    if !world.is_walkable(goal) {
        return Err("The driver door has no pedestrian landing".into());
    }
    let original = plan.start_indoor_pt;
    let mut queue = VecDeque::from([(goal, 0u8)]);
    let mut seen = std::collections::BTreeSet::from([goal]);
    let mut spots = Vec::new();
    let limit = if world.is_walkable(original) && original != goal {
        32
    } else {
        8
    };
    while let Some((p, cost)) = queue.pop_front() {
        let tile = world.tile(p);
        let is_start = p == original && cost > 0;
        if is_start || cost <= 8 && !world.is_indoor_or_building_tile(p) {
            spots.push((
                !is_start,
                cost == 0,
                tile.terrain == Terrain::Road,
                cost.abs_diff(5),
                p,
            ));
        }
        if is_start {
            break;
        }

        if cost >= limit {
            continue;
        }
        for &(dx, dy, _) in &sandbox_world::nav::DIRS {
            let next = Point::new(p.x + dx, p.y + dy);
            if next.in_bounds()
                && !seen.contains(&next)
                && world.is_walkable(next)
                && world.can_step_between(next, p)
            {
                seen.insert(next);
                queue.push_back((next, cost + 1));
            }
        }
    }
    spots.sort_unstable();
    for (_, _, _, _, point) in spots {
        if world.teleport_to_storey(StoreyPosition { point, level: 0 }) {
            plan.start_indoor_pt = point;
            if point != original {
                plan.door_pt = None;
            }
            return Ok(());
        }
    }
    Err("No walkable start beside the parked car".into())
}
