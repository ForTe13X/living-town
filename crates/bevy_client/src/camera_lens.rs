//! Camera-space measurements shared by the follow planner and the final lens pass.
use bevy::prelude::Vec3;

pub(crate) const SENSOR_HEIGHT_M: f32 = 0.024;

pub(crate) fn lens_fov_y_35mm() -> f32 {
    2.0 * (SENSOR_HEIGHT_M / (2.0 * 0.035)).atan()
}

/// Depth of field follows the plane perpendicular to the final camera axis.
/// Off-centre subjects at equal depth must focus at the same distance.
pub(crate) fn subject_depth(eye: Vec3, forward: Vec3, subject: Vec3) -> Option<f32> {
    let depth = (subject - eye).dot(forward.normalize_or_zero());
    (depth.is_finite() && depth > 0.0).then(|| depth.clamp(0.35, 80.0))
}

/// Evaluate the shot against the lighting pass, never the prior frame's grade.
pub(crate) fn exposure_ev(
    base: f32,
    castle: bool,
    daytime: bool,
    nocturne: bool,
    film_bias: f32,
) -> f32 {
    let scene = if castle {
        8.45
    } else if daytime {
        base.min(12.65)
    } else if nocturne {
        base.max(10.65)
    } else {
        base
    };
    (scene
        + if film_bias.is_finite() {
            film_bias
        } else {
            0.0
        })
    .clamp(5.0, 15.0)
}

/// Estimate eye line from rendered stature when the rig is still streaming.
pub(crate) fn eye_height(scale: f32, seated: bool) -> f32 {
    let stature = 1.718 * scale.clamp(0.65, 1.25);
    if seated {
        0.45 + 0.42 * stature
    } else {
        0.935 * stature
    }
}

/// Head-and-shoulders framing in the cast gallery. Leave space towards the gaze.
pub(crate) fn portrait_pose(subject: Vec3, yaw: f32) -> (Vec3, Vec3) {
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    (
        subject + forward * 1.02 + right * 0.285 + Vec3::Y * 0.035,
        subject + right * 0.065 - Vec3::Y * 0.108,
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FollowFrame {
    pub eye: Vec3,
    pub look: Vec3,
    pub subject: Vec3,
    pub indoor: bool,
}

impl FollowFrame {
    pub fn fov_y(self, cinema_35mm: bool) -> f32 {
        if cinema_35mm {
            lens_fov_y_35mm()
        } else {
            (if self.indoor { 48.0_f32 } else { 44.0_f32 }).to_radians()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_keeps_the_eyes_above_centre_across_turns_and_heights() {
        for height in [1.13, 1.55, 1.74] {
            for yaw in [-2.35, 0.0, 0.48, 2.85] {
                let eyes = Vec3::new(-0.45, height, 0.1);
                let (cam, look) = portrait_pose(eyes, yaw);
                let forward = (look - cam).normalize();
                let right = forward.cross(Vec3::Y).normalize();
                let up = right.cross(forward);
                let depth = subject_depth(cam, forward, eyes).expect("in front");
                let span = 2.0 * depth * (lens_fov_y_35mm() / 2.0).tan();
                let y = 0.5 - up.dot(eyes - cam) / span;
                assert!((0.31..0.40).contains(&y));
                // The four real unit-scale skins span about 0.22–0.24 m at the head.
                // Leave room for hair and shoulders while resolving a close expression.
                assert!((0.28..0.36).contains(&(0.22 / span)), "small head");
                assert!((0.30..0.38).contains(&(0.24 / span)), "tall head");
                assert!(y * span > 0.18, "hair clearance");
            }
        }
    }

    #[test]
    fn exposure_offsets_reference_scene_light_and_survive_day_night_cuts() {
        for frame in 0..600 {
            let day = frame < 300;
            let base = if day { 13.0 } else { 9.6 };
            let value = exposure_ev(base, false, day, !day, -0.08);
            assert!((value - if day { 12.57 } else { 10.57 }).abs() < 1e-4);
        }
        assert_eq!(exposure_ev(12.0, true, true, false, f32::NAN), 8.45);
        assert_eq!(exposure_ev(12.0, false, false, false, 8.0), 15.0);
    }

    #[test]
    fn offset_portraits_focus_on_the_same_plane() {
        let eye = Vec3::new(1.0, 2.0, 5.0);
        assert_eq!(
            subject_depth(eye, -Vec3::Z, Vec3::new(3.0, 2.0, 2.0)),
            Some(3.0)
        );
        assert_eq!(
            subject_depth(eye, -Vec3::Z, Vec3::new(1.0, 2.0, 2.0)),
            Some(3.0)
        );
        assert_eq!(subject_depth(eye, Vec3::Z, Vec3::ZERO), None);
        assert_eq!(subject_depth(eye, Vec3::ZERO, eye), None);
        assert_eq!(subject_depth(eye, Vec3::NAN, Vec3::ZERO), None);
    }

    #[test]
    fn thirty_five_mm_sets_a_physical_vertical_field_and_tracks_seated_subjects() {
        let frame = FollowFrame {
            eye: Vec3::ZERO,
            look: Vec3::Z,
            subject: Vec3::Z,
            indoor: true,
        };
        assert!((frame.fov_y(true).to_degrees() - 37.8493).abs() < 0.01);
        assert!((frame.fov_y(false).to_degrees() - 48.0).abs() < 0.01);
        assert!(eye_height(1.0, true) < eye_height(1.0, false) - 0.35);
        assert!(eye_height(0.8, false) < eye_height(1.1, false));
        assert_eq!(
            subject_depth(frame.eye, frame.look - frame.eye, frame.subject),
            Some(1.0)
        );
    }
}
