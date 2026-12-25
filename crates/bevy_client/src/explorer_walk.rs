//! A distance-driven walk layer for both the canonical CC0 v3 `1.72 m` player rig
//! and the headless procedural fallback rig.
use bevy::prelude::*;
use worldgen::Point;

const STRIDE: f32 = 1.30;
const SPRINT_STRIDE: f32 = 1.96;
const HIP_Y: f32 = 0.735;
const ANKLE_Y: f32 = 0.135;
const THIGH: f32 = 0.345;
const SHIN: f32 = 0.255;

/// Canonical CC0 v3 `LOD0` (`cc0_human_v3_sculpt_lod0.glb`) standing height in metres
/// used identically across ISO and ArchViz (`0.0 m` height jump).
pub const CC0_PLAYER_HEIGHT_M: f32 = 1.72;
/// Rest-pose `Hips` elevation in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_HIPS_REST_Y: f32 = 0.9067;
/// Rest-pose `L_Thigh`/`R_Thigh` elevation in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_HIP_Y: f32 = 0.8983;
/// Rest-pose `L_Foot`/`R_Foot` ankle elevation in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_ANKLE_Y: f32 = 0.0713;
/// Exact `L_Thigh -> L_Shin` segment length in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_THIGH_LEN: f32 = 0.4112;
/// Exact `L_Shin -> L_Foot` segment length in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_SHIN_LEN: f32 = 0.4179;
/// Locked 1:1 with `STRIDE` / `SPRINT_STRIDE` to eliminate the M3 `+15.0%` player foot slip!
const CC0_STRIDE: f32 = STRIDE;
const CC0_SPRINT_STRIDE: f32 = SPRINT_STRIDE;

#[derive(Default)]
pub(super) struct WalkCycle {
    last: Option<(Point, Vec3)>,
    phase: f32,
    blend: f32,
    heading: f32,
    sprint_01: f32,
    foot_ground_dy: [f32; 2],
    climbing_stairs: bool,
}

pub(super) struct WalkPose {
    pub(super) chest_height: f32,
    pub(super) arm_swing: f32,
    pub(super) heading: f32,
    pub(super) sprint_01: f32,
    pub(super) legs: [[f32; 3]; 2],
}

/// Analytical 2-bone stance/swing/stair/slope leg IK pose calibrated to the canonical CC0 v3
/// `72`-joint (`1.72 m`) skeleton (`L_Thigh`/`L_Shin`/`L_Foot`/`L_ToeBase` & right equivalents).
#[derive(Clone, Copy, Debug)]
pub(super) struct Cc0WalkPose {
    pub(super) pelvis_dy: f32,
    /// Smooth `-cos(2*tau)` mid-stance pelvis vault (`M6`, zero 4× cusps).
    pub(super) pelvis_vault_dy: f32,
    pub(super) pelvis_sway_x: f32,
    /// Correct-sign pelvic axial twist (`-cos(tau)` advances leading hip forward, `M6`).
    pub(super) pelvis_yaw: f32,
    pub(super) arm_swing: f32,
    /// `35°` phase-lagged forearm pendulum flexion (`[left, right]`, `M6`).
    pub(super) forearm_lag_flex: [f32; 2],
    /// `[left, right]` world-space 3-rocker ankle dorsiflexion (`+10°` heel strike -> `0°` flat -> `-18°` toe-off).
    pub(super) world_ankle_rocker: [f32; 2],
    /// `[left, right]` -> `[thigh_pitch_fwd, knee_flex_back, ankle_dorsiflex, mtp_toe_pushoff]`
    /// in canonical CC0 bone angle conventions.
    pub(super) legs: [[f32; 4]; 2],
}

impl WalkCycle {
    #[inline]
    #[allow(dead_code)]
    pub(super) fn phase(&self) -> f32 {
        self.phase
    }

    #[inline]
    pub(super) fn blend(&self) -> f32 {
        self.blend
    }

    pub(super) fn effective_stride(&self) -> f32 {
        let base = STRIDE + (SPRINT_STRIDE - STRIDE) * self.sprint_01.clamp(0.0, 1.0);
        if self.climbing_stairs {
            base * 0.78
        } else {
            base
        }
    }

