//! Architectural perspective while controlling a resident or using a
//! fixture. A thin boundary can block the lens even when both cells are
//! walkable. Keep coordinates local to the actor until the final transform.
use super::{ContactView, FloorRect, Local};
use crate::Expedition;
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    Point, PropRole, RoomKind,
    storeys::{
        BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition,
    },
};

pub(super) mod stairs;
mod threshold;

fn local(origin: Point, p: Point) -> Local {
    [(p.x - origin.x) * 1000, (p.y - origin.y) * 1000]
}

fn square([x, z]: Local, half: i32) -> FloorRect {
    FloorRect {
        min: [x - half, z - half],
        max: [x + half, z + half],
    }
}

struct Sight {
    walls: Vec<FloorRect>,
    furnishings: Vec<(FloorRect, bool)>,
    service: Option<FloorRect>,
    grip: Option<Vec3>,
    eye_height: f32,
    room: Option<Cell>,
    origin: Point,
}

impl Sight {
    fn new(
        world: &Sandbox,
        storeys: &BuildingStoreys,
        floor: &FloorPlan,
        service: Option<Point>,
        height: f32,
    ) -> Self {
        Self::from_origin(world, storeys, floor, world.player(), service, height)
    }
    fn from_origin(
        world: &Sandbox,
        storeys: &BuildingStoreys,
        floor: &FloorPlan,
        origin: Point,
        service: Option<Point>,
        height: f32,
    ) -> Self {
        let level = floor.level;
        let here = |p| local(origin, p);
        let nearby = |p: Point| p.x.abs_diff(origin.x) <= 5 && p.y.abs_diff(origin.y) <= 5;
        let mut walls = Vec::new();
        for x in -4..=4 {
            for z in -4..=4 {
                let point = Point::new(origin.x + x, origin.y + z);
                let clear = match floor.cell(point) {
                    Some(Cell::Room(_)) => true,
                    Some(Cell::Door) => world.door_open_at(StoreyPosition { point, level }),
                    _ => false,
                };
                if !clear && point != origin {
                    walls.push(square(here(point), 500));
                }
            }
        }
        for edge in &floor.edges {
            if !nearby(edge.a)
                || (matches!(edge.kind, Edge::Door { .. })
                    && world.edge_door_open(edge.a, edge.b, level))
            {
                continue;
            }
            let [ax, az] = here(edge.a);
            let [bx, bz] = here(edge.b);
            let (x, z) = ((ax + bx) / 2, (az + bz) / 2);
            let (rx, rz) = if ax == bx { (500, 68) } else { (68, 500) };
            walls.push(FloorRect {
                min: [x - rx, z - rz],
                max: [x + rx, z + rz],
            });
        }
        for flight in &storeys.stairs {
            if level != flight.lower.level && level != flight.upper.level {
                continue;
            }
            walls.extend(
                flight
                    .treads
                    .iter()
                    .copied()
                    .filter(|&p| p != origin && nearby(p))
                    .map(|p| square(here(p), 500)),
            );
        }
        let mut furnishings = Vec::new();
        let surface = service
            .filter(|&p| p != origin)
            .map(|p| square(here(p), 425));
        for prop in floor
            .props
            .iter()
            .filter(|p| nearby(p.point) && p.point != origin)
        {
            let tall = height < 1.23
                || matches!(
                    prop.role,
                    PropRole::Shelf
                        | PropRole::PottedFicus
                        | PropRole::TextileMachine
                        | PropRole::FoodMachine
                        | PropRole::WoodMachine
                        | PropRole::MetalMachine
                        | PropRole::CinemaScreen
                        | PropRole::MachineFrame
                );
            let bounds = square(here(prop.point), 425);
            furnishings.push((bounds, tall));
        }
        if let Some(load) = surface
            && !furnishings.iter().any(|&(r, _)| r == load)
        {
            furnishings.push((load, false));
        }
        Self {
            walls,
            furnishings,
            service: surface,
            grip: None,
            eye_height: height,
            room: floor.cell(origin),
            origin,
        }
    }

    fn clear(&self, eye: Local, target: Local, ignore: Option<FloorRect>) -> bool {
        !self
            .walls
            .iter()
            .any(|r| r.expanded(125).crosses(eye, target))
            && self.furnishings.iter().all(|&(rect, tall)| {
                !rect.expanded(175).contains(eye)
                    && (!tall || Some(rect) == ignore || !rect.expanded(85).crosses(eye, target))
            })
    }

