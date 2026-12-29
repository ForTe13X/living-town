//! Follow a pedestrian across an entrance. Interior and exterior versions
//! of the shell change at the threshold. A blend can put an eye in a wall
//! even when both requested views passed a clearance test.
use super::*;
use crate::{Expedition, assembly_view::ground_rel};

fn entrance(exp: &Expedition) -> Option<NonGridBuilding> {
    let w = &exp.world;
    if w.is_indoors() || w.player_level() != 0 || w.driven_vehicle().is_some() {
        return None;
    }
    let WorldSource::Region(r) = w.worldgen() else {
        return None;
    };
    if !r.features().non_grid_towns {
        return None;
    }
    let p = w.player();
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .find_map(|(dx, dz)| {
            let q = Point::new(p.x + dx, p.y + dz);
            r.active_town_building_at(q, w.pinned_legacy_building())
                .filter(|b| b.door_world == q && b.approach_world == p)
        })
}

fn street_normal(b: &NonGridBuilding) -> Vec3 {
    let local = match b.entrance().side {
        0 => Vec3::X,
        1 => Vec3::NEG_X,
        2 => Vec3::Z,
        _ => Vec3::NEG_Z,
    };
    Quat::from_rotation_y(-b.obb.angle_rad as f32) * local
}

/// Look back from the pavement. Use the actual outside landing rather
/// than the interpolated actor, who may still be behind the closed shell.
pub(crate) fn street(exp: &Expedition) -> Option<Transform> {
    if exp.force_exterior || exp.archviz_yaw_deg.is_some() || exp.camera_orbit_deg.abs() > 0.01 {
        return None;
    }
    let b = entrance(exp)?;
    let w = &exp.world;
    let foot = ground_rel(w.player(), exp.render_origin).with_y(crate::explorer_position(w).y);
    let normal = street_normal(&b);
    let look = foot + Vec3::Y * 1.03;
    let mut best = None;
    let mut score = 0.;
    let eye_h = exp.archviz_eye_height_m.clamp(0.6, 3.2);
    for degrees in [26.0_f32, -26., 0., 50., -50., 72., -72.] {
        let dir = Quat::from_rotation_y(degrees.to_radians()) * normal;
        let desired = foot + Vec3::Y * eye_h + dir * 3.25;
        let mut eye = crate::archviz_camera_occlusion_clear(exp, foot, desired);
        let depth = (eye - foot).xz().length();
        let clearance = (eye - foot).dot(normal);
        let quality = depth + 0.06 * clearance - 0.004 * (degrees.abs() - 26.).abs();
        if clearance < 0.12 || quality <= score {
            continue;
        }
        eye.y = eye
            .y
            .max(crate::rendered_walkable_surface_y(w, exp.render_origin, eye.x, eye.z) + 1.05);
        let mut pose = Transform::from_translation(eye).looking_at(look, Vec3::Y);
        if exp.archviz_pitch_deg.abs() > 0.01 {
            let delta = eye - foot;
            let pitch = exp.archviz_pitch_deg.clamp(-45., 45.).to_radians();
            pose.rotation = Quat::from_euler(EulerRot::YXZ, delta.x.atan2(delta.z), pitch, 0.);
        }
        best = Some(pose);
        score = quality;
        if depth >= 3.24 {
            break;
        }
    }
    best
}

