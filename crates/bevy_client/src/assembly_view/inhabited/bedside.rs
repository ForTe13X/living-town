//! Place admitted patients and overnight guests on their actual bed frames.
use super::*;
use sandbox_world::inhabitants::{Activity, Resident};
use worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION;

/// `CC0Human72` / `CC0Human38` supine hip centerline height above actor root (`0.9067 - 0.52`).
pub(super) const CC0_SUPINE_HIPS_Y: f32 = 0.3867;
/// `CC0Human72` / `CC0Human38` supine local `+Z` offset of `Hips` (`hips_offset.z`).
const CC0_SUPINE_HIPS_Z: f32 = 0.16;
/// Distance along the spine from `Hips` (`0.9067 m`) to face center (`~1.56 m`).
const CC0_HIPS_TO_FACE: f32 = 0.653;
/// Raised clinical ward bed supine body centerline height above floor (`m`).
const CLINICAL_MATTRESS_CENTERLINE_Y: f32 = 0.755;
/// Vertical drop from raised clinical ward bed down to hotel/motel guest mattress (`m`).
const INN_MATTRESS_DROP_Y: f32 = 0.087;

/// Compute the CC0 actor root Y so `ActorPosture::SupineBed`'s pitched `Hips` centerline
/// rests cleanly at `centerline_y`.
pub(super) fn cc0_supine_root_y(centerline_y: f32, height_scale: f32) -> f32 {
    centerline_y - CC0_SUPINE_HIPS_Y * height_scale.clamp(0.72, 1.15)
}
/// Convert a measured hip contact to the root of the relaxed supine rig.
pub(super) fn at_hips(hips: Vec3, yaw: f32, scale: f32) -> Vec3 {
    let h = scale.clamp(0.72, 1.15);
    hips - Quat::from_rotation_y(yaw) * Vec3::new(0., CC0_SUPINE_HIPS_Y, CC0_SUPINE_HIPS_Z) * h
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Mattress {
    head: Vec3,
    foot: Vec3,
    centerline_y: f32,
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
            // The ordinary inn mattress is lower than the raised clinical frame.
            return Some(
                Self::between(section.base(head, kind), section.base(foot, kind)).with_inn_drop(),
            );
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

    pub(super) fn between(head: Vec3, foot: Vec3) -> Self {
        let axis = (foot - head).normalize_or(Vec3::Z);
        let centerline_y = head.y + CLINICAL_MATTRESS_CENTERLINE_Y;
        // The replaceable ward bed puts the pillow on the head side and its
        // folded spread just below the patient's back. The model faces local +Z.
        Self {
            head,
            foot,
            centerline_y,
            feet: (head + foot) * 0.5 + axis * 0.795 + Vec3::Y * CLINICAL_MATTRESS_CENTERLINE_Y,
            orientation: Quat::from_rotation_y(axis.x.atan2(axis.z))
                * Quat::from_rotation_x(-FRAC_PI_2 + 0.047),
        }
    }

    pub(super) fn with_inn_drop(mut self) -> Self {
        self.feet.y -= INN_MATTRESS_DROP_Y;
        self.centerline_y -= INN_MATTRESS_DROP_Y;
        self
    }

    /// Compute `(world_pos, yaw_rad)` for a canonical CC0 v3 actor in `ActorPosture::SupineBed`
    /// so its back rests on the mattress top, its head lands on the pillow (`-axis`), and its
    /// heels stay inside the mattress footboard (`+axis`).
    pub(super) fn supine_cc0_pose(self, height_scale: f32) -> (Vec3, f32) {
        let axis = (self.foot - self.head).normalize_or(Vec3::Z);
        let mid = (self.head + self.foot) * 0.5;
        let h = height_scale.clamp(0.72, 1.15);
        // Align supine face at `mid - 0.64 * axis` (`head - 0.14 * axis`, matching pillow contact)
        // while keeping `Hips` near mattress center and heels within the `±0.818 m` bed frame.
        let along = -0.64 + (CC0_HIPS_TO_FACE - CC0_SUPINE_HIPS_Z) * h;
        let world_pos = Vec3::new(
            mid.x + axis.x * along,
            cc0_supine_root_y(self.centerline_y, h),
            mid.z + axis.z * along,
        );
        let yaw_rad = axis.x.atan2(axis.z);
        (world_pos, yaw_rad)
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

    #[test]
    fn supine_cc0_pose_aligns_head_hips_and_mattress_elevation_in_all_bed_orientations() {
        let head = Vec3::new(26., 4., -11.);
        for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let clinical = Mattress::between(head, head + axis);
            let inn = clinical.with_inn_drop();
            let mid = head + axis * 0.5;
            let pillow = head - 0.04 * axis;
            for h_scale in [0.955_f32, 1.0, 1.045] {
                let (pos, yaw) = clinical.supine_cc0_pose(h_scale);
                let rot_y = Quat::from_rotation_y(yaw);
                // Local +Z aligns with head -> foot (`+axis`), so SupineBed (-PI/2 X pitch on Hips)
                // aims the head toward `-axis` (pillow) and face straight up (`+Y`).
                assert!((rot_y * Vec3::Z).dot(axis) > 0.999);
                let supine_rot = rot_y * Quat::from_rotation_x(-FRAC_PI_2);
                assert!((supine_rot * Vec3::Z).dot(Vec3::Y) > 0.999);
                assert!((supine_rot * Vec3::Y).dot(-axis) > 0.999);

                let hips_world =
                    pos + rot_y * (Vec3::new(0.0, CC0_SUPINE_HIPS_Y, CC0_SUPINE_HIPS_Z) * h_scale);
                let face_world = hips_world - axis * (CC0_HIPS_TO_FACE * h_scale);
                assert!((hips_world.y - (head.y + CLINICAL_MATTRESS_CENTERLINE_Y)).abs() < 1e-4);
                assert!((hips_world - mid).dot(axis).abs() < 0.20);
                assert!((face_world - pillow).dot(axis).abs() < 0.23);
                assert!(face_world.y > head.y + 0.75);

                let (inn_pos, inn_yaw) = inn.supine_cc0_pose(h_scale);
                assert!((inn_yaw - yaw).abs() < 1e-5);
                assert!(((pos.y - inn_pos.y) - INN_MATTRESS_DROP_Y).abs() < 1e-4);
            }
        }
    }
}
