//! Collision for the architectural camera in a rotated, partitioned building.
//! Work in local millimetres, where the same walls, openings and circulation
//! graph still agree at addresses hundreds of kilometres from the origin.

pub(crate) mod passage;

use super::*;
use worldgen::regional::{
    NonGridFixtureKind as F,
    town_interior::{FloorRect, TownFloor},
};

struct Sight<'a> {
    floor: &'a TownFloor,
    subject: [i32; 2],
    service: Option<FloorRect>,
    lens_limits: FloorRect,
    centre: Vec3,
    rotation: Quat,
    angle: f32,
    rise: f32,
}

/// The eye changes landings as the climber's shoulders cross the slab.
/// Neither landing has a view through the three closed sides of the core.
fn climb(exp: &crate::Expedition) -> Option<(i8, Vec3)> {
    let motion = exp.stair_motion.as_ref()?;
    let flight = motion.town_flight.as_ref()?;
    let along = if motion.start.y < motion.end.y {
        motion.progress
    } else {
        1. - motion.progress
    };
    let mut offset = flight.sample(along);
    let rise = flight.sample(1.).y;
    let upper = offset.y + 1.16 >= rise;
    if upper {
        offset.y -= rise;
    }
    Some((flight.lower + i8::from(upper), offset))
}

impl<'a> Sight<'a> {
    fn new(exp: &'a crate::Expedition, b: &NonGridBuilding) -> Self {
        let world = &exp.world;
        let fx = world
            .active_non_grid_fixtures()
            .expect("active building has its fitted floor");
        let level = climb(exp).map_or_else(|| exp.town_floor_view().0, |(l, _)| l);
        let floor = fx.floor(level).expect("player on a fitted floor");
        let focus = exp.camera_focus.and_then(|p| {
            let point = Point::new(
                exp.render_origin.x + p.x.round() as i32,
                exp.render_origin.y + p.z.round() as i32,
            );
            floor.fitting_at(point).is_some().then_some(point)
        });
        let subject = focus.unwrap_or_else(|| {
            if world.player() == fx.door {
                fx.entry
            } else {
                world.player()
            }
        });
        let angle = b.obb.angle_rad as f32;
        let centre = Vec3::new(
            (b.obb.center[0] - f64::from(exp.render_origin.x)) as f32,
            non_grid_floor_y(world, b, level),
            (b.obb.center[1] - f64::from(exp.render_origin.y)) as f32,
        );
        Self {
            floor,
            subject: b.interior_point_mm(subject),
            service: floor.fitting_at(subject).map(|f| f.bounds),
            lens_limits: floor.plate.bounds().expanded(-400),
            centre,
            rotation: Quat::from_rotation_y(-angle),
            angle,
            rise: non_grid_storey_height(b),
        }
    }

    fn view(&self, at: [i32; 2], height: f32) -> Vec3 {
        self.centre
            + self.rotation
                * Vec3::new(
                    at[0] as f32 * 0.001,
                    height.clamp(0.6, self.rise - 0.40),
                    at[1] as f32 * 0.001,
                )
    }

    fn visible(&self, eye: [i32; 2], height: f32) -> bool {
        self.sightline(eye, self.subject, height, None)
    }

    fn sightline(
        &self,
        eye: [i32; 2],
        subject: [i32; 2],
        height: f32,
        ignore: Option<FloorRect>,
    ) -> bool {
        let blocks = |r: FloorRect| r.expanded(115).crosses(eye, subject);
        self.floor.plate.clear_segment(eye, subject, 280)
            && !self.floor.partitions.iter().copied().any(blocks)
            && !self.floor.core.is_some_and(|s| blocks(s.bounds))
            && !self
                .floor
                .auditorium
                .iter()
                .flat_map(|h| &h.screens)
                .any(|p| {
                    (!p.suspended || height + 0.12 >= p.bottom_mm as f32 * 0.001)
                        && blocks(p.bounds)
                })
            && self.floor.fixtures.iter().all(|f| {
                if Some(f.bounds) == ignore {
                    return true;
                }
                let tall = height < 1.23
                    || matches!(
                        f.kind,
                        F::Fridge
                            | F::RetailShelf
                            | F::Workstation
                            | F::BookshopShelf
                            | F::ArcadeCabinet
                            | F::Shower
                    );
                if tall {
                    !blocks(f.bounds)
                } else {
                    !f.bounds.expanded(135).contains(eye)
                }
            })
    }