    pub(super) fn effective_cc0_stride(&self) -> f32 {
        let base = CC0_STRIDE + (CC0_SPRINT_STRIDE - CC0_STRIDE) * self.sprint_01.clamp(0.0, 1.0);
        if self.climbing_stairs {
            base * 0.78
        } else {
            base
        }
    }

    pub(super) fn set_gait_and_terrain(
        &mut self,
        sprint_01: f32,
        foot_ground_dy: [f32; 2],
        climbing_stairs: bool,
    ) {
        self.sprint_01 = if sprint_01.is_finite() {
            sprint_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.foot_ground_dy = foot_ground_dy.map(|dy| {
            if dy.is_finite() {
                dy.clamp(-0.28, 0.34)
            } else {
                0.0
            }
        });
        self.climbing_stairs = climbing_stairs;
    }

    pub(super) fn foot_forward_offsets(&self) -> [f32; 2] {
        let stride = self.effective_stride();
        [0.0, 0.5].map(|offset| {
            foot_path_for(
                (self.phase + offset).fract(),
                stride,
                self.sprint_01,
                self.climbing_stairs,
            )
            .x * self.blend
        })
    }

    pub(super) fn advance(&mut self, origin: Point, at: Vec3, dt: f32, walking: bool) {
        let prev = self.last.replace((origin, at));
        if !walking {
            self.phase = 0.;
            self.blend = 0.;
            return;
        }
        let Some((prior_origin, prior_at)) = prev else {
            self.phase = 0.;
            self.blend = 0.;
            return;
        };
        let origin_delta = Vec3::new(
            prior_origin.x.saturating_sub(origin.x) as f32,
            0.0,
            prior_origin.y.saturating_sub(origin.y) as f32,
        );
        let last = prior_at + origin_delta;
        let travel = at - last;
        let movement = Vec2::new(travel.x, travel.z);
        let distance = movement.length();
        // Allow steep terrain and full stair riser motion (`|dy| <= 1.85 m`) without resetting
        // `blend = 0`, while still resetting cleanly on teleports or large world jumps.
        if distance > 2.40 || travel.y.abs() > 1.85 {
            self.phase = 0.;
            self.blend = 0.;
            return;
        }
        let stride = self.effective_stride();
        if distance < 0.001 {
            if self.climbing_stairs && travel.y.abs() > 0.001 {
                let stair_step = travel.y.abs() * 0.95;
                self.phase = (self.phase + stair_step / stride).fract();
                self.blend = (self.blend + stair_step / 0.18).min(1.);
            } else {
                self.blend = (self.blend - dt * 6.).max(0.);
            }
            return;
        }
        let heading = movement.x.atan2(movement.y);
        let align = (heading - self.heading).cos();
        let safe_dt = dt.clamp(1.0 / 240.0, 0.10);
        if align < -0.5 {
            // Dt-invariant direction-reversal damping (no frame-rate-dependent hard snap).
            self.blend *= (-28.0 * safe_dt).exp();
        } else if align < 0.45 {
            // Dt-invariant 90-degree corner damping preserving natural stride flow.
            self.blend *= (-8.0 * safe_dt).exp();
        }
        self.heading = heading;
        // M3 athletic cadence cap (`<= 3.25 steps/s` = `1.625 strides/s`) prevents roadrunner blur
        // during fast grid cruise while preserving exact `distance / stride` lock at normal walk/run speeds.
        let raw_step = distance / stride;
        let max_athletic_step = (1.625 * safe_dt).max(0.001);
        let phase_step = if distance / safe_dt > 3.6 {
            raw_step.min(max_athletic_step)
        } else {
            raw_step
        };
        self.phase = (self.phase + phase_step).fract();
        self.blend = (self.blend + distance / 0.22).min(1.);
    }

    pub(super) fn pose(&self, idle_heading: f32) -> WalkPose {
        let stride = self.effective_stride();
        let flat_default =
            self.sprint_01 == 0.0 && self.foot_ground_dy == [0.0, 0.0] && !self.climbing_stairs;
        if flat_default {
            let [left, right] =
                [0., 0.5].map(|offset| foot_path((self.phase + offset).fract()) * self.blend);
            // Let the shin and thigh reach either target without extending the
            // skin. Lower the body only as far as the more extended leg needs.
            let height = [left, right].into_iter().fold(HIP_Y, |upper, target| {
                let span = (THIGH + SHIN - 0.006 * self.blend).powi(2);
                upper.min(ANKLE_Y + target.y + (span - target.x * target.x).sqrt())
            });
            return WalkPose {
                chest_height: height - HIP_Y,
                arm_swing: (self.phase * std::f32::consts::TAU).cos() * self.blend,
                heading: if self.blend > 0. {
                    self.heading
                } else {
                    idle_heading
                },
                sprint_01: 0.0,
                legs: [left, right].map(|target| {
                    let down = height - ANKLE_Y - target.y;
                    let reach = target.x.hypot(down);
                    let axis = -target.x.atan2(down);
                    let thigh = axis
                        - ((reach * reach + THIGH * THIGH - SHIN * SHIN) / (2. * reach * THIGH))
                            .clamp(-1., 1.)
                            .acos();
                    let shin = axis
                        + ((reach * reach + SHIN * SHIN - THIGH * THIGH) / (2. * reach * SHIN))
                            .clamp(-1., 1.)
                            .acos();
                    [thigh, shin - thigh, -shin]
                }),
            };
        }

        let phases = [(self.phase).fract(), (self.phase + 0.5).fract()];
        let targets: [Vec2; 2] = std::array::from_fn(|leg| {
            let ph = phases[leg];
            let base = foot_path_for(ph, stride, self.sprint_01, self.climbing_stairs) * self.blend;
            let ground_dy = self.foot_ground_dy[leg] * self.blend;
            // During swing (`ph >= 0.5`), blend smoothly onto the target tread elevation while
            // lifting the arc high enough to clear the upper stair nosing without clipping.
            let riser_y = if ph < 0.5 {
                ground_dy
            } else {
                let transfer = 2.0 * ph - 1.0;
                let arc = (std::f32::consts::PI * transfer).sin();
                ground_dy * transfer + ground_dy.max(0.0) * 0.45 * arc
            };
            Vec2::new(base.x, base.y + riser_y)
        });

        let max_leg_span = THIGH + SHIN - 0.006 * self.blend;
        let min_leg_span = (THIGH - SHIN).abs() + 0.012;
        let height = targets.into_iter().fold(HIP_Y, |upper, target| {
            let horiz_sq = (target.x * target.x).min(max_leg_span * max_leg_span - 0.01);
            upper.min(ANKLE_Y + target.y + (max_leg_span * max_leg_span - horiz_sq).sqrt())
        });
        let arm_amp = 1.0 + 0.42 * self.sprint_01;
        let slope_pitch = if self.climbing_stairs {
            0.0
        } else {
            ((self.foot_ground_dy[0] - self.foot_ground_dy[1]).abs() * 0.25).clamp(0.0, 0.14)
        };
        WalkPose {
            chest_height: height - HIP_Y - 0.018 * self.sprint_01 * self.blend,
            arm_swing: (self.phase * std::f32::consts::TAU).cos() * self.blend * arm_amp,
            heading: if self.blend > 0. {
                self.heading
            } else {
                idle_heading
            },
            sprint_01: self.sprint_01 * self.blend,
            legs: std::array::from_fn(|leg| {
                let target = targets[leg];
                let down = (height - ANKLE_Y - target.y).max(0.06);
                let reach = target.x.hypot(down).clamp(min_leg_span, max_leg_span);
                let axis = -target.x.atan2(down);
                let thigh = axis
                    - ((reach * reach + THIGH * THIGH - SHIN * SHIN) / (2. * reach * THIGH))
                        .clamp(-1., 1.)
                        .acos();
                let shin = axis
                    + ((reach * reach + SHIN * SHIN - THIGH * THIGH) / (2. * reach * SHIN))
                        .clamp(-1., 1.)
                        .acos();
                let sole_comp = if phases[leg] < 0.5 && self.foot_ground_dy[leg] > 0.02 {
                    -slope_pitch
                } else {
                    0.0
                };
                [thigh, shin - thigh, -shin + sole_comp]
            }),
        }
    }

    /// Evaluate exact 2-bone leg & toe-off IK for the canonical `1.72 m` CC0 v3 `72j` rig
    /// (`CC0_HIP_Y`, `CC0_ANKLE_Y`, `CC0_THIGH_LEN`, `CC0_SHIN_LEN`) across flat walk, jog/sprint,
    /// sloped terrain, curbs, and dual-foot stair climbing.
    pub(super) fn pose_cc0(&self) -> Cc0WalkPose {
        let stride = self.effective_cc0_stride();
        let phases = [self.phase.fract(), (self.phase + 0.5).fract()];
        let targets: [Vec2; 2] = std::array::from_fn(|leg| {
            let ph = phases[leg];
            let base = foot_path_for(ph, stride, self.sprint_01, self.climbing_stairs) * self.blend;
            let ground_dy = self.foot_ground_dy[leg] * self.blend;
            let riser_y = if ph < 0.5 {
                ground_dy
            } else {
                let transfer = 2.0 * ph - 1.0;
                let arc = (std::f32::consts::PI * transfer).sin();
                ground_dy * transfer + ground_dy.max(0.0) * 0.45 * arc
            };
            Vec2::new(base.x, base.y + riser_y)
        });

        let max_leg_span = CC0_THIGH_LEN + CC0_SHIN_LEN - 0.008 * self.blend;
        let min_leg_span = (CC0_THIGH_LEN - CC0_SHIN_LEN).abs() + 0.016;
        let height = targets.into_iter().fold(CC0_HIP_Y, |upper, target| {
            let horiz_sq = (target.x * target.x).min(max_leg_span * max_leg_span - 0.015);
            upper.min(CC0_ANKLE_Y + target.y + (max_leg_span * max_leg_span - horiz_sq).sqrt())
        });
        let phase_rad = self.phase * std::f32::consts::TAU;
        let (phase_sin, phase_cos) = phase_rad.sin_cos();
        let arm_amp = 1.0 + 0.42 * self.sprint_01;
        let slope_pitch = if self.climbing_stairs {
            0.0
        } else {
            ((self.foot_ground_dy[0] - self.foot_ground_dy[1]).abs() * 0.25).clamp(0.0, 0.14)
        };
        let sp_blend = self.sprint_01 * self.blend;
        let lag_cos = (phase_rad - 0.61).cos();
        let forearm_lag_flex = [
            (-lag_cos).max(0.0) * (0.24 + 0.26 * self.sprint_01) * self.blend,
            lag_cos.max(0.0) * (0.24 + 0.26 * self.sprint_01) * self.blend,
        ];
        // M6 smooth `-cos(2*tau)` vault (trough at double-support 0/0.5, peak at mid-stance 0.25/0.75).
        let pelvis_vault_dy =
            -(2.0 * phase_rad).cos() * (0.018 + 0.008 * self.sprint_01) * self.blend;

        // M6 3-rocker world-space ankle pitch (`+10°` heel strike -> `0°` flat -> `-18°` toe-off).
        let world_ankle_rocker: [f32; 2] = std::array::from_fn(|leg| {
            let ph = phases[leg];
            let s_comp = if ph < 0.5 && self.foot_ground_dy[leg] > 0.02 {
                slope_pitch
            } else {
                0.0
            };
            if ph < 0.10 {
                let u = 1.0 - (ph / 0.10).clamp(0.0, 1.0);
                let sm = u * u * (3.0 - 2.0 * u);
                (10.0_f32.to_radians() * sm + s_comp) * self.blend
            } else if ph < 0.36 {
                s_comp * self.blend
            } else if ph < 0.52 {
                let u = ((ph - 0.36) / 0.16).clamp(0.0, 1.0);
                let sm = u * u * (3.0 - 2.0 * u);
                -(18.0_f32 + 5.0 * self.sprint_01).to_radians() * sm * self.blend
            } else {
                let t = ((ph - 0.52) / 0.48).clamp(0.0, 1.0);
                if t < 0.25 {
                    let u = t / 0.25;
                    (-(18.0_f32.to_radians()) * (1.0 - u) + 4.0_f32.to_radians() * u) * self.blend
                } else {
                    let u = (t - 0.25) / 0.75;
                    (4.0_f32 + 6.0 * u).to_radians() * self.blend
                }
            }
        });

        Cc0WalkPose {
            pelvis_dy: height - CC0_HIP_Y - 0.022 * sp_blend,
            pelvis_vault_dy,
            pelvis_sway_x: phase_sin * (0.020 + 0.006 * self.sprint_01) * self.blend,
            // M6 correct-sign twist: `-cos(tau)` brings LEFT hip FORWARD when L leg is forward (`ph = 0`).
            pelvis_yaw: -phase_cos * (0.062 + 0.024 * self.sprint_01) * self.blend,
            arm_swing: phase_cos * self.blend * arm_amp,
            forearm_lag_flex,
            world_ankle_rocker,
            legs: std::array::from_fn(|leg| {
                let target = targets[leg];
                let down = (height - CC0_ANKLE_Y - target.y).max(0.08);
                let reach = target.x.hypot(down).clamp(min_leg_span, max_leg_span);
                let axis = -target.x.atan2(down);
                let thigh = axis
                    - ((reach * reach + CC0_THIGH_LEN * CC0_THIGH_LEN
                        - CC0_SHIN_LEN * CC0_SHIN_LEN)
                        / (2. * reach * CC0_THIGH_LEN))
                        .clamp(-1., 1.)
                        .acos();
                let shin = axis
                    + ((reach * reach + CC0_SHIN_LEN * CC0_SHIN_LEN
                        - CC0_THIGH_LEN * CC0_THIGH_LEN)
                        / (2. * reach * CC0_SHIN_LEN))
                        .clamp(-1., 1.)
                        .acos();
                let knee_bend = (shin - thigh).max(0.0);
                let sole_comp = if phases[leg] < 0.5 && self.foot_ground_dy[leg] > 0.02 {
                    -slope_pitch
                } else {
                    0.0
                };
                // Late-stance push-off bends metatarsophalangeal toe joint smoothly (`0.34..0.54`).
                let ph = phases[leg];
                let toe_push = if (0.32..0.56).contains(&ph) {
                    let u = ((ph - 0.32) / 0.24).clamp(0.0, 1.0);
                    (u * std::f32::consts::PI).sin() * (0.30 + 0.16 * self.sprint_01) * self.blend
                } else {
                    0.0
                };
                // Convert legacy leg angles into CC0 bone conventions:
                // `+thigh_fwd` swings thigh forward, `+knee_flex` bends shin back,
                // `+ankle_dorsi` pitches foot up, `+toe_push` extends toes on push-off.
                [-thigh, knee_bend, shin - sole_comp, toe_push]
            }),
        }
    }
}

fn foot_path(phase: f32) -> Vec2 {
    foot_path_for(phase, STRIDE, 0.0, false)
}

fn foot_path_for(phase: f32, stride: f32, sprint_01: f32, climbing_stairs: bool) -> Vec2 {
    let reach = stride * 0.25;
    if phase < 0.5 {
        // During single support, the forward coordinate cancels the exact
        // amount the rendered root moves.
        return Vec2::new(reach - stride * phase, 0.);
    }
    let transfer = 2. * phase - 1.;
    let return_arc = transfer * transfer * (3. - 2. * transfer);
    let forward = -reach - stride * 0.5 * transfer + stride * return_arc;
    let base_lift = 0.115 + 0.095 * sprint_01 + if climbing_stairs { 0.085 } else { 0.0 };
    let lift = (std::f32::consts::PI * transfer).sin().powi(2) * base_lift;
    Vec2::new(forward, lift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_layer_keeps_a_support_boot_flat_and_in_place() {
        let mut walk = WalkCycle {
            blend: 1.,
            ..default()
        };
        for (leg, start) in [(0, 0.), (1, 0.5)] {
            for sample in 0..50 {
                let phase = sample as f32 / 100.;
                walk.phase = phase + start;
                let pose = walk.pose(0.);
                let [hip, knee, boot] = pose.legs[leg];
                let ankle = Vec3::Y * (HIP_Y + pose.chest_height)
                    - Quat::from_rotation_x(hip) * Vec3::Y * THIGH
                    - Quat::from_rotation_x(hip + knee) * Vec3::Y * SHIN;
                assert!((ankle.y - ANKLE_Y).abs() < 0.0001);
                assert!((ankle.z + phase * STRIDE - STRIDE * 0.25).abs() < 0.0001);
                assert!((hip + knee + boot).abs() < 0.0001);
            }
        }
        assert!(foot_path(0.75).y > 0.10);
    }

    #[test]
    fn walk_layer_resets_after_a_rebase_or_while_on_stairs() {
        let origin = Point::new(-110000, 110000);
        let mut walk = WalkCycle::default();
        walk.advance(origin, Vec3::ZERO, 0.02, true);
        walk.advance(origin, Vec3::Z, 0.02, true);
        assert_eq!(walk.blend, 1.);
        walk.advance(Point::new(-110048, 110000), Vec3::Z, 0.02, true);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
        walk.advance(origin, Vec3::Z, 0.02, true);
        walk.advance(origin, Vec3::Z * 2., 0.02, true);
        walk.advance(origin, Vec3::new(0., 0.16, 2.2), 0.02, false);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
    }

    #[test]
    fn stair_climb_and_origin_rebase_preserve_continuous_blend_and_riser_foot_ik() {
        let origin_a = Point::new(0, 0);
        let mut walk = WalkCycle::default();
        walk.set_gait_and_terrain(0.0, [0.18, -0.04], true);
        walk.advance(origin_a, Vec3::ZERO, 0.02, true);
        // Climb 0.42 m vertically while advancing 0.35 m horizontally (exceeding the old 0.26 m cap!).
        walk.advance(origin_a, Vec3::new(0.0, 0.42, 0.35), 0.02, true);
        assert!(
            walk.blend > 0.9,
            "stair traversal must preserve continuous walk blend instead of resetting to 0"
        );
        assert!(walk.phase > 0.0);

        // Seamless origin rebase: world position moves from z=96.20 (origin=0) to z=96.32 (origin=96, local z=0.32).
        let mut rebased = WalkCycle::default();
        rebased.advance(Point::new(0, 0), Vec3::new(0.0, 0.0, 96.0), 0.02, true);
        rebased.advance(Point::new(0, 0), Vec3::new(0.0, 0.0, 96.20), 0.02, true);
        let blend_before = rebased.blend;
        rebased.advance(Point::new(0, 96), Vec3::new(0.0, 0.0, 0.32), 0.02, true);
        assert!(
            rebased.blend >= blend_before,
            "seamless origin rebase must preserve walk blend without snapping stride"
        );

        // Verify dual-foot riser elevation IK plants each stance foot at its sampled tread height
        // (`+0.18 m` upper tread vs `-0.04 m` lower tread) and lifts the swing foot to clear nosing.
        let ankle_y = |pose: &WalkPose, leg: usize| {
            let [hip, knee, _] = pose.legs[leg];
            let v = Vec3::Y * (HIP_Y + pose.chest_height)
                - Quat::from_rotation_x(hip) * Vec3::Y * THIGH
                - Quat::from_rotation_x(hip + knee) * Vec3::Y * SHIN;
            v.y
        };
        walk.phase = 0.20; // leg 0 in stance (+0.18 m riser), leg 1 mid-swing
        let pose_upper = walk.pose(0.0);
        let planted_upper = ankle_y(&pose_upper, 0);
        let swing_leg1 = ankle_y(&pose_upper, 1);

        walk.phase = 0.70; // leg 1 in stance (-0.04 m lower tread), leg 0 mid-swing
        let pose_lower = walk.pose(0.0);
        let planted_lower = ankle_y(&pose_lower, 1);

        assert!(
            (planted_upper - (ANKLE_Y + 0.18)).abs() < 0.005,
            "upper stance foot ({planted_upper:.3}) must match ANKLE_Y + 0.18 riser"
        );
        assert!(
            (planted_lower - (ANKLE_Y - 0.04)).abs() < 0.005,
            "lower stance foot ({planted_lower:.3}) must match ANKLE_Y - 0.04 tread"
        );
        assert!(
            planted_upper > planted_lower + 0.18,
            "upper stair riser foot ({planted_upper:.3}) must plant higher than lower tread foot ({planted_lower:.3})"
        );
        assert!(
            swing_leg1 > planted_lower + 0.15,
            "stair swing foot ({swing_leg1:.3}) must lift clear above lower tread ({planted_lower:.3})"
        );
    }

    #[test]
    fn cc0_walk_layer_keeps_172cm_support_foot_grounded_and_climbs_stairs() {
        let mut walk = WalkCycle {
            blend: 1.0,
            ..default()
        };
        for (leg, start) in [(0, 0.0_f32), (1, 0.5_f32)] {
            for sample in 0..50 {
                let phase = sample as f32 / 100.0;
                walk.phase = phase + start;
                let pose = walk.pose_cc0();
                let [thigh_fwd, knee_flex, ankle_dorsi, _toe] = pose.legs[leg];
                let hip_legacy = -thigh_fwd;
                let ankle = Vec3::Y * (CC0_HIP_Y + pose.pelvis_dy)
                    - Quat::from_rotation_x(hip_legacy) * Vec3::Y * CC0_THIGH_LEN
                    - Quat::from_rotation_x(hip_legacy + knee_flex) * Vec3::Y * CC0_SHIN_LEN;
                assert!(
                    (ankle.y - CC0_ANKLE_Y).abs() < 0.002,
                    "CC0 stance ankle drifted from ground: y={:.4} vs {:.4}",
                    ankle.y,
                    CC0_ANKLE_Y
                );
                assert!(
                    (-thigh_fwd + knee_flex - ankle_dorsi).abs() < 0.002,
                    "CC0 flat stance sole must stay level"
                );
            }
        }
        // Verify late-stance toe push-off engages cleanly and stair risers elevate upper foot.
        walk.phase = 0.44;
        assert!(walk.pose_cc0().legs[0][3] > 0.15);

        walk.set_gait_and_terrain(0.0, [0.18, -0.04], true);
        let cc0_ankle_y = |pose: &Cc0WalkPose, leg: usize| {
            let [thigh_fwd, knee_flex, _, _] = pose.legs[leg];
            let hip_legacy = -thigh_fwd;
            (Vec3::Y * (CC0_HIP_Y + pose.pelvis_dy)
                - Quat::from_rotation_x(hip_legacy) * Vec3::Y * CC0_THIGH_LEN
                - Quat::from_rotation_x(hip_legacy + knee_flex) * Vec3::Y * CC0_SHIN_LEN)
                .y
        };
        walk.phase = 0.20;
        let pose_upper = walk.pose_cc0();
        let upper_y = cc0_ankle_y(&pose_upper, 0);
        let swing_y = cc0_ankle_y(&pose_upper, 1);
        walk.phase = 0.70;
        let lower_y = cc0_ankle_y(&walk.pose_cc0(), 1);
        assert!((upper_y - (CC0_ANKLE_Y + 0.18)).abs() < 0.005);
        assert!((lower_y - (CC0_ANKLE_Y - 0.04)).abs() < 0.005);
        assert!(swing_y > lower_y + 0.15);
    }

    #[test]
    fn m3_m6_player_walk_cycle_locks_stride_and_fixes_counter_twist_and_vault() {
        let mut walk = WalkCycle {
            blend: 1.0,
            ..default()
        };
        for (sprint, stairs) in [(0.0, false), (1.0, false), (0.0, true), (0.5, true)] {
            walk.set_gait_and_terrain(sprint, [0.0, 0.0], stairs);
            assert!(
                (walk.effective_stride() - walk.effective_cc0_stride()).abs() < 1e-6,
                "M3: WalkCycle::advance and pose_cc0() must share EXACT stride_len (0% slip!)"
            );
        }
        walk.set_gait_and_terrain(0.0, [0.0, 0.0], false);
        walk.phase = 0.0;
        let ds = walk.pose_cc0();
        walk.phase = 0.25;
        let ms = walk.pose_cc0();
        assert!(
            ds.pelvis_yaw < -0.04,
            "M6: leading L hip at phase=0 must twist forward (pelvis_yaw < 0), got {}",
            ds.pelvis_yaw
        );
        assert!(
            ds.pelvis_vault_dy < -0.01 && ms.pelvis_vault_dy > 0.01,
            "M6: smooth -cos(2*tau) vault must dip at double-support ({}) and vault at mid-stance ({})",
            ds.pelvis_vault_dy,
            ms.pelvis_vault_dy
        );
    }
}
