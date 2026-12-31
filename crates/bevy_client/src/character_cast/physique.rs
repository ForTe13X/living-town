//! Fit skin, the privacy wrap and clothing in the same bind space. The
//! source body-only shapes also move wrists and feet away from their joints.
//! Leave those channels off and keep a small, shared set of fitted meshes.
use bevy::{mesh::VertexAttributeValues, prelude::*};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) enum Build {
    #[default]
    Regular,
    Slender,
    Full,
    BroadShoulders,
    BroadHips,
}

impl Build {
    pub fn from_soma([_, bmi, muscle, shoulder, hip, _]: [f32; 6]) -> Self {
        let mass = 0.74 * bmi + 0.26 * muscle;
        let taper = 0.52 * shoulder + 0.28 * muscle - 0.55 * hip;
        if mass.abs().max(taper.abs()) < 0.206 {
            Self::Regular
        } else if mass.abs() >= taper.abs() {
            if mass > 0. { Self::Full } else { Self::Slender }
        } else if taper > 0. {
            Self::BroadShoulders
        } else {
            Self::BroadHips
        }
    }

    // Width and depth deltas from the hips through waist and chest.
    // The first and last sections return to the same knee and neck.
    fn sections(self) -> [Vec2; 5] {
        let bands = match self {
            Self::Regular => [[0.; 2]; 3],
            Self::Slender => [[-0.082, -0.071], [-0.111, -0.095], [-0.065, -0.08]],
            Self::Full => [[0.074, 0.095], [0.124, 0.145], [0.054, 0.088]],
            Self::BroadShoulders => [[-0.036, -0.021], [-0.046, 0.006], [0.091, 0.104]],
            Self::BroadHips => [[0.089, 0.073], [-0.043, -0.031], [-0.056, -0.031]],
        };
        let [hips, waist, chest] = bands.map(Vec2::from_array);
        [Vec2::ZERO, hips, waist, chest, Vec2::ZERO]
    }

    pub fn fitted(self, mut mesh: Mesh) -> Mesh {
        self.fit(&mut mesh);
        if let Err(e) = mesh.generate_skinned_mesh_bounds() {
            bevy::log::warn_once!("Cannot update fitted skin bounds: {e:?}");
        }
        mesh
    }

    /// Apply once on a cache miss, after cutting and before skin bounds
    /// or cloth links. Vertex order, UVs, expression deltas and pins stay put.
    pub fn fit(self, mesh: &mut Mesh) {
        if self == Self::Regular {
            return;
        }
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let sections = self.sections();
        let mut frames = Vec::new();
        for (i, p) in points.iter_mut().enumerate() {
            let Some((point, frame)) = reshape(&sections, Vec3::from_array(*p)) else {
                continue;
            };
            *p = point.to_array();
            frames.push((i, frame));
        }
        if let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            for &(i, j) in &frames {
                let n = Vec3::from_array(normals[i]);
                normals[i] = (j.inverse().transpose() * n).normalize_or(n).to_array();
            }
        }
        if let Some(VertexAttributeValues::Float32x4(tangents)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT)
        {
            for (i, j) in frames {
                let t = Vec4::from_array(tangents[i]);
                tangents[i] = (j * t.truncate())
                    .normalize_or(t.truncate())
                    .extend(t.w)
                    .to_array();
            }
        }
    }
}

// Smoothstep and its spatial derivative. A continuously varying
// Jacobian keeps highlight bands aligned across section boundaries.
fn ramp(at: f32, from: f32, to: f32) -> (f32, f32) {
    let t = ((at - from) / (to - from)).clamp(0., 1.);
    (t * t * (3. - 2. * t), 6. * t * (1. - t) / (to - from))
}

fn reshape(bands: &[Vec2; 5], p: Vec3) -> Option<(Vec3, Mat3)> {
    const Y: [f32; 5] = [0.49, 0.863, 1.073, 1.314, 1.465];
    if !(Y[0]..Y[4]).contains(&p.y) || p.x.abs() >= 0.36 {
        return None;
    }
    let i = Y.partition_point(|&y| y <= p.y) - 1;
    let (t, slope) = ramp(p.y, Y[i], Y[i + 1]);
    let scale = bands[i].lerp(bands[i + 1], t);
    let dy = (bands[i + 1] - bands[i]) * slope;
    let (amount, rate) = ramp(p.x.abs(), 0.36, 0.205);
    let dx = rate * p.x.signum();
    let dist = Vec2::new(p.x, p.z - 0.018);
    let change = scale * dist;
    let jac = Mat3::from_cols(
        Vec3::new(1. + amount * scale.x + change.x * dx, 0., change.y * dx),
        Vec3::new(amount * dist.x * dy.x, 1., amount * dist.y * dy.y),
        Vec3::Z * (1. + amount * scale.y),
    );
    Some((p + Vec3::new(change.x, 0., change.y) * amount, jac))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fitting_is_continuous_with_no_foldovers_and_leaves_sockets_in_place() {
        for build in [
            Build::Slender,
            Build::Full,
            Build::BroadHips,
            Build::BroadShoulders,
        ] {
            let bands = build.sections();
            for joint in [
                Vec3::new(0., 1.60, 0.04),
                Vec3::new(-0.52, 1.02, 0.02),
                Vec3::new(0.13, 0.07, 0.01),
            ] {
                assert!(reshape(&bands, joint).is_none());
            }
            for i in -34..35 {
                for j in 50..146 {
                    let p = Vec3::new(i as f32 * 0.01, j as f32 * 0.01, 0.14);
                    let (v, frame) = reshape(&bands, p).expect("torso");
                    assert!((v - p).length() < 0.034 && frame.determinant() > 0.60);
                    // Inverse-transpose shading must stay perpendicular
                    // to the actual displaced surface on either side.
                    let n = frame.inverse().transpose() * Vec3::Z;
                    let sample = |delta| reshape(&bands, p + delta).expect("local support").0;
                    for axis in [Vec3::X, Vec3::Y] {
                        let d = axis * 0.0005;
                        let tangent = (sample(d) - sample(-d)).normalize();
                        assert!(n.dot(tangent).abs() < 0.001);
                    }
                }
            }
        }
    }
}
