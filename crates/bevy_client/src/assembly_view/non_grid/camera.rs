//! Collision for the architectural camera in a rotated, partitioned building.
//! Work in local millimetres, where the same walls, openings and circulation
//! graph still agree at addresses hundreds of kilometres from the origin.

pub(crate) mod passage;

use super::*;
use worldgen::regional::{
    NonGridFixtureKind as F,
    town_interior::{FloorRect, StairCore, TownFloor},
};

struct Sight<'a> {
    floor: &'a TownFloor,
    climb: Option<Climb>,
    subject: [i32; 2],
    service: Option<FloorRect>,
    lens_limits: FloorRect,
    centre: Vec3,
    rotation: Quat,
    angle: f32,
    rise: f32,
}

#[derive(Clone, Copy)]
struct Climb {
    level: i8,
    upper: bool,
    offset: Vec3,
}

fn climb(exp: &crate::Expedition) -> Option<Climb> {
    let motion = exp.stair_motion.as_ref()?;
    let flight = motion.flight.as_ref()?;
    let lower = flight.town_lower()?;
    let along = if motion.start.y < motion.end.y {
        motion.progress
    } else {
        1. - motion.progress
    };
    let (upper, offset) = flight.relative_to_landing(along);
    Some(Climb {
        level: lower + i8::from(upper),
        upper,
        offset,
    })
}

impl<'a> Sight<'a> {
    fn new(exp: &'a crate::Expedition, b: &NonGridBuilding) -> Self {
        let world = &exp.world;
        let fx = world
            .active_non_grid_fixtures()
            .expect("active building has its fitted floor");
        let climb = climb(exp);
        let level = climb.map_or_else(|| exp.town_floor_view().0, |c| c.level);
        let floor = fx.floor(level).expect("player on a fitted floor");
        let focus = exp.camera_focus.and_then(|p| {
            let point = Point::new(
                exp.render_origin.x + p.x.round() as i32,
                exp.render_origin.y + p.z.round() as i32,
            );
            floor.fitting_at(point).is_some().then_some(point)
        });
        let subject = if climb.is_some() {
            fx.stair_tile
        } else if let Some(focus) = focus {
            focus
        } else if world.player() == fx.door {
            fx.entry
        } else {
            world.player()
        };
        let angle = b.obb.angle_rad as f32;
        let centre = Vec3::new(
            (b.obb.center[0] - f64::from(exp.render_origin.x)) as f32,
            non_grid_floor_y(world, b, level),
            (b.obb.center[1] - f64::from(exp.render_origin.y)) as f32,
        );
        Self {
            climb,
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

    fn stair_eye(&self, core: StairCore, upper: bool) -> ([i32; 2], f32) {
        // The local +Z side is the only opening. A spiral climbs
        // from +X around the post to -X. A dogleg starts on -X.
        let centre = core.bounds.center();
        let axis = usize::from(core.quarter_turns & 1 == 0);
        let sign = if core.quarter_turns < 2 { 1 } else { -1 };
        let depth = core.bounds.size()[axis] / 2;
        let width = core.bounds.size()[1 - axis] / 2;
        let right = if axis == 1 { sign } else { -sign };
        let side = if core.spiral != upper { right } else { -right };
        let h = if upper { 1.94 } else { 1.68 };
        let place = |reach: i32, across: i32| {
            let mut eye = centre;
            eye[axis] += sign * (depth + reach);
            eye[1 - axis] += side * across;
            eye
        };

        let range = |eye: [i32; 2]| {
            ((eye[0] - self.subject[0]) as f32).hypot((eye[1] - self.subject[1]) as f32)
        };
        // One eye per landing. Penalise losing the angle around the
        // centre post, then crowding the subject at the threshold.
        let mut eye = None;
        if core.spiral {
            let mut best = i32::MAX;
            'search: for across in [width + 130, width - 70, width - 240, width - 410] {
                for reach in [1540, 1340, 1140, 940, 740, 540] {
                    let candidate = place(reach, across);
                    if !self.lens_limits.contains(candidate) {
                        continue;
                    }
                    let penalty = 2 * (width + 130 - across)
                        + (1540 - reach)
                        + 3 * (1360 - range(candidate) as i32).max(0);
                    if penalty < best && self.visible(candidate, h) {
                        best = penalty;
                        eye = Some(candidate);
                        if best == 0 {
                            break 'search;
                        }
                    }
                }
            }
        }
        let eye = eye.unwrap_or_else(|| self.pull_in(place(2210, width / 2), h));
        // In a confined landing look down over the near shoulder.
        // Keep headroom beneath the slab on the lower level.
        let raised = self.rise - if upper { 0.46 } else { 0.71 };
        let h = if range(eye) < 1200. && self.visible(eye, raised) {
            raised
        } else {
            h
        };
        (eye, h)
    }

    fn stair_view(&self, fov_deg: f32) -> Option<Transform> {
        let climb = self.climb?;
        let core = self.floor.core?;
        let (eye, h) = self.stair_eye(core, climb.upper);
        let at = self.view(eye, h);
        let feet = self.view(self.subject, 1.) - Vec3::Y + climb.offset;
        let d = feet - at;
        let range = d.xz().length().max(0.2);
        // Centre the body in angle, favouring the head and hand
        // when a narrow field of view cannot hold the whole stride.
        let top = (d.y + 1.81).atan2(range);
        let base = (d.y + 0.04).atan2(range);
        let half = 0.5 * fov_deg.clamp(20., 90.).to_radians();
        let pitch = ((top + base) * 0.5).max(top - 0.94 * half);
        let horizontal = d.with_y(0.).normalize_or(self.rotation * Vec3::NEG_Z);
        let direction = horizontal * pitch.cos() + Vec3::Y * pitch.sin();
        Some(Transform::from_translation(at).looking_to(direction, Vec3::Y))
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
            |_| crate::room_camera::ContactView::Hidden,
        )
    }
}