/// Test the interpolated eye in the coordinates of the floor about to
/// be drawn. A wall in the way requires a cut to the checked destination.
pub(crate) fn permits_blend(exp: &Expedition, eye: Vec3) -> bool {
    let Some(b) = exp.world.active_non_grid_building() else {
        return true;
    };
    if exp.force_exterior {
        return true;
    }
    let sight = Sight::new(exp, &b);
    let p = sight.rotation.inverse() * (eye - sight.centre);
    let cell = [(p.x * 1000.).round() as i32, (p.z * 1000.).round() as i32];
    (0.35..=sight.rise - 0.31).contains(&p.y)
        && sight.lens_limits.contains(cell)
        && sight.visible(cell, p.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn step(exp: &mut Expedition, to: Point) {
        let from = exp.world.player();
        assert!(
            exp.world.step(to.x - from.x, to.y - from.y),
            "{from:?} to {to:?}"
        );
    }

    #[test]
    fn the_lens_changes_sides_at_real_thresholds_and_rejects_a_blend_through_the_wall() {
        let mut crossings = 0;
        let mut full = 0;
        for seed in [42, 573114, 99173] {
            let region = RegionalWorld::load_or_build_cached(seed, 400).unwrap();
            let start = region.non_grid_start_point();
            let world = Sandbox::from_region_at(region, start).expect("regional start");
            let mut exp = Expedition::test_instance(world);
            exp.camera_mode = crate::CameraMode::ArchVizPerspective;
            let handle = exp.world.shared_worldgen();
            let WorldSource::Region(r) = handle.as_ref() else {
                unreachable!()
            };
            let mut seen = BTreeSet::new();
            let mut sides = BTreeSet::new();
            let mut sites: Vec<_> = r
                .non_grid_towns()
                .iter()
                .flat_map(|t| &t.buildings)
                .filter(|b| b.use_kind != ParcelUse::PocketPark)
                .collect();
            sites.sort_unstable_by_key(|b| {
                (
                    b.door_world.x.abs_diff(start.x) + b.door_world.y.abs_diff(start.y),
                    b.id,
                )
            });
            for b in sites {
                // Most entrances face -Z in the lot's own frame. Exercise
                // every actual compass approach and all four local walls.
                let key = (
                    b.role(),
                    b.approach_world.x - b.door_world.x,
                    b.approach_world.y - b.door_world.y,
                );
                let side = b.entrance().side;
                if (seen.contains(&key) && sides.contains(&side))
                    || !exp.world.move_near_outdoor(b.approach_world, 0)
                    || !exp.world.can_step_between(b.approach_world, b.door_world)
                {
                    continue;
                }
                let Some(fx) = r.shared_town_interior(b.id) else {
                    continue;
                };
                if entrance(&exp).is_none_or(|actual| actual.id != b.id) {
                    continue;
                }
                seen.insert(key);
                sides.insert(side);
                exp.render_origin = fx.approach.chunk().origin();
                let outside = street(&exp).expect("street camera");
                let foot = ground_rel(fx.approach, exp.render_origin);
                assert!((outside.translation - foot).dot(street_normal(b)) > 0.1);
                assert!(outside.forward().dot(street_normal(b)) < 0.);
                if (outside.translation - foot).xz().length() > 1.15 {
                    full += 1;
                }
                step(&mut exp, fx.door);
                step(&mut exp, fx.entry);
                assert!(street(&exp).is_none());
                assert!(!permits_blend(&exp, outside.translation));
                let indoor = super::super::pose(&exp, b, 1.55, 0.);
                assert!(permits_blend(&exp, indoor.translation), "{seed} {key:?}");
                step(&mut exp, fx.door);
                step(&mut exp, fx.approach);
                assert_eq!(street(&exp).unwrap().translation, outside.translation);
                let delta = Point::new(48, -72);
                exp.render_origin =
                    Point::new(exp.render_origin.x + delta.x, exp.render_origin.y + delta.y);
                let shifted = street(&exp).expect("same public landing");
                let restored = shifted.translation + Vec3::new(delta.x as f32, 0., delta.y as f32);
                assert!(restored.distance(outside.translation) < 0.001);
                exp.archviz_yaw_deg = Some(25.);
                assert!(street(&exp).is_none(), "keep manual framing");
                exp.archviz_yaw_deg = None;
                crossings += 1;
                if seen.len() == 44 && sides.len() == 4 {
                    break;
                }
            }
            assert_eq!(
                seen.len(),
                44,
                "all roles and approach directions on {seed}"
            );
            assert_eq!(sides.len(), 4);
        }
        eprintln!(
            "{} entrances, {} views beyond the avatar fade radius",
            crossings, full
        );
        assert!(full * 10 >= 9 * crossings);
    }
}