    fn grip_view(&self, eye: Local) -> ContactView {
        let (Some(display), Some(grip)) = (self.service, self.grip) else {
            return ContactView::Hidden;
        };
        let xy = |[x, z]: Local| Vec2::new(x as f32, z as f32);
        let aisle = -xy(display.center()).normalize_or_zero();
        let at = grip.xz() * 1000.;
        let target = [at.x.round() as i32, at.y.round() as i32];
        let line = xy(eye) - at;
        let ray = line.normalize_or_zero();
        // Keep the line into the opening clear of the shoulders. In a
        // narrow aisle the camera can also see over the resident's head.
        let t = (-at.dot(line) / line.length_squared().max(1.)).clamp(0., 1.);
        let y = grip.y + (self.eye_height.clamp(0.65, 2.12) - grip.y) * t;
        if ray.dot(aisle) < 0.62
            || (ray.perp_dot(at).abs() < 300. && y < 1.76)
            || !self.clear(eye, target, Some(display))
        {
            return ContactView::Hidden;
        }
        // Facing the rack, the elbow passes on the side of this lane.
        // Prefer that shoulder when both sides have clear sight lines.
        if at.perp_dot(aisle) * xy(eye).perp_dot(aisle) > 0. {
            ContactView::HandSide
        } else {
            ContactView::Clear
        }
    }

    fn compose(&self, floor: &FloorPlan, subject: Local, prior: Option<Local>) -> (Local, Local) {
        // A lean of a few millimetres can tip the ranking between
        // opposite walls. A handoff is planted at the approach. Keep
        // that composition while it still clears the moving body.
        if self.grip.is_some() && subject != [0, 0] {
            let framed = self.compose(floor, [0, 0], prior);
            if framed.0 != [0, 0] && self.clear(framed.0, subject, None) {
                return framed;
            }
        }
        let [sx, sz] = subject;
        let pull = |[x, z]: Local| {
            (1..=24)
                .rev()
                .map(|n| [sx + (x - sx) * n / 24, sz + (z - sz) * n / 24])
                .find(|&eye| self.clear(eye, subject, None))
                .unwrap_or(subject)
        };
        super::select(
            subject,
            self.service.map(|f| (f, [0, 0])),
            prior,
            pull,
            |a, b, r| self.clear(a, b, r),
            |[x, z]| {
                let tile = Point::new(
                    self.origin.x + (x + 500).div_euclid(1000),
                    self.origin.y + (z + 500).div_euclid(1000),
                );
                floor.cell(tile) == self.room
            },
            |eye| self.grip_view(eye),
        )
    }

    fn blend(&self, old: Local, eye: Local, subject: Local, amount: f32) -> Local {
        let mid = super::blend(old, eye, subject, amount, |from, to| {
            self.clear(from, to, None)
        });
        if self.grip_view(eye) > self.grip_view(mid) {
            eye
        } else {
            mid
        }
    }
}

/// Keep the grip and the user's face within the vertical field of view.
/// A circular cone works in a square viewport and leaves extra
/// horizontal room on a wide screen.
/// Preserve the original aim when there is already enough room.
fn frame_reach(eye: Vec3, forward: Vec3, face: Vec3, grip: Vec3, fov: f32) -> Vec3 {
    let Some(hand) = (grip - eye).try_normalize() else {
        return forward;
    };
    let head = (face - eye).try_normalize().unwrap_or(hand);
    let limit = 0.40 * fov;
    let span = head.angle_between(hand);
    if forward.angle_between(hand) <= limit && forward.angle_between(head) <= limit {
        return forward;
    }
    // In a tight alcove or a very long lens, give the item priority.
    let center = if span > 2. * limit {
        Quat::IDENTITY.slerp(Quat::from_rotation_arc(hand, head), limit / span) * hand
    } else {
        (head + hand).try_normalize().unwrap_or(hand)
    };
    let slack = (limit - 0.5 * span).max(0.);
    let angle = forward.angle_between(center);
    if angle <= slack || angle < 1e-5 {
        return forward;
    }
    Quat::IDENTITY.slerp(Quat::from_rotation_arc(forward, center), 1. - slack / angle) * forward
}