    /// Keep the lens on the subject's side of a wall. Low furniture can sit
    /// beneath the arm but the lens itself never rests inside its envelope.
    fn pull_in(&self, requested: [i32; 2], height: f32) -> [i32; 2] {
        let end: [i32; 2] = std::array::from_fn(|i| {
            requested[i].clamp(self.lens_limits.min[i], self.lens_limits.max[i])
        });
        let start: [i32; 2] = std::array::from_fn(|i| {
            self.subject[i].clamp(self.lens_limits.min[i], self.lens_limits.max[i])
        });
        for k in (1..=24).rev() {
            let eye = std::array::from_fn(|i| start[i] + (end[i] - start[i]) * k / 24);
            if self.visible(eye, height) {
                return eye;
            }
        }
        start
    }

    /// Keep a useful shot at human scale, even in a large building with
    /// several aligned openings. When standing at a service, prefer an
    /// oblique view of the person AND the front of the fitting.
    /// When seated, favour a view just behind the viewer's shoulder.
    /// Sample both shoulders and then the seat axis. Reject a candidate
    /// if either the chair or any edge of the picture would be hidden.
    fn showing(&self, exp: &crate::Expedition) -> Option<Transform> {
        let contact = crate::assembly_view::body_contact(&exp.world)?;
        let (claim, target) = contact.picture?;
        let base = ground_rel(exp.world.player(), exp.render_origin).with_y(self.centre.y);
        let at = base + contact.horizontal();
        let target = base + target;
        let look = (target - at).with_y(0.).try_normalize()?;
        let right = Vec3::Y.cross(look);
        let local = |point: Vec3| {
            let offset = self.rotation.inverse() * (point - self.centre) * 1000.;
            [offset.x.round() as i32, offset.z.round() as i32]
        };
        let seat = self.floor.fitting_at(claim)?;
        let panel = self.floor.screen_at(seat.point)?;
        let middle = panel.face_mm();
        let axis = usize::from(panel.quarter_turns & 1);
        let half = panel.width_mm() / 2 - 35;
        let height = 1.74_f32.min(self.rise - 0.38);
        for (back, side) in [
            (1.30, 0.45),
            (1.30, -0.45),
            (0.92, 0.31),
            (0.92, -0.31),
            (0.68, 0.),
            (0.22, 0.),
            (0., 0.),
        ] {
            let eye = at - look * back + right * side + Vec3::Y * height;
            let p = local(eye);
            if !self.sightline(p, seat.bounds.center(), height, Some(seat.bounds)) {
                continue;
            }
            if ![-half, 0, half].into_iter().all(|dx| {
                let mut end = middle;
                end[axis] += dx;
                self.floor.plate.clear_segment(p, end, 180)
                    && !self.floor.partitions.iter().any(|r| r.crosses(p, end))
                    && !self.floor.core.is_some_and(|s| s.bounds.crosses(p, end))
                    && !self
                        .floor
                        .auditorium
                        .iter()
                        .flat_map(|h| &h.screens)
                        .any(|other| {
                            *other != panel
                                && (!other.suspended || panel.suspended)
                                && other.bounds.crosses(p, end)
                        })
                    && !self.floor.fixtures.iter().any(|f| {
                        matches!(
                            f.kind,
                            F::Fridge
                                | F::RetailShelf
                                | F::BookshopShelf
                                | F::ArcadeCabinet
                                | F::Shower
                        ) && f.bounds.crosses(p, end)
                    })
            }) {
                continue;
            }
            return Some(Transform::from_translation(eye).looking_at(target, Vec3::Y));
        }
        None
    }

