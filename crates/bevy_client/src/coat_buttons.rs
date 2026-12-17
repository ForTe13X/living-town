//! The HM08 primitives named "Belt" contain three or four loose coat buttons.
//! Keep the original disks, align each with its placket and weight it like
//! the coat underneath. This runs once per mesh in the portrait cache.
use super::{Mesh, Quat, Vec3, VertexAttributeValues};

// Centre Y, old Z, coat Z (millimetres), dz/dy, and per mille for
// hips, spine, left + right shoulder. The chest takes the remainder.
// Sampled by intersecting the centre line with the frontmost coat triangle
// in bind space and interpolating its joint weights at that point.
struct Pin(f32, f32, f32, f32, [u16; 4]);

fn pins(name: &str) -> &'static [Pin] {
    if name.starts_with("char_claire_parisian_") {
        return &[
            Pin(1270.37, 67.54, 53.58, -0.515, [0, 2, 10, 10]),
            Pin(1165.37, 80.21, 76.91, -0.030, [5, 250, 0, 0]),
            Pin(1060.37, 79.70, 76.38, 0.028, [50, 813, 0, 0]),
        ];
    }
    if name.starts_with("char_marcus_engineer_") {
        return &[
            Pin(1436.58, 37.15, -5.65, -0.384, [0, 0, 57, 56]),
            Pin(1331.58, 37.15, 19.28, -0.173, [2, 102, 0, 0]),
            Pin(1226.58, 37.15, 22.50, 0.033, [21, 584, 0, 0]),
            Pin(1121.58, 37.15, 19.78, -0.129, [63, 876, 0, 0]),
        ];
    }
    if name.starts_with("char_elena_alpine_") {
        return &[
            Pin(1304.14, 59.44, 51.23, -0.496, [0, 2, 13, 13]),
            Pin(1199.14, 79.24, 75.89, -0.025, [4, 221, 0, 0]),
            Pin(1094.14, 78.93, 75.79, 0.025, [45, 789, 0, 0]),
            Pin(989.14, 78.05, 74.97, 0.021, [199, 741, 0, 0]),
        ];
    }
    if name.starts_with("char_julien_parisian_") {
        return &[
            Pin(1419.21, 36.68, -4.09, -0.421, [0, 0, 55, 54]),
            Pin(1314.21, 36.68, 20.43, -0.081, [2, 114, 0, 0]),
            Pin(1209.21, 36.68, 20.99, 0.046, [23, 608, 0, 0]),
            Pin(1104.21, 36.68, 16.89, -0.107, [363, 637, 0, 0]),
        ];
    }
    &[]
}

const DISK: usize = 74;

pub(super) fn fit(name: &str, mesh: &mut Mesh) -> bool {
    let pins = pins(name);
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return false;
    };
    let Some(VertexAttributeValues::Uint16x4(j)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        return false;
    };
    if pins.is_empty()
        || p.len() != DISK * pins.len()
        || j.len() != p.len()
        || j.iter().flatten().any(|&v| !matches!(v, 0 | 9 | 10))
    {
        return false;
    }
    let mut out = Vec::with_capacity(p.len());
    let mut joints = Vec::with_capacity(p.len());
    let mut weights = Vec::with_capacity(p.len());
    for (&Pin(y, old, front, slope, [hip, spine, left, right]), disk) in
        pins.iter().zip(p.chunks_exact(DISK))
    {
        let center = Vec3::new(0., y, old) * 0.001;
        let turn = Quat::from_rotation_x(slope.atan());
        // Seat 1.47 mm of the 3.57 mm half-thickness into the wool.
        let pin = Vec3::new(0., y, front) * 0.001 + turn * Vec3::Z * 0.0021;
        let (idx, shares) = if left + right > 0 {
            (
                [10, 9, 11, 21],
                [1000 - spine - left - right, spine, left, right],
            )
        } else {
            ([10, 9, 0, 0], [1000 - spine - hip, spine, hip, 0])
        };
        for &v in disk {
            let local = Vec3::from_array(v) - center;
            if !local.is_finite() || local.length_squared() > 0.010_f32.powi(2) {
                return false;
            }
            out.push((pin + turn * local).to_array());
            joints.push(idx);
            weights.push(shares.map(|s| f32::from(s) * 0.001));
        }
    }
    if let Some(VertexAttributeValues::Float32x3(n)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
        for (row, pin) in n.chunks_exact_mut(DISK).zip(pins) {
            let turn = Quat::from_rotation_x(pin.3.atan());
            for normal in row {
                *normal = (turn * Vec3::from_array(*normal)).to_array();
            }
        }
    }
    if let Some(VertexAttributeValues::Float32x4(t)) = mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT) {
        for (row, pin) in t.chunks_exact_mut(DISK).zip(pins) {
            let turn = Quat::from_rotation_x(pin.3.atan());
            for [x, y, z, _] in row {
                [*x, *y, *z] = (turn * Vec3::new(*x, *y, *z)).to_array();
            }
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, out);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(joints),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
    #[test]
    fn each_placket_uses_its_own_depth_and_influences() {
        for name in [
            "char_claire_parisian_",
            "char_elena_alpine_",
            "char_julien_parisian_",
            "char_marcus_engineer_",
        ] {
            let rows = pins(name);
            let p: Vec<_> = rows
                .iter()
                .flat_map(|a| [[0., a.0 * 0.001, a.1 * 0.001]; DISK])
                .collect();
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_JOINT_INDEX,
                VertexAttributeValues::Uint16x4(vec![[10, 0, 0, 0]; p.len()]),
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
            assert!(!fit("unsupported", &mut mesh));
            assert!(fit(name, &mut mesh));
            let Some(VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            let Some(VertexAttributeValues::Float32x4(w)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                panic!()
            };
            for (row, pin) in p.chunks_exact(DISK).zip(rows) {
                let contact = Vec3::new(0., pin.0, pin.2) * 0.001;
                let n = Vec3::new(0., -pin.3, 1.).normalize();
                assert!((Vec3::from_array(row[0]) - contact - n * 0.0021).length() < 0.00001);
            }
            assert!(w.iter().all(|v| (v.iter().sum::<f32>() - 1.).abs() < 1e-5));
            let lower = *w.last().expect("button sampled at the lower placket");
            if name == "char_julien_parisian_" {
                let s = super::super::front::placket_spine(rows.last().unwrap().0 * 0.001);
                assert_eq!(lower[0], 0.);
                assert!((lower[1] - s).abs() < 0.0005);
                assert!((lower[2] - (1. - s)).abs() < 0.0005);
            } else {
                assert!(lower[1] > 0.7);
            }
        }
    }
}
