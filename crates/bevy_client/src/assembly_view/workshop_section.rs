//! Retain the multi-storey shop silhouette where a street approach passes behind it.
//! Only columns on the ray from the walker's silhouette to the camera are sectioned.
use super::*;
use retail_front::sight::Roof;
use std::collections::BTreeSet;

#[derive(Component)]
pub(crate) struct StreetSection {
    origin: Point,
    level: u8,
    storeys: u8,
    height: f32,
    mesh: Roof,
    previous: BTreeSet<Point>,
}

impl StreetSection {
    pub(super) fn new(origin: Point, level: u8, storeys: u8, height: f32) -> Self {
        Self {
            origin,
            level,
            storeys,
            height,
            mesh: Roof::new(origin),
            previous: BTreeSet::new(),
        }
    }
}

fn sight_columns(eye: Point, direction: Vec3, bottom: f32, top: f32) -> BTreeSet<Point> {
    let mut columns = BTreeSet::new();
    if direction.y <= 0.1 {
        return columns;
    }
    let slope = Vec2::new(direction.x, direction.z) / direction.y;
    // Sample the swept interval from the head at the lower face to the feet at the upper face.
    // Work in player-relative coordinates before rounding, including at negative map coordinates.
    let start = (bottom - 1.6).max(0.);
    let end = (top - 0.1).max(start);
    let steps = ((end - start) * slope.length() * 4.).ceil().max(1.) as i32;
    for n in 0..=steps {
        let offset = slope * (start + (end - start) * n as f32 / steps as f32);
        for dx in [-0.4, 0.4] {
            for dz in [-0.4, 0.4] {
                columns.insert(Point::new(
                    eye.x + (offset.x + dx).round() as i32,
                    eye.y + (offset.y + dz).round() as i32,
                ));
            }
        }
    }
    columns
}

pub(crate) fn update(
    exp: Res<crate::Expedition>,
    cameras: Query<(&Transform, Option<&Camera>), With<Camera3d>>,
    sales: Res<super::RetailSight>,
    mut sections: Query<(&Cutaway, &Mesh3d, &mut StreetSection)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let outdoor = exp.world.active_building_plan().is_none()
        && exp.world.player_level() == 0
        && exp.foreground_cutaways_enabled;
    let camera_back = cameras
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| cameras.iter().next())
        .map(|(tf, _)| *tf.back());
    let player = exp.world.player();
    let chunk = player.chunk();
    for (building, handle, mut part) in &mut sections {
        let owner = part.origin.chunk();
        let nearby = owner.x.abs_diff(chunk.x) <= 1 && owner.y.abs_diff(chunk.y) <= 1;
        let mut cut = BTreeSet::new();
        if outdoor
            && nearby
            && let Some(back) = camera_back
        {
            let bottom = f32::from(part.level) * part.height;
            let top = if part.level == part.storeys {
                bottom + 1.5
            } else {
                bottom + part.height
            };
            cut = sight_columns(player, back, bottom, top);
            if part.level > 0
                && let Some(window) = sales.visible_roof_cut(building.building)
            {
                cut.extend(window);
            }
            cut.retain(|p| p.chunk() == owner);
        }
        if cut == part.previous {
            continue;
        }
        if let Some(mut mesh) = meshes.get_mut(&handle.0) {
            part.mesh.update(&mut mesh, &cut);
            part.previous = cut;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn street_section_keeps_the_rest_of_the_roof_and_follows_the_camera() {
        let eye = Point::new(-33, 17);
        let dir = Vec3::new(1., 1., 0.);
        let cut = sight_columns(eye, dir, 6., 6.5);
        assert!(cut.contains(&Point::new(-28, 17)));
        assert!(!cut.contains(&eye) && !cut.contains(&Point::new(-28, 19)));
        let opposite = sight_columns(eye, Vec3::new(-1., 1., 0.), 6., 6.5);
        assert!(cut.is_disjoint(&opposite));
    }
}