/// A shelf transfer sweeps from the display down to the hand at rest.
/// Fit this whole path once, independent of the transient wrist pose.
/// Work in camera space so the slack also holds on a narrow screen.
fn transfer_frame(
    eye: Vec3,
    head: Vec3,
    grip: Vec3,
    low: Vec3,
    aspect: f32,
    fov: f32,
) -> Option<(Vec3, f32)> {
    let ray = |p: Vec3| (p - eye).xz().try_normalize();
    let axis = (ray(head)? + ray(grip)?).try_normalize()?;
    let rays = [head, grip, low].map(|point| {
        let v = point - eye;
        (axis.dot(v.xz()), v.y, axis.perp_dot(v.xz()).abs())
    });
    let mut bottom = f32::INFINITY;
    let mut top = f32::NEG_INFINITY;
    for (depth, lift, _) in rays {
        if depth <= 0. {
            return None;
        }
        let angle = lift.atan2(depth);
        bottom = bottom.min(angle);
        top = top.max(angle);
    }
    let (s, c) = (0.5 * (top + bottom)).sin_cos();
    let mut radius = (0.5 * (top - bottom)).tan();
    for (depth, lift, across) in rays {
        let z = depth * c + lift * s;
        if z <= 0.2 {
            return None;
        }
        radius = radius.max(across / (z * aspect));
    }
    // Retain the requested lens whenever it already covers the action.
    let aperture = (2. * (radius / 0.88).atan()).max(fov);
    let forward = Vec3::new(axis.x * c, s, axis.y * c);
    let widest = std::f32::consts::FRAC_PI_2;
    if aperture > widest {
        return Some((frame_reach(eye, forward, head, grip, widest), widest));
    }
    Some((forward, aperture))
}

fn automatic(exp: &Expedition) -> bool {
    !exp.force_exterior
        && exp.proc_interior.is_none()
        && exp.castle_focus.is_none()
        && exp.archviz_yaw_deg.is_none()
        && exp.camera_orbit_deg.abs() <= 0.01
        && exp.archviz_pitch_deg.abs() <= 0.01
}

/// Use the rendered subject for residents and visitors alike. A
/// deliberately targeted picture, display or manual orbit keeps its aim.
pub(crate) fn follows_town_user(exp: &Expedition) -> bool {
    automatic(exp)
        && exp.camera_focus.is_none()
        && exp.world.active_non_grid_fixtures().is_some()
        && crate::assembly_view::body_contact(&exp.world)
            .is_none_or(|contact| contact.picture.is_none())
}