pub(crate) fn follow(
    exp: &crate::Expedition,
    anchor: Vec3,
    shift: Vec3,
    previous: Option<(Vec3, f32)>,
) -> Option<Transform> {
    let b = exp.world.active_non_grid_building()?;
    let h = exp.archviz_eye_height_m.clamp(0.6, 3.2);
    // Use the accessible side under the feet, not the destination
    // selected for a queued step. This also keeps the lens in the
    // occupied room during a transfer off a bed.
    let mut sight = Sight::new(exp, &b);
    let stand = crate::render_cell(exp.render_origin, anchor);
    let service = sight.floor.fitting_at(stand);
    if stand != exp.world.player() {
        sight.subject = b.interior_point_mm(stand);
        sight.service = service.map(|f| f.bounds);
    }
    // A shower's solid back and side panels bound the view. Frame
    // the opening from the dry side while the body crosses the tray.
    let at = if service.is_some_and(|f| f.kind == F::Shower) {
        anchor
    } else {
        anchor + shift
    };
    sight.follow(at, h, previous)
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
        && let Some(pose) = sight
            .stair_view(exp.archviz_fov_deg)
            .or_else(|| sight.showing(exp))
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
        let mut flights = 0;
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
                    let view = |subject, service| Sight {
                        floor,
                        subject,
                        service,
                        climb: None,
                        lens_limits: floor.plate.bounds().expanded(-400),
                        centre: Vec3::new(-12., 123., 72.),
                        rotation: Quat::from_rotation_y(-b.obb.angle_rad as f32),
                        angle: b.obb.angle_rad as f32,
                        rise: non_grid_storey_height(b),
                    };
                    if let Some(core) = floor.core {
                        let subject = b.interior_point_mm(fx.stair_tile);
                        let mut sight = view(subject, None);
                        let path = super::super::interior::stairs::plan(
                            b,
                            fx.stair_tile,
                            core,
                            sight.rise,
                            0,
                        );
                        let mut on_top = false;
                        for i in 0..=32 {
                            let t = i as f32 / 32.;
                            let (upper, offset) = path.relative_to_landing(t);
                            assert!(!on_top || upper);
                            on_top = upper;
                            let height = if upper { sight.rise } else { 0. };
                            assert!((offset + Vec3::Y * height).distance(path.sample(t)) < 0.001);
                            sight.climb = Some(Climb {
                                level: i8::from(upper),
                                upper,
                                offset,
                            });
                            let camera = sight.stair_view(46.).unwrap();
                            let at = sight.local(camera.translation);
                            assert!(sight.lens_limits.contains(at));
                            assert!(sight.visible(at, camera.translation.y - sight.centre.y));
                            let head = sight.view(subject, 1.73) + offset;
                            let ray = camera.rotation.inverse() * (head - camera.translation);
                            assert!(
                                ray.y.abs() < -ray.z * 23f32.to_radians().tan(),
                                "{seed} {core:?} {i} {ray}"
                            );
                        }
                        assert!(on_top);
                        flights += 1;
                    }
                    for f in &floor.fixtures {
                        let subject = b.interior_point_mm(f.point);
                        let sight = view(subject, Some(f.bounds));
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
        eprintln!(
            "{seen} fitted sightlines, {medium} at least 1.5m deep and {flights} stair layouts"
        );
        assert!(seen > 600 && medium > 0 && flights > 0);
    }
}
