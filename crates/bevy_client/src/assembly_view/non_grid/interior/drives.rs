//! The fixed workshop stays in the room batch. A local spindle has one
//! shared mesh per active workshop and one transform per working post.
//! The operation, not render delta time, controls its phase.
use super::*;
use worldgen::storeys::StoreyPosition;

#[derive(Component)]
pub(crate) struct Drive {
    site: Point,
    pub(crate) at: StoreyPosition,
    pub(crate) rest: Quat,
    axis: Vec3,
    pub(crate) rpm: i16,
}

pub(in crate::assembly_view::non_grid) fn install(
    world: &Sandbox,
    key: NonGridInteriorKey,
    (root, origin): (Entity, Point),
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
) {
    if !key.tenant.is_some_and(|r| r.is_upstream_producer()) {
        return;
    }
    let Some(fx) = world.active_non_grid_fixtures() else {
        return;
    };
    let Some(floor) = fx.floor(key.level) else {
        return;
    };
    let Some(b) = world.active_non_grid_building() else {
        return;
    };
    let frame = Frame::storey(&b, non_grid_floor_y(world, &b, key.level), origin);
    let mut shared: Option<Handle<Mesh>> = None;
    for &f in &floor.fixtures {
        let dept = floor.fitting_department(fx.role, &f);
        let Some(fit) = kit::Fitted::machine(frame, f, dept, key.tenant) else {
            continue;
        };
        let Some((pose, axis, rpm)) = fit.spindle() else {
            continue;
        };
        let mesh = shared.get_or_insert_with(|| meshes.add(fit.rotor(&kit::Finishes::new(&b))));
        commands.spawn((
            Drive {
                site: fx.door,
                at: StoreyPosition {
                    point: f.point,
                    level: key.level,
                },
                rest: pose.rotation,
                axis,
                rpm,
            },
            pose,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            ChildOf(root),
        ));
    }
}

fn angle(rpm: i16, job: sandbox_world::routines::WorkSession, fraction: f32) -> f32 {
    use sandbox_world::WORLD_TICK;
    let total = f32::from(job.total_ticks) * WORLD_TICK.as_secs_f32();
    if total <= 0. {
        return 0.;
    }
    let elapsed = f32::from(job.total_ticks.saturating_sub(job.remaining_ticks)) + fraction;
    let t = (elapsed * WORLD_TICK.as_secs_f32()).clamp(0., total);
    // Integrate linear spin-up and braking. Use complete revolutions so
    // that a completed batch stops at the reference mark on the wheel.
    let ramp = (total * 0.25).min(0.48);
    let span = total - ramp;
    let running = if t < ramp {
        t * t / (2. * ramp)
    } else if t > total - ramp {
        span - (total - t).powi(2) / (2. * ramp)
    } else {
        t - ramp * 0.5
    };
    let turns = (span * f32::from(rpm) / 60.).round();
    (turns * (running / span)).fract() * std::f32::consts::TAU
}

pub(in crate::assembly_view) fn run(
    exp: Res<crate::Expedition>,
    mut machines: Query<(&Drive, &mut Transform)>,
) {
    let world = &exp.world;
    for (drive, mut pose) in &mut machines {
        let rotation = if let Some(session) = world.work_session_at(drive.site, drive.at) {
            drive.rest
                * Quat::from_axis_angle(
                    drive.axis,
                    angle(drive.rpm, session, world.tick_fraction()),
                )
        } else {
            drive.rest
        };
        if pose.rotation != rotation {
            pose.rotation = rotation;
        }
    }
}

#[cfg(test)]
mod tests;