pub(crate) fn occupied(
    exp: &Expedition,
    anchor: Vec3,
    previous: Option<(Vec3, f32)>,
    body: Option<&crate::explorer_figure::PlayerCc0Pose>,
) -> Option<Transform> {
    if !automatic(exp) || exp.stair_motion.is_some() {
        return None;
    }
    if follows_town_user(exp) {
        let shift = body.map_or(Vec3::ZERO, |p| p.root_offset);
        return crate::assembly_view::non_grid::camera::follow(exp, anchor, shift, previous);
    }
    let world = &exp.world;
    let Some(storeys) = world.active_interior() else {
        return threshold::pavement(exp, anchor, previous);
    };
    let floor = storeys.floor(world.player_level())?;
    let eye_height = exp.archviz_eye_height_m.clamp(0.6, 3.2);
    let actor = world.active_protagonist_id();
    let active = world.agent_fixture_use(actor);
    let exit = crate::assembly_view::GettingUp::current(exp);
    let handling = exp
        .shelf_reach
        .as_ref()
        .filter(|_| active.is_none())
        .and_then(|visit| {
            visit
                .framed_grip(world)
                .map(|grip| (visit.fixture().point, grip))
        });
    if active.is_none()
        && exit.is_none()
        && handling.is_none()
        && world.household_of(actor).is_none()
    {
        return None;
    }
    let service = active
        .map(|u| u.at.point)
        .or_else(|| exit.and_then(|rest| rest.bed_point()))
        .or_else(|| handling.map(|(point, _)| point))
        .or_else(|| world.usable_fixture_for(actor).map(|p| p.at.point));
    // The walk has already advanced the logical cell. Keep the same
    // approach and obstacles until the visible body is off the bed.
    let mut sight = if exit.is_some() {
        Sight::from_origin(
            world,
            storeys,
            floor,
            crate::render_cell(exp.render_origin, anchor),
            service,
            eye_height,
        )
    } else {
        Sight::new(world, storeys, floor, service, eye_height)
    };
    sight.grip = handling.map(|(_, grip)| grip);
    let relative = local(exp.render_origin, sight.origin);
    let offset = |p: Vec3| {
        [
            (p.x * 1000.).round() as i32 - relative[0],
            (p.z * 1000.).round() as i32 - relative[1],
        ]
    };
    let base = anchor.y;
    let subject = offset(anchor);
    // The visual root interpolates between successive positions and can
    // still be entering a doorway when the simulation has crossed it.
    let subject = if subject.iter().all(|v| v.abs() <= 1200) {
        subject
    } else {
        [0, 0]
    };
    let past = previous
        .map(|(p, t)| (offset(p), t))
        .filter(|(p, _)| p.iter().all(|v| v.abs() < 5500));
    let seat = active
        .and_then(|_| crate::assembly_view::body_contact(world))
        .or_else(|| exit.map(|rest| rest.motion.contact));
    // When the live rig is present it owns the full transition. Static
    // views instead use the installed contact. Aim and occlusion must
    // agree even when that point is around a corner from the approach.
    let shift = body
        .map(|p| p.root_offset)
        .or_else(|| seat.map(|p| p.horizontal()))
        .or_else(|| {
            active
                .and_then(|_| crate::assembly_view::station_pose(world))
                .map(|p| p.feet)
        })
        .unwrap_or_default();
    let subject = [
        subject[0] + (shift.x * 1000.).round() as i32,
        subject[1] + (shift.z * 1000.).round() as i32,
    ];
    if let Some(inside) = sight.service.filter(|r| r.expanded(100).contains(subject)) {
        for (rect, tall) in &mut sight.furnishings {
            if *rect == inside {
                *tall = false;
            }
        }
    }
    sight.allow_approach(world, floor, subject);
    let prior = past.map(|(p, _)| p);
    let (end, target) = sight.compose(floor, subject, prior);
    if end == subject {
        return None;
    }
    let eye = past.map_or(end, |(old, t)| sight.blend(old, end, subject, t));
    let at = |[x, z]: Local, y: f32| {
        Vec3::new(
            (relative[0] + x) as f32 * 0.001,
            base + y,
            (relative[1] + z) as f32 * 0.001,
        )
    };
    let distance =
        Vec2::new((eye[0] - subject[0]) as f32, (eye[1] - subject[1]) as f32).length() * 0.001;
    let height = eye_height.clamp(0.65, if distance < 1.85 { 2.12 } else { 2.32 });
    let aim = if seat.is_some() {
        0.85
    } else if matches!(sight.room, Some(Cell::Room(RoomKind::Kitchen))) {
        0.97
    } else {
        1.04
    };
    Some(Transform::from_translation(at(eye, height)).looking_at(at(target, aim), Vec3::Y))
}

/// Only the room camera can request a correction. Preserve manual shots,
/// vehicle cameras and the roll applied by the camera motion system.
#[derive(Resource, Default)]
pub(crate) struct RoomAim {
    pub(crate) roll: Option<f32>,
}

pub(crate) fn finish_aim(
    mut pending: ResMut<RoomAim>,
    exp: Res<Expedition>,
    player: Query<(&Transform, &crate::explorer_figure::PlayerCc0Pose), crate::ExplorerOnly>,
    rig: Query<&crate::explorer_figure::ExplorerCc0Player>,
    bones: Query<&crate::explorer_figure::PlayerCc0BoneRest>,
    mut view: ParamSet<(
        bevy::transform::helper::TransformHelper,
        Query<(&mut Transform, &mut Projection), crate::CameraOnly>,
    )>,
) {
    let Some(roll) = pending.roll.take() else {
        return;
    };
    // Read the exact pose the skin will display. The posture transition
    // after getting up includes inertia that the animation target omits.
    // Global transforms from last frame can also predate a world rebase.
    let head = rig
        .single()
        .ok()
        .filter(|r| r.agent_id == exp.world.active_protagonist_id())
        .and_then(|r| r.head_ent);
    let measured = head.and_then(|e| {
        let bone = bones.get(e).ok()?;
        let transform = view.p0().compute_global_transform(e).ok()?;
        let axes = transform.rotation() * bone.rest_world_rot.inverse();
        Some(transform.translation() + axes * crate::explorer_figure::CROWN * transform.scale().y)
    });
    let mut cameras = view.p1();
    let (Ok((root, pose)), Ok((mut camera, mut projection))) =
        (player.single(), cameras.single_mut())
    else {
        return;
    };
    let Projection::Perspective(lens) = &*projection else {
        return;
    };

    // During the first frame the rig can still be loading.
    // The wall tests have already placed the eye.
    let eye = camera.translation;
    let crown = measured.unwrap_or_else(|| {
        root.translation + pose.root_offset + crate::explorer_figure::crown_offset(pose)
    });
    let mut forward = frame_reach(eye, *camera.forward(), crown, crown, lens.fov);
    if let Some(visit) = exp.shelf_reach.as_ref()
        && let Some(grip) = visit.framed_grip(&exp.world)
    {
        let feet = crate::explorer_position(&exp.world) - crate::ground(exp.render_origin);
        let toward =
            crate::ground_rel(visit.fixture().point, exp.world.player()).normalize_or_zero();
        let height = crate::explorer_figure::crown_offset(&Default::default())
            .y
            .max(crown.y - feet.y);
        let head = feet + Vec3::Y * height;
        // Keep the lateral lane of the selected article at thigh height.
        let low = feet + (grip - toward * grip.dot(toward)).with_y(height * 0.29);
        let item = feet + grip;
        if let Some((direction, aperture)) =
            transfer_frame(eye, head, item, low, lens.aspect_ratio, lens.fov)
        {
            forward = direction;
            if aperture > lens.fov
                && let Projection::Perspective(lens) = &mut *projection
            {
                lens.fov = aperture;
            }
        } else {
            forward = frame_reach(eye, forward, crown, item, lens.fov);
        }
    }
    let aimed = Transform::from_translation(eye).looking_to(forward, Vec3::Y);
    camera.rotation = aimed.rotation * Quat::from_rotation_z(roll);
}

