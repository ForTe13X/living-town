//! A paper shade and a turned foot for the counter. The fitted checkout
//! already contains a register, a weighing pan and receipt paper.
use super::*;

const DESK_CORNER: Vec3 = Vec3::new(0.032, 0.940, -0.211);

fn profile(batch: &mut Batch, origin: Vec3, rings: &[(f32, f32, [f32; 3])], folds: bool) {
    const SIDES: usize = 32;
    for i in 0..SIDES {
        let point = |j: usize, r: (f32, f32, [f32; 3])| {
            let theta = (j % SIDES) as f32 * std::f32::consts::TAU / SIDES as f32;
            let (s, c) = theta.sin_cos();
            let radius = if folds && j % 2 == 1 {
                r.1 * 0.948
            } else {
                r.1
            };
            origin + Vec3::new(s * radius, r.0, c * radius)
        };
        let light = if !folds || i % 2 == 0 { 1.0 } else { 0.78 };
        for ring in rings.windows(2) {
            let (a, b) = (ring[0], ring[1]);
            let bottom = color(a.2, light);
            let top = color(b.2, light);
            batch.face_colors(
                [point(i, a), point(i + 1, a), point(i + 1, b), point(i, b)],
                [bottom, bottom, top, top],
            );
        }
    }
}

fn lamp(at: Vec3) -> (Batch, Batch) {
    let mut stem = Batch::default();
    let mut shade = Batch::default();
    let brass = [0.43, 0.255, 0.073];
    let base = [0.113, 0.081, 0.051];
    let binding = [0.12, 0.076, 0.038];
    profile(
        &mut stem,
        at,
        &[
            (0., 0.047, base),
            (0.011, 0.047, base),
            (0.015, 0.043, brass),
            (0.017, 0.026, brass),
            (0.028, 0.017, base),
            (0.034, 0.008, brass),
            (0.165, 0.007, brass),
            (0.171, 0.016, brass),
            (0.209, 0.016, base),
            (0.274, 0.005, base),
            (0.28, 0.009, brass),
            (0.288, 0.001, brass),
        ],
        false,
    );
    profile(
        &mut shade,
        at,
        &[
            (0.176, 0.067, binding),
            (0.181, 0.067, binding),
            (0.183, 0.066, [0.62, 0.28, 0.085]),
            (0.215, 0.057, [0.93, 0.605, 0.275]),
            (0.248, 0.047, [0.71, 0.37, 0.13]),
            (0.264, 0.041, [0.51, 0.25, 0.071]),
            (0.266, 0.041, binding),
            (0.27, 0.041, binding),
        ],
        true,
    );
    (stem, shade)
}

pub(super) fn place(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &ViewAssets,
    parent: Entity,
    fitted: bool,
    top_y: f32,
) {
    let at = if fitted {
        DESK_CORNER
    } else {
        Vec3::new(0.26, top_y, -0.2)
    };
    let (stem, shade) = lamp(at);
    cmd.spawn((
        Mesh3d(meshes.add(stem.into_mesh())),
        MeshMaterial3d(assets.material.clone()),
        Transform::IDENTITY,
        ChildOf(parent),
    ));
    // The street bulb is multiplied by the weather cycle. This small
    // interior diffuser has its own bounded luminance and warm spill.
    cmd.spawn((
        Mesh3d(meshes.add(shade.into_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        })),
        Transform::IDENTITY,
        ChildOf(parent),
        NotShadowCaster,
    ));
    cmd.spawn((
        PointLight {
            color: Color::srgb(1., 0.82, 0.59),
            // Keep a visible pool on the worktop without spilling the
            // warm hue over either face in the adjacent aisle.
            intensity: 3980.,
            range: 1.18,
            radius: 0.13,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(at + Vec3::Y * 0.304),
        ChildOf(parent),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shade_clears_the_till_and_the_stock_tray() {
        let (stem, shade) = lamp(DESK_CORNER);
        let (deck, extent) = super::super::super::compound_grocery::CHECKOUT_DECK;
        assert_eq!(DESK_CORNER.y, deck.y);
        for part in [stem, shade] {
            assert!(!part.indices.is_empty() && part.positions.len() < 1500);
            for [x, y, z] in part.positions {
                assert!(x > -0.073 && y >= deck.y);
                assert!(z > -0.283 && z < deck.z - extent.y * 0.5);
            }
            assert!(
                part.normals
                    .iter()
                    .all(|n| Vec3::from_array(*n).is_normalized())
            );
        }
    }
}