    fn stair_view(&self, exp: &crate::Expedition) -> Option<Transform> {
        let (_, offset) = climb(exp)?;
        let core = self.floor.core?;
        let [x, z] = core.bounds.center();
        let (axis, sign) = (
            usize::from(core.quarter_turns & 1 == 0),
            if core.quarter_turns < 2 { 1 } else { -1 },
        );
        let h = if offset.y < 0. { 1.52 } else { 2.14 };
        let mut portal = [x, z];
        portal[axis] += sign * (core.bounds.size()[axis] / 2 + 180);
        let mut desired = portal;
        desired[axis] += sign * 2030;
        let eye = self.pull_in(desired, h);
        let at = self.view(eye, h);
        let actor = self.view(self.subject, 1.06) + offset;
        let toward = self.view([x, z], 1.06) + Vec3::Y * offset.y;
        let target = toward.lerp(actor, 0.67);
        Some(Transform::from_translation(at).looking_at(target, Vec3::Y))
    }

    fn local(&self, at: Vec3) -> [i32; 2] {
        let delta = self.rotation.inverse() * (at - self.centre);
        [
            (delta.x * 1000.).round() as i32,
            (delta.z * 1000.).round() as i32,
        ]
    }

    /// The simulation has already crossed the tile boundary. Rendered
    /// shoulders may still be turning through the previous doorway.
    fn follow(&mut self, at: Vec3, h: f32, previous: Option<(Vec3, f32)>) -> Option<Transform> {
        let approach = self.subject;
        let subject = self.local(at);
        if !self.floor.plate.clear_segment(subject, subject, 280) {
            return None;
        }
        self.subject = subject;
        let past = previous
            .filter(|(eye, _)| (0.35..=self.rise - 0.31).contains(&(eye.y - self.centre.y)))
            .map(|(eye, t)| (self.local(eye), t))
            .filter(|(p, _)| self.lens_limits.contains(*p));
        let (goal, look) = self.compose(h, approach, past.map(|p| p.0));
        if goal == subject {
            return None;
        }
        let eye = past.map_or(goal, |(old, amount)| {
            crate::room_camera::blend(old, goal, subject, amount, |a, b| {
                self.sightline(a, b, h, None)
            })
        });
        Some(
            Transform::from_translation(self.view(eye, h))
                .looking_at(self.view(look, 1.04), Vec3::Y),
        )
    }

    fn automatic(&self, h: f32) -> ([i32; 2], [i32; 2]) {
        self.compose(h, self.subject, None)
    }
    fn compose(&self, h: f32, approach: [i32; 2], prior: Option<[i32; 2]>) -> ([i32; 2], [i32; 2]) {
        let room = self.floor.room_at(self.subject);
        crate::room_camera::select(
            self.subject,
            self.service.map(|f| (f, approach)),
            prior,
            |p| self.pull_in(p, h),
            |eye, target, ignore| self.sightline(eye, target, h, ignore),
            |eye| self.floor.room_at(eye) == room,
        )
    }
}

pub(crate) fn follow(
    exp: &crate::Expedition,
    at: Vec3,
    previous: Option<(Vec3, f32)>,
) -> Option<Transform> {
    let b = exp.world.active_non_grid_building()?;
    let h = exp.archviz_eye_height_m.clamp(0.6, 3.2);
    Sight::new(exp, &b).follow(at, h, previous)
}