/// Verify the real occupied point behind the entry, including the
/// interpolated move from the actor's cell to its body contact.
#[cfg(test)]
pub(crate) fn check_contact_view(exp: &Expedition) {
    let w = &exp.world;
    let service = w
        .agent_fixture_use(w.active_protagonist_id())
        .expect("using a fitting");
    let shift = crate::assembly_view::body_contact(w)
        .map(|c| c.horizontal())
        .or_else(|| crate::assembly_view::station_pose(w).map(|p| p.feet))
        .expect("body target");
    let floors = w.active_interior().expect("floor");
    let floor = floors.floor(w.player_level()).expect("floor");
    let sight = Sight::new(
        w,
        floors,
        floor,
        Some(service.at.point),
        exp.archviz_eye_height_m,
    );
    let origin = crate::explorer_position(w) - crate::ground(exp.render_origin);
    let point = |p: Vec3| [(p.x * 1000.).round() as i32, (p.z * 1000.).round() as i32];
    let mut previous = None;
    for i in (0..=12).chain((0..12).rev()) {
        let delta = shift * (i as f32 / 12.);
        let actor = crate::explorer_figure::PlayerCc0Pose {
            root_offset: delta,
            ..Default::default()
        };
        let pose = occupied(exp, origin, previous, Some(&actor)).expect("frame the user");
        let eye = point(pose.translation - origin);
        let subject = point(delta);
        assert!(
            sight.clear(eye, subject, sight.service),
            "{service:?} {i} eye {eye:?} subject {subject:?}"
        );
        let towards = (origin + delta.with_y(1.) - pose.translation).normalize();
        assert!(
            pose.forward().dot(towards) > 0.85,
            "{service:?} {i} {pose:?}"
        );
        previous = Some((pose.translation, 0.16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge};

    #[test]
    fn a_transfer_keeps_the_grip_in_frame_across_rooms_and_heights() {
        let face = Vec3::Y * 1.62;
        let mut adjusted = 0;
        let mut unchanged = 0;
        for distance in [0.82, 1.28, 1.56, 2.3, 3.7] {
            for azimuth in 0..24 {
                let rotation = Quat::from_rotation_y(azimuth as f32 * std::f32::consts::TAU / 24.);
                for lift in [0.78, 1.55, 2.12] {
                    let eye = rotation * Vec3::new(0., lift, distance);
                    for across in [-0.32, 0.17, 0.32] {
                        for height in [0.21, 0.87, 1.3, 1.78, 1.91, 2.04] {
                            let grip = Vec3::new(across, height, -0.71);
                            let initial = (Vec3::Y * 1.04 - eye).normalize();
                            for degrees in [20_f32, 46., 66., 90.] {
                                let fov = degrees.to_radians();
                                let forward = frame_reach(eye, initial, face, grip, fov);
                                let hand = (grip - eye).normalize();
                                let head = (face - eye).normalize();
                                assert!(forward.is_normalized());
                                assert!(
                                    forward.angle_between(hand) < 0.41 * fov,
                                    "{eye:?} {grip:?} {degrees} {forward:?}"
                                );
                                if head.angle_between(hand) < 0.8 * fov {
                                    assert!(forward.angle_between(head) < 0.41 * fov);
                                }
                                let low = Vec3::new(across, 0.5, 0.);
                                for aspect in [0.72, 1., 1.6, 2.4] {
                                    let Some((axis, opened)) =
                                        transfer_frame(eye, face, grip, low, aspect, fov)
                                    else {
                                        continue;
                                    };
                                    assert!(axis.is_normalized());
                                    assert!((fov..=std::f32::consts::FRAC_PI_2).contains(&opened));
                                    if opened < std::f32::consts::FRAC_PI_2 {
                                        let view = Transform::from_translation(eye)
                                            .looking_to(axis, Vec3::Y);
                                        for point in [grip, face, low] {
                                            let p = view.rotation.inverse() * (point - eye);
                                            let half = -p.z * (opened * 0.5).tan();
                                            assert!(
                                                p.y.abs().max(p.x.abs() / aspect) < half * 0.881,
                                                "{point:?} in {view:?} at {aspect}, {opened}"
                                            );
                                        }
                                    }
                                }
                                if initial == forward {
                                    unchanged += 1;
                                } else {
                                    adjusted += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(adjusted > 0 && unchanged > 0);
    }

    #[test]
    fn clear_viewpoints_cannot_blend_through_a_wall_or_behind_the_subject() {
        for mirror in [1, -1] {
            let subject = [0, 0];
            let old = [-1200, 3000 * mirror];
            let goal = [1200, 3000 * mirror];
            let mut view = Sight {
                walls: vec![square([0, 2400 * mirror], 315)],
                furnishings: vec![],
                service: None,
                grip: None,
                eye_height: 1.6,
                room: None,
                origin: Point::new(0, 0),
            };
            assert!(view.clear(old, subject, None) && view.clear(goal, subject, None));
            for i in 1..20 {
                let eye = view.blend(old, goal, subject, i as f32 / 20.);
                assert!(view.clear(eye, subject, None));
            }
            assert_eq!(view.blend(old, goal, subject, 0.5), goal);
            view.walls.clear();
            assert_ne!(view.blend(old, goal, subject, 0.5), goal);
            let reverse = [-old[0], -old[1]];
            assert_eq!(view.blend(old, reverse, subject, 0.5), reverse);
        }
    }

    #[test]
    fn thin_partitions_and_solid_furniture_constrain_the_lens() {
        let world = Sandbox::new(42);
        let p = world.player();
        let at = |x, z| Point::new(p.x + x, p.y + z);
        let mut cells = Vec::new();
        let mut edges = Vec::new();
        for x in -4..=4 {
            for z in -3..=3 {
                cells.push(FloorCell {
                    point: at(x, z),
                    kind: Cell::Room(RoomKind::Living),
                });
                if x == 0 {
                    edges.push(FloorEdge {
                        a: at(0, z),
                        b: at(1, z),
                        kind: Edge::Wall,
                    });
                }
            }
        }
        cells.sort_by_key(|c| c.point);
        let service = at(0, -1);
        let cabinet = at(-1, 0);
        let floor = FloorPlan {
            cells,
            edges,
            level: 2,
            props: vec![
                worldgen::PropSlot {
                    point: cabinet,
                    role: PropRole::Shelf,
                    facing: 1,
                },
                worldgen::PropSlot {
                    point: service,
                    role: PropRole::Counter,
                    facing: 2,
                },
            ],
        };
        let plan = BuildingStoreys {
            id: p,
            floors: vec![floor],
            stairs: vec![],
            seating: Default::default(),
            upper_home: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            lodging: Default::default(),
        };
        let floor = &plan.floors[0];
        for h in [1.05, 1.55, 2.05] {
            let view = Sight::new(&world, &plan, floor, Some(service), h);
            assert!(!view.clear([3000, 0], [0, 0], None));
            assert!(!view.clear([-3000, 0], [0, 0], None));
            let (eye, focus) = view.compose(floor, [0, 0], None);
            assert!(eye[0] < 400 && eye[1] > 1500, "{eye:?}");
            assert!(view.clear(eye, [0, 0], None));
            assert!(view.clear(eye, local(p, service), view.service));
            assert!(focus[1] < 0);
        }
    }
}
