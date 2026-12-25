//! Bind-space finger curl corrective helpers (live CC0 v3 `LOD0` actors articulate
//! individual `Index1..3`/`Middle1..3`/`Ring1..3`/`Pinky1..3`/`Thumb1..3` joints directly).
//! frame. This lets the little and ring fingers give first as the hand
//! eases away. Carry uses an independent grip. Pickup and transfer use the
//! original skin.
use super::smooth;
use bevy::{
    mesh::{VertexAttributeValues, morph::MorphAttributes},
    prelude::*,
};

fn bend(p: Vec3, pivot: Vec3, turn: Quat, weight: f32) -> Vec3 {
    p.lerp(pivot + turn * (p - pivot), weight)
}

#[derive(Clone, Copy)]
struct Segment {
    joint: Vec3,
    length: f32,
    handle: f32,
    base: Vec3,
    flex: f32,
    fan: f32,
    root: f32,
}

// PIP centre and distance to the last hinge in local finger space.
// The root of each digit has its own height across the open palm.
// Keeping the same flexion for holding a bag preserves the grip.
fn segment(z: f32) -> Segment {
    let i = if z < -38. {
        0
    } else if z < -14. {
        1
    } else if z < 11. {
        2
    } else {
        3
    };
    const PROFILE: [Segment; 4] = [
        Segment {
            joint: Vec3::new(-9., 24., -49.),
            length: 13.,
            handle: 0.33,
            base: Vec3::new(8., 12., -50.),
            flex: 0.341,
            fan: 0.305,
            root: 0.354,
        },
        Segment {
            joint: Vec3::new(-10., 35., -26.),
            length: 22.,
            handle: 0.29,
            base: Vec3::new(1., 14., -27.),
            flex: 0.274,
            fan: 0.163,
            root: 0.24,
        },
        Segment {
            joint: Vec3::new(0., 41., -2.),
            length: 23.,
            handle: 0.17,
            base: Vec3::new(2., 18., -7.),
            flex: 0.212,
            fan: 0.018,
            root: 0.337,
        },
        Segment {
            joint: Vec3::new(16., 34., 26.),
            length: 20.,
            handle: 0.12,
            base: Vec3::new(4., 24., 22.),
            flex: 0.178,
            fan: -0.275,
            root: 0.35,
        },
    ];
    PROFILE[i]
}

// The paper loop sits against the first phalanges. Close the distal
// joints over it without dragging the knuckles, thumb or wrist along.
// In this pose the four fingertips lie across the palm, along local X.
fn grip(local: Vec3, basis: Quat) -> Vec3 {
    let y = local.y;
    if !(14.0..=107.).contains(&y) {
        return Vec3::ZERO;
    }
    let Segment {
        joint,
        length,
        handle: angle,
        ..
    } = segment(local.z);
    let root = basis * joint;
    let input = basis * local;
    let end = root + (basis * Vec3::Y) * length;
    let inner = y - joint.y;
    // Tuck the little and ring fingers a little more than the index.
    let flex = 0.84 + 0.52 * angle;
    let tip = bend(
        input,
        end,
        Quat::from_rotation_z(-flex * 0.70),
        smooth(inner - length, -6.5, 6.5),
    );
    let held = bend(
        tip,
        root,
        Quat::from_rotation_z(-flex),
        smooth(inner, -8., 8.),
    );
    basis.inverse() * (held - input)
}

/// Canonical finger space, millimetres, normalized to a 97.49 mm palm.
/// Articulate from the tip inwards so a proximal turn carries both bends.
fn curl(local: Vec3, basis: Quat) -> Vec3 {
    let y = local.y;
    if !(14.0..=107.0).contains(&y) {
        return Vec3::ZERO;
    }
    let Segment {
        joint,
        length,
        flex: angle,
        fan,
        base,
        root: ratio,
        ..
    } = segment(local.z);
    let knuckle = basis * joint;
    let input = basis * local;
    let inner = y - joint.y;
    let tip = bend(
        input,
        knuckle + Vec3::Y * length,
        Quat::from_rotation_z(-angle * 0.68),
        smooth(inner - length, -8., 8.),
    );
    let mid = bend(
        tip,
        knuckle,
        Quat::from_rotation_z(-angle),
        smooth(inner, -9., 9.),
    );
    let out = bend(
        mid,
        base,
        Quat::from_rotation_x(fan) * Quat::from_rotation_z(-angle * ratio),
        smooth(y, 14., 40.),
    );
    basis.inverse() * (out - input)
}

// The right hand's bind frame reflects only local X. Mirror the input
// before finding the joints, then mirror the displacement back. The
// opposing rotations preserve which side of each palm is the inside.
fn mirrored_curl(p: Vec3, basis: Quat, mirror: f32) -> Vec3 {
    let reflect = Vec3::new(mirror, 1., 1.);
    curl(p * reflect, basis) * reflect
}

