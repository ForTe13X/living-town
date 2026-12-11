//! Place admitted patients and overnight guests on their actual bed frames.
use super::*;
use sandbox_world::inhabitants::{Activity, Resident};
use worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION;

#[derive(Clone, Copy)]
pub(super) struct Mattress {
    feet: Vec3,
    orientation: Quat,
}

impl Mattress {
    pub(super) fn occupied(
        world: &Sandbox,
        section: &Section,
        resident: &Resident,
        kind: BuildingKind,
    ) -> Option<Self> {
        if matches!(kind, BuildingKind::Hotel | BuildingKind::Motel) {
            let head = resident.guest_bed?;
            if resident.activity != Activity::Resting
                || resident.at != head
                || resident.resting_at != Some(head)
            {
                return None;
            }
            let plan = world.active_building_plan()?;
            let fitted = worldgen::furnishing::lodging::guest_rooms(plan, head.level)
                .iter()
                .flat_map(|room| &room.beds)
                .find(|bed| bed.head == head.point)?;
            let foot = StoreyPosition {
                level: head.level,
                point: fitted.foot,
            };
            let mut pose = Self::between(section.base(head, kind), section.base(foot, kind));
            // The ordinary inn mattress is lower than the raised clinical frame.
            pose.feet.y -= 0.087;
            return Some(pose);
        }
        if kind != BuildingKind::Hospital
            || world.generation_version() < OPEN_WARD_REGION_GENERATOR_VERSION
            || resident.activity != Activity::Resting
            || resident.carrying.is_some()
        {
            return None;
        }
        let head = resident.patient_bed?;
        let stand = resident.at;
        if stand.level != head.level
            || stand.point.x.abs_diff(head.point.x) + stand.point.y.abs_diff(head.point.y) != 1
        {
            return None;
        }
        let floor = world.active_interior()?.floor(head.level)?;
        let foot = StoreyPosition {
            point: floor.clinical_bed_foot(head.point)?,
            level: head.level,
        };
        Some(Self::between(
            section.base(head, kind),
            section.base(foot, kind),
        ))
    }

    fn between(head: Vec3, foot: Vec3) -> Self {
        let axis = (foot - head).normalize();
        // The replaceable ward bed puts the pillow on the head side and its
        // folded spread just below the patient's back. The model faces local +Z.
        Self {
            feet: (head + foot) * 0.5 + axis * 0.795 + Vec3::Y * 0.755,
            orientation: Quat::from_rotation_y(axis.x.atan2(axis.z))
                * Quat::from_rotation_x(-FRAC_PI_2 + 0.047),
        }
    }

    pub(super) fn blend(self, stand: &mut Transform, amount: f32) {
        stand.translation = stand.translation.lerp(self.feet, amount);
        stand.rotation = stand.rotation.slerp(self.orientation, amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reclining_patient_faces_up_with_head_on_the_pillow_in_all_bed_orientations() {
        let head = Vec3::new(26., 4., -11.);
        for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let pose = Mattress::between(head, head + axis);
            let upright = Transform::from_translation(head + Vec3::Z);
            let mut body = upright;
            pose.blend(&mut body, 0.);
            assert_eq!(body, upright);
            pose.blend(&mut body, 1.);
            let pillow = head - 0.04 * axis;
            let face = body.transform_point(Vec3::Y * 1.44);
            assert!((face - pillow).dot(axis).abs() < 0.23);
            assert!(face.y > head.y + 0.7);
            assert!((body.rotation * Vec3::Z).dot(Vec3::Y) > 0.99);
            assert!((body.rotation * Vec3::Y).dot(-axis) > 0.99);
        }
    }
}
