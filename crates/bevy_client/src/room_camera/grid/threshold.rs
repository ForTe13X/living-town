//! A door changes the active shell before the actor finishes taking
//! the step. Keep the landing visible while the foot crosses the sill.
use super::*;

impl Sight {
    pub(super) fn allow_approach(&mut self, w: &Sandbox, floor: &FloorPlan, subject: Local) {
        if floor.level != 0 || subject == [0, 0] {
            return;
        }
        let door = self.origin;
        // The full 1 m cell for an absent neighbour is normally solid
        // to an indoor camera. Open just the crossed side of a real door.
        for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if subject[0] * x + subject[1] * z <= 375 {
                continue;
            }
            let outside = Point::new(door.x + x, door.y + z);
            if floor.cell(outside).is_some() {
                continue;
            }
            let open = match floor.edge_between(door, outside).map(|e| e.kind) {
                Some(Edge::Door { .. }) => w.edge_door_open(door, outside, 0),
                Some(_) => false,
                None => {
                    self.room == Some(Cell::Door)
                        && w.door_open_at(StoreyPosition {
                            point: door,
                            level: 0,
                        })
                }
            };
            if open && w.effective_building_id_at(outside).is_none() {
                let mask = square(local(door, outside), 500);
                self.walls.retain(|&wall| wall != mask);
            }
        }
    }
}

/// Follow a resident on foot. Continue the incoming line of sight when
/// possible and take a new bearing only if the arm is compressed. The
/// near side of a doorway may still contain the previous indoor camera.
pub(super) fn pavement(
    exp: &Expedition,
    actor: Vec3,
    previous: Option<(Vec3, f32)>,
) -> Option<Transform> {
    let w = &exp.world;
    if exp.camera_focus.is_some()
        || exp.studio_camera_offset.is_some()
        || w.player_level() != 0
        || w.is_indoors()
        || w.driven_vehicle().is_some()
        || w.household_of(w.active_protagonist_id()).is_none()
    {
        return None;
    }

    let foot = crate::assembly_view::ground_rel(w.player(), exp.render_origin).with_y(actor.y);
    // Sweep from the landing once the walls have switched. The arm
    // cannot start inside the previous wall's clearance radius.
    let offset = (actor - foot).with_y(0.);
    let base = foot + offset.clamp_length_max(0.23);
    let preferred = previous
        .map(|(old, _)| (old - actor).with_y(0.))
        .filter(|arm| (0.6..=6.).contains(&arm.length()))
        .and_then(Vec3::try_normalize)
        .unwrap_or_else(|| Quat::from_rotation_y(-32.0_f32.to_radians()) * Vec3::Z);
    let mut best = None;
    let mut score = f32::NEG_INFINITY;
    let height = exp.archviz_eye_height_m.clamp(0.6, 3.2);
    for angle in [
        0_f32, 30., -30., 60., -60., 90., -90., 120., -120., 150., -150., 180.,
    ] {
        let dir = Quat::from_rotation_y(angle.to_radians()) * preferred;
        let want = base + dir * 3.35 + Vec3::Y * height;
        let eye = crate::archviz_camera_occlusion_clear(exp, base, want);
        let arm = (eye - actor).with_y(0.);
        let depth = arm.length();
        let reach = (eye - base).xz().length();
        if reach < 0.36 || depth < 0.68 {
            continue;
        }
        let affinity = arm.normalize().dot(preferred);
        let quality = reach.min(depth).min(3.) + 0.85 * affinity;
        if quality > score {
            best = Some(eye);
            score = quality;
        }
        if score >= 3.80 {
            break;
        }
    }
    let mut eye = best?;
    eye.y = eye
        .y
        .max(crate::rendered_walkable_surface_y(w, exp.render_origin, eye.x, eye.z) + 1.05);
    Some(Transform::from_translation(eye).looking_at(actor + Vec3::Y * 1.02, Vec3::Y))
}