pub(super) fn bind(mesh: &Mesh, transforms: &[Mat4], layers: &mut [MorphAttributes]) -> bool {
    let Some(VertexAttributeValues::Uint16x4(joints)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        return false;
    };
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        return false;
    };
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    if pos.is_empty()
        || 3 * pos.len() != layers.len()
        || joints.len() != pos.len()
        || weights.len() != pos.len()
    {
        return false;
    }
    let hand = |wrist: usize| {
        let finger = *transforms.get(wrist + 1)?;
        if !finger.is_finite() || !(0.94..=1.06).contains(&finger.determinant()) {
            return None;
        }
        let to_body = finger.inverse();
        let base = transforms
            .get(wrist)?
            .transform_point3(to_body.w_axis.truncate());
        if !(0.087..0.124).contains(&base.y) || base.x.abs() > 0.002 || base.z.abs() > 0.002 {
            return None;
        }
        Some((finger, to_body, base.length() / 97.4924))
    };
    let (Some(left), Some(right)) = (hand(14), hand(24)) else {
        return false;
    };
    let basis = super::super::shop_performance::opening_basis();
    let holding = super::super::shop_performance::handle_basis();
    let (l, other) = layers.split_at_mut(pos.len());
    let (r, handle) = other.split_at_mut(pos.len());
    for (i, js) in joints.iter().enumerate() {
        for (&j, w) in js.iter().zip(weights[i]) {
            if w <= 0. {
                continue;
            }
            let ((finger, to_body, scale), mirror, layer) = match j {
                15 => (left, 1., &mut l[i]),
                25 => (right, -1., &mut r[i]),
                _ => continue,
            };
            let p = finger.transform_point3(Vec3::from_array(pos[i])) / scale;
            if j == 15 {
                handle[i].position = to_body.transform_vector3(grip(p, holding) * scale);
            }
            layer.position = to_body.transform_vector3(mirrored_curl(p, basis, mirror) * scale);
            break;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grip_bends_the_free_joints_towards_the_handle_and_preserves_the_web() {
        let q = super::super::super::shop_performance::handle_basis();
        for (z, tip) in [(-49., 50.), (-26., 75.), (-2., 84.), (26., 72.)] {
            let p = segment(z).joint;
            let base = Vec3::new(p.x, 8., z);
            assert_eq!(grip(base, q), Vec3::ZERO);
            let end = Vec3::new(p.x, tip, z);
            let delta = q * grip(end, q);
            assert!(delta.y < -12. && delta.z.abs() < 0.001);
            assert!(delta.is_finite() && delta.length() < 80.);
        }
    }

    #[test]
    fn empty_hands_curve_toward_the_palm_on_both_rigs() {
        let q = super::super::super::shop_performance::opening_basis();
        let mirror = Vec3::new(-1., 1., 1.);
        for point in [
            Vec3::new(-9., 48., -54.),
            Vec3::new(-14., 78., -27.),
            Vec3::new(-3., 87., 1.),
            Vec3::new(20., 72., 35.),
        ] {
            let left = mirrored_curl(point, q, 1.);
            let right = mirrored_curl(point * mirror, q, -1.);
            assert!(left.length() > 1. && left.length() < 24.);
            assert!((left * mirror).distance(right) < 0.0001);
        }
    }
    #[test]
    fn declining_relaxes_the_fingers_without_dragging_the_web() {
        let q = super::super::super::shop_performance::opening_basis();
        let bend = |v| q * curl(v, q);
        for v in [
            Vec3::ZERO,
            Vec3::new(-9., 12., -26.),
            Vec3::new(0., 10., 12.),
        ] {
            assert_eq!(bend(v), Vec3::ZERO);
        }
        let [pinky, ring, middle, index] = [
            Vec3::new(-9., 48., -54.),
            Vec3::new(-14., 78., -27.),
            Vec3::new(-3., 87., 1.),
            Vec3::new(20., 72., 35.),
        ]
        .map(bend);
        assert!(ring.x > middle.x && middle.x > index.x && index.x > 4.);
        assert!(pinky.z > 6. && index.z < -14.);
        // Narrow the silhouette without merging fingers or dragging the web.
        let spread = |v: Vec3| {
            let p = q * v + bend(v);
            p.z
        };
        let [p, r, m, i] = [
            Vec3::new(-9., 48., -54.),
            Vec3::new(-14., 78., -27.),
            Vec3::new(-3., 87., 1.),
            Vec3::new(20., 72., 35.),
        ]
        .map(spread);
        assert!((54.0..68.0).contains(&(i - p)));
        assert!(r - p > 11. && m - r > 15. && i - m > 15.);
        for delta in [pinky, ring, middle, index] {
            assert!(delta.length() < 24.);
        }
    }
}