pub(crate) fn pose(
    exp: &crate::Expedition,
    b: &NonGridBuilding,
    height: f32,
    orbit: f32,
) -> Transform {
    let sight = Sight::new(exp, b);
    if exp.archviz_yaw_deg.is_none()
        && exp.archviz_pitch_deg.abs() < 1e-4
        && orbit.abs() < 1e-4
        && let Some(pose) = sight.stair_view(exp).or_else(|| sight.showing(exp))
    {
        return pose;
    }
    let [x, z] = sight.subject;
    let mut pitch = exp.archviz_pitch_deg.clamp(-45., 45.).to_radians();
    let (eye, yaw) = if let Some(deg) = exp.archviz_yaw_deg {
        let yaw = deg.to_radians();
        let (sin, cos) = (yaw + sight.angle).sin_cos();
        let eye = sight.pull_in([x + (sin * 3800.) as i32, z + (cos * 3800.) as i32], height);
        (eye, yaw)
    } else {
        let (eye, look) = sight.automatic(height);
        let dx = (eye[0] - look[0]) as f32 * 0.001;
        let dz = (eye[1] - look[1]) as f32 * 0.001;
        if pitch.abs() < 1e-4 {
            let eye_y = height.clamp(0.6, sight.rise - 0.40);
            pitch = (1.04 - eye_y)
                .atan2(dx.hypot(dz).max(1.4))
                .clamp(-0.44, 0.22);
        }
        (eye, dx.atan2(dz) - sight.angle)
    };
    Transform::from_translation(sight.view(eye, height)).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        yaw + orbit,
        pitch,
        0.,
    ))
}
pub(crate) fn clear(exp: &crate::Expedition, b: &NonGridBuilding, desired: Vec3) -> Vec3 {
    let sight = Sight::new(exp, b);
    let local = sight.rotation.inverse() * (desired - sight.centre);
    let eye = sight.pull_in(
        [
            (local.x * 1000.).round() as i32,
            (local.z * 1000.).round() as i32,
        ],
        local.y,
    );
    sight.view(eye, local.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION;

    #[test]
    fn service_views_clear_partitions_at_several_bearings_and_heights() {
        let mut seen = 0;
        let mut medium = 0;
        for seed in [42, 573114, 99173] {
            let region =
                RegionalWorld::load_or_build_cached(seed, PCG_V3_REGION_GENERATOR_VERSION).unwrap();
            let mut types = std::collections::BTreeSet::new();
            for b in region.non_grid_towns().iter().flat_map(|t| &t.buildings) {
                if b.storeys == 0 || !types.insert(b.role()) {
                    continue;
                }
                let fx = region.shared_town_interior(b.id).unwrap();
                for floor in &fx.floors {
                    for f in &floor.fixtures {
                        let subject = b.interior_point_mm(f.point);
                        let sight = Sight {
                            floor,
                            subject,
                            service: Some(f.bounds),
                            lens_limits: floor.plate.bounds().expanded(-400),
                            centre: Vec3::new(-12., 123., 72.),
                            rotation: Quat::from_rotation_y(-b.obb.angle_rad as f32),
                            angle: b.obb.angle_rad as f32,
                            rise: non_grid_storey_height(b),
                        };
                        for h in [1.15, 1.68, 2.10] {
                            let (eye, target) = sight.automatic(h);
                            assert!(sight.visible(eye, h), "{seed} {} {f:?} {eye:?}", b.id);
                            assert!(sight.lens_limits.contains(eye));
                            assert!(floor.plate.clear_segment(eye, subject, 280));
                            let d = sight.view(eye, h).distance(sight.view(subject, h));
                            assert!(d <= 3.701);
                            if target != subject {
                                assert!(sight.sightline(eye, f.bounds.center(), h, Some(f.bounds)));
                            }
                            seen += 1;
                            medium += usize::from(d >= 1.5);
                        }
                    }
                }
                if types.len() == 11 {
                    break;
                }
            }
            assert!(types.len() >= 10);
        }
        eprintln!("{seen} fitted sightlines, {medium} at least 1.5m deep");
        assert!(seen > 600 && medium > 0);
    }
}
