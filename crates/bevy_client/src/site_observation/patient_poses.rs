use super::*;

/// Snapshot the rendered rig after interpolation on the frame sent to the GPU.
pub(super) fn record(
    mut observation: ResMut<Observation>,
    expedition: Res<Expedition>,
    figures: Query<(
        &assembly_view::inhabited::PatientFigure,
        &Transform,
        &Visibility,
    )>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut frames: Local<Vec<Value>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(shot) = observation.pending_pose_shot.take() else {
        return;
    };
    if figures.is_empty() && frames.is_empty() {
        return;
    }
    let world = &expedition.world;
    let residents = world.inhabitants();
    let mut poses = std::collections::BTreeMap::new();
    for (person, body, visible) in &figures {
        if *visible == Visibility::Hidden {
            continue;
        }
        let Some(resident) = residents.iter().find(|r| r.id == person.0) else {
            continue;
        };
        let Some(bed) = resident.patient_bed else {
            continue;
        };
        let face = body.transform_point(Vec3::Y * 1.44);
        poses.insert(person.0, json!({
            "activity": resident.activity, "navigation": resident.at, "assignedHead": bed,
            "root": body.translation.to_array(), "faceCenter": face.to_array(),
            "faceUp": (body.rotation * Vec3::Z).y, "bodyAxis": (body.rotation * Vec3::Y).to_array(),
        }));
    }
    let Some((view, transform)) = cameras
        .iter()
        .find(|(cam, _)| cam.is_active)
        .or_else(|| cameras.iter().next())
    else {
        return;
    };
    let screen = |p| {
        view.world_to_viewport(transform, p)
            .ok()
            .map(|p| p.to_array())
    };
    let basis = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(screen);
    frames.push(json!({"shot":shot,"tick":world.inhabitant_tick(),"origin":expedition.render_origin,"patients":poses,"viewport":view.logical_viewport_size().map(|v|v.to_array()),"originAndUnitAxesPx":basis}));
    let save = || -> Result<(), Box<dyn std::error::Error>> {
        let bytes = serde_json::to_vec_pretty(&*frames)?;
        Ok(fs::write(
            expedition.capture_dir.join("patient-poses.json"),
            bytes,
        )?)
    };
    if let Err(err) = save() {
        eprintln!("Could not record patient poses for {shot}: {err}");
        exit.write(AppExit::error());
    }
}
