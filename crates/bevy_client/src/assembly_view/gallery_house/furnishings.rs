use super::*;

pub(super) fn floor(mesh: &mut Batch, at: Vec3, p: Point, room: RoomKind, index: usize) {
    let timber = [[0.70, 0.51, 0.32], [0.64, 0.45, 0.29], [0.74, 0.57, 0.40]][index];
    if matches!(room, RoomKind::Rest | RoomKind::Living) {
        mesh.horizontal(at, Vec2::ONE, color([0.40, 0.29, 0.20], 1.));
        for row in 0..4 {
            let z = -0.375 + 0.25 * row as f32;
            let end = (p.x + 3 * p.y + row).rem_euclid(3) == 0;
            let shade = 0.87 + 0.19 * unit(visual_sample(row as u64 * 79, p));
            let strips: &[(f32, f32)] = if end {
                &[(-0.25, 0.482), (0.25, 0.482)]
            } else {
                &[(0., 0.998)]
            };
            for &(x, w) in strips {
                mesh.horizontal(
                    at + Vec3::new(x, 0.008, z),
                    Vec2::new(w, 0.237),
                    color(timber, shade),
                );
            }
        }
    } else {
        mesh.horizontal(at, Vec2::ONE, color([0.49, 0.51, 0.46], 1.));
        let shades = if room == RoomKind::Bath {
            [[0.66, 0.79, 0.74], [0.81, 0.84, 0.73]]
        } else {
            [[0.80, 0.73, 0.59], [0.88, 0.83, 0.70]]
        };
        for x in 0..2 {
            for z in 0..2 {
                mesh.horizontal(
                    at + Vec3::new(-0.25 + x as f32 * 0.5, 0.008, -0.25 + z as f32 * 0.5),
                    Vec2::splat(0.474),
                    color(shades[(x + z) % 2], 1.),
                );
            }
        }
    }
}

pub(super) fn rug(mesh: &mut Batch, center: Vec3, size: Vec2, scheme: Tint) {
    let cream = color([0.88, 0.78, 0.60], 1.);
    let gold = color([0.80, 0.48, 0.25], 1.);
    mesh.horizontal(center, size, scheme);
    mesh.horizontal(center + Vec3::Y * 0.002, size - Vec2::splat(0.15), cream);
    mesh.horizontal(center + Vec3::Y * 0.004, size - Vec2::splat(0.22), scheme);
    for x in [-0.30, 0., 0.30] {
        let at = center + Vec3::new(x * size.x, 0.008, 0.);
        for (scale, tint, dy) in [(1., cream, 0.), (0.73, gold, 0.002), (0.35, scheme, 0.004)] {
            let k = size.y * 0.34 * scale;
            let v = at + Vec3::Y * dy;
            mesh.face(
                [
                    v - Vec3::X * k * 0.7,
                    v + Vec3::Z * k,
                    v + Vec3::X * k * 0.7,
                    v - Vec3::Z * k,
                ],
                tint,
            );
        }
    }
}

impl Face<'_> {
    // A profile revolved about Y produces soft pillows, rounded cookware and a lamp shade.
    fn turned(&mut self, pos: [f32; 3], span: [f32; 3], rings: &[(f32, f32)], tint: Tint) {
        let point = |theta: f32, y: f32, r: f32| {
            self.at
                + self.turn
                    * (Vec3::from(pos)
                        + Vec3::from(span) * Vec3::new(theta.sin() * r, y, theta.cos() * r))
        };
        for segment in rings.windows(2) {
            let [(y0, r0), (y1, r1)] = [segment[0], segment[1]];
            for i in 0..12 {
                let a = i as f32 * std::f32::consts::TAU / 12.;
                let b = (i + 1) as f32 * std::f32::consts::TAU / 12.;
                self.mesh.face(
                    [
                        point(a, y0, r0),
                        point(b, y0, r0),
                        point(b, y1, r1),
                        point(a, y1, r1),
                    ],
                    tint,
                );
            }
        }
    }
}

pub(super) fn bed(b: &mut Face, front_clear: bool, back_clear: bool, scheme: Tint) {
    let oak = color([0.53, 0.35, 0.23], 1.);
    let cream = color([0.94, 0.88, 0.72], 1.);
    let gold = color([0.82, 0.53, 0.31], 1.);
    let foot = if front_clear { -0.66 } else { -0.47 };
    let head = if back_clear { 0.66 } else { 0.47 };
    let mid = (foot + head) * 0.5;
    let len = head - foot;
    for x in [-0.34, 0.34] {
        for z in [foot + 0.10, head - 0.10] {
            b.block([x, 0.12, z], [0.11, 0.24, 0.11], oak);
        }
    }
    b.block([0., 0.26, mid], [0.94, 0.18, len], oak);
    b.block([0., 0.40, mid], [0.90, 0.16, len - 0.03], cream);
    b.block([0., 0.54, head - 0.03], [0.96, 0.88, 0.08], oak);
    for x in [-0.31, -0.16, 0., 0.16, 0.31] {
        b.block([x, 0.72, head - 0.082], [0.043, 0.35, 0.035], gold);
    }
    b.turned(
        [0., 0.48, head - 0.24],
        [0.39, 0.18, 0.179],
        &[(0., 0.80), (0.40, 1.), (0.85, 0.82), (1., 0.38), (1.01, 0.)],
        cream,
    );
    // Piece the quilt over a folded, cambered surface, so its pattern also reads in shadow.
    let end = head - 0.37;
    let quilt = [cream, scheme, gold, color([0.69, 0.78, 0.67], 1.)];
    let coord = |x: f32, z: f32| {
        b.at + b.turn
            * Vec3::new(
                x,
                0.50 + 0.059 * (1. - (x / 0.47).powi(2)) + 0.02 * ((z - foot) * 15.).cos(),
                z,
            )
    };
    for i in 0..6 {
        for j in 0..6 {
            let x = -0.47 + i as f32 * 0.94 / 6.;
            let z = foot + (end - foot) * j as f32 / 6.;
            let x1 = x + 0.94 / 6.;
            let z1 = z + (end - foot) / 6.;
            b.mesh.face(
                [coord(x, z), coord(x, z1), coord(x1, z1), coord(x1, z)],
                quilt[(i + 2 * j) % 4],
            );
        }
    }
    for x in [-0.455, 0.455] {
        b.block(
            [x, 0.426, (end + foot) * 0.5],
            [0.035, 0.13, end - foot],
            scheme,
        );
    }
    b.block([0., 0.56, end - 0.028], [0.94, 0.09, 0.095], cream);
}

pub(super) fn cookware(b: &mut Face) {
    let enamel = color([0.83, 0.36, 0.19], 1.06);
    let steel = color([0.80, 0.81, 0.70], 1.14);
    b.turned(
        [-0.16, 0.91, -0.10],
        [0.148, 0.20, 0.148],
        &[(0., 0.83), (0.10, 0.96), (0.81, 1.), (0.89, 1.05)],
        enamel,
    );
    b.turned(
        [-0.16, 1.084, -0.10],
        [0.155, 0.075, 0.155],
        &[(0., 1.), (0.38, 0.91), (0.70, 0.45), (0.70, 0.)],
        steel,
    );
    b.block([-0.16, 1.151, -0.10], [0.09, 0.045, 0.042], enamel);
    for x in [-0.34, 0.02] {
        b.block([x, 1.03, -0.10], [0.08, 0.039, 0.048], steel);
    }
    for x in [-0.23, -0.08, 0.08, 0.23] {
        b.block([x, 0.774, -0.407], [0.053, 0.06, 0.034], steel);
    }
}

/// Rounded upholstery with a narrow contrasting welt around its widest part.
fn cushion(b: &mut Face, half: Vec3, cloth: Tint, welt: Tint) {
    let levels = [
        (-1., 0.86),
        (-0.62, 0.97),
        (-0.14, 1.),
        (0.04, 1.),
        (0.62, 0.96),
        (1., 0.83),
        (1., 0.),
    ];
    let point = |i: usize, (y, radius): (f32, f32)| {
        let angle = i as f32 * std::f32::consts::TAU / 20.;
        let (sin, cos) = angle.sin_cos();
        let round = |v: f32| v.signum() * v.abs().sqrt();
        b.at + b.turn * (half * Vec3::new(round(sin) * radius, y, round(cos) * radius))
    };
    let bottom = point(0, (-1., 0.));
    for i in 0..20 {
        b.mesh.face(
            [bottom, point(i + 1, levels[0]), point(i, levels[0]), bottom],
            cloth,
        );
    }
    for (layer, pair) in levels.windows(2).enumerate() {
        let tint = if layer == 2 { welt } else { cloth };
        for i in 0..20 {
            b.mesh.face(
                [
                    point(i, pair[0]),
                    point(i + 1, pair[0]),
                    point(i + 1, pair[1]),
                    point(i, pair[1]),
                ],
                tint,
            );
        }
    }
}

pub(super) fn reading_chair(b: &mut Face, cloth: Tint) {
    let oak = color([0.58, 0.38, 0.22], 1.);
    let welt = color([0.86, 0.73, 0.51], 1.);
    const ARM_POST_OFFSET: f32 = 318. / 1000.;
    let corners: [(f32, f32); 4] = [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)];
    // Square feet stay level on the floor as they splay away from the seat.
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            let ring = |cx: f32, y: f32, cz: f32, r: f32| {
                corners.map(|(dx, dz)| b.at + b.turn * Vec3::new(cx + dx * r, y, cz + dz * r))
            };
            b.mesh.surface_prism(
                ring(x * 0.35, 0., z * 0.345, 0.021),
                ring(x * 0.293, 0.37, z * 0.25, 0.036),
                oak,
                Surface::Oak,
            );
        }
        b.block(
            [x * ARM_POST_OFFSET, 0.469, -0.18],
            [0.047, 0.292, 0.052],
            oak,
        );
        b.block(
            [x * ARM_POST_OFFSET, 0.497, 0.24],
            [0.047, 0.36, 0.052],
            oak,
        );
        b.block([x * 0.326, 0.625, 0.015], [0.076, 0.045, 0.57], oak);
    }
    b.block([0., 0.352, 0.], [0.68, 0.084, 0.60], oak);
    // In the fixture frame the aisle is -Z. Tip the back away from the reader.
    let at = b.at + b.turn * Vec3::new(0., 0.454, -0.035);
    let mut seat = Face {
        mesh: b.mesh,
        at,
        turn: b.turn,
    };
    cushion(&mut seat, Vec3::new(0.31, 0.064, 0.327), cloth, welt);
    let at = b.at + b.turn * Vec3::new(0., 0.738, 0.265);
    let mut back = Face {
        mesh: b.mesh,
        at,
        turn: b.turn * Quat::from_rotation_x(-1.37),
    };
    cushion(&mut back, Vec3::new(0.334, 0.066, 0.331), cloth, welt);
}

/// Dress the procedural table in its own facing frame. The optional glTF
/// replacement has no declared support surface for loose objects.
pub(super) fn tabletop(b: &mut Face, style: &Style, work_side: bool, sample: u64, scheme: Tint) {
    if style.model.is_some() {
        return;
    }
    let [width, height, depth] = style.size;
    let ribbed = style.variant == Variant::Ribbed;
    // fixture() puts a raised rectangular inset on the ribbed tabletop.
    // Place the lamp base entirely on this inset and reserve its shade width.
    let lx = width * 0.19;
    let lz = depth * 0.12;
    let base_fits = if ribbed {
        lx + 0.094 <= width * 0.35 && 0.094 <= depth * 0.15
    } else {
        lx + 0.094 <= width * 0.5 && lz + 0.094 <= depth * 0.5
    };
    if base_fits {
        let top = if ribbed { height * 1.0245 } else { height };
        let at = b.at + b.turn * Vec3::new(lx, top, lz);
        let mut lamp = Face {
            mesh: b.mesh,
            at,
            turn: b.turn,
        };
        let brass = color([0.79, 0.62, 0.38], 1.1);
        lamp.turned(
            [0., 0., 0.],
            [0.094, 0.04, 0.094],
            &[(0., 1.), (1., 0.8), (1., 0.)],
            brass,
        );
        lamp.block([0., 0.14, 0.], [0.028, 0.28, 0.028], brass);
        lamp.turned(
            [0., 0.25, 0.],
            [0.146, 0.18, 0.146],
            &[(0., 1.), (1., 0.62), (1., 0.)],
            color([0.97, 0.82, 0.60], 1.2),
        );
    }
    // The front strip stays at the base tabletop height for every variant.
    // Both settings fit a 24 x 20 cm rectangle, clear of the lamp and inset.
    let x = -width * 0.22;
    let z = -depth * 0.255;
    if !work_side
        || x - 0.12 < -width * 0.5
        || z - 0.10 < -depth * 0.5
        || (ribbed && z + 0.10 > -depth * 0.03)
        || (base_fits && x + 0.12 >= lx - 0.146)
    {
        return;
    }
    let at = b.at + b.turn * Vec3::new(x, height, z);
    let mut setting = Face {
        mesh: b.mesh,
        at,
        turn: b.turn,
    };
    let ivory = color([0.94, 0.86, 0.69], 1.06);
    match sample % 5 {
        0 => {}
        1 | 3 => {
            // Low saucer, footed stoneware cup, loop handle and a dark tea surface.
            setting.turned(
                [0., 0., 0.],
                [0.096, 0.018, 0.096],
                &[(0., 0.58), (0.64, 1.), (1., 0.95), (0.48, 0.46), (0.48, 0.)],
                ivory,
            );
            setting.turned(
                [0., 0.009, 0.],
                [0.064, 0.091, 0.064],
                &[
                    (0., 0.57),
                    (0.13, 0.62),
                    (0.79, 0.98),
                    (1., 1.),
                    (1., 0.90),
                    (0.84, 0.86),
                ],
                scheme,
            );
            setting.turned(
                [0., 0.009 + 0.091 * 0.84, 0.],
                [0.056, 0.001, 0.056],
                &[(0., 1.), (0., 0.)],
                color([0.28, 0.13, 0.055], 1.),
            );
            for y in [0.040, 0.081] {
                setting.block([0.075, y, 0.], [0.055, 0.012, 0.015], scheme);
            }
            setting.block([0.098, 0.061, 0.], [0.012, 0.052, 0.015], scheme);
        }
        _ => {
            // Open field notebook, ruled pages and a rust-coloured ribbon.
            setting.block([0., 0.009, 0.], [0.24, 0.018, 0.19], scheme);
            for side in [-1., 1.] {
                setting.block([side * 0.058, 0.026, 0.], [0.111, 0.016, 0.18], ivory);
                for line in 0..3 {
                    setting.block(
                        [side * 0.057, 0.035, -0.043 + line as f32 * 0.028],
                        [0.067, 0.002, 0.004],
                        color([0.37, 0.40, 0.39], 0.95),
                    );
                }
            }
            setting.block(
                [0.009, 0.035, 0.055],
                [0.013, 0.002, 0.089],
                color([0.70, 0.30, 0.16], 1.),
            );
        }
    }
}

pub(super) fn wall_storage(b: &mut Face, kitchen: bool, scheme: Tint) {
    let bone = color([0.91, 0.86, 0.72], 1.);
    let brass = color([0.82, 0.61, 0.34], 1.);
    let oak = color([0.56, 0.36, 0.23], 1.);
    if kitchen {
        b.block([0., 1.20, 0.47], [0.94, 0.56, 0.04], bone);
        for x in [-0.32, 0., 0.32] {
            b.block([x, 1.20, 0.445], [0.012, 0.54, 0.012], oak);
        }
        for y in [1.08, 1.31] {
            b.block([0., y, 0.445], [0.94, 0.013, 0.012], oak);
        }
        b.block([0., 1.50, 0.38], [0.94, 0.065, 0.22], oak);
        b.block(
            [0., 1.46, 0.33],
            [0.74, 0.018, 0.056],
            color([1., 0.88, 0.57], 1.3),
        );
        for (x, h, tint) in [
            (-0.29, 0.20, brass),
            (-0.06, 0.24, bone),
            (0.25, 0.19, scheme),
        ] {
            b.turned(
                [x, 1.535, 0.36],
                [0.076, h, 0.076],
                &[(0., 0.84), (0.08, 1.), (0.88, 1.), (1., 0.80), (1., 0.)],
                tint,
            );
            b.block([x, 1.55 + h, 0.36], [0.13, 0.027, 0.13], oak);
        }
    } else {
        b.block([0., 1.47, 0.46], [0.81, 0.69, 0.07], brass);
        b.block(
            [0., 1.47, 0.415],
            [0.73, 0.61, 0.035],
            color([0.65, 0.80, 0.81], 1.12),
        );
        b.block([0., 1.07, 0.40], [0.86, 0.055, 0.20], oak);
        b.block([-0.23, 1.139, 0.41], [0.11, 0.083, 0.10], scheme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrange(style: &Style, work: bool, choice: u64) -> Vec<[f32; 3]> {
        let mut mesh = Batch::default();
        let mut face = Face {
            mesh: &mut mesh,
            at: Vec3::ZERO,
            turn: Quat::IDENTITY,
        };
        tabletop(&mut face, style, work, choice, [1.; 4]);
        mesh.positions
    }

    #[test]
    fn chair_sits_on_four_feet_with_its_high_back_opposite_the_aisle() {
        for (facing, (dx, dz)) in SIDES.into_iter().enumerate() {
            let mut mesh = Batch::default();
            let mut face = Face {
                mesh: &mut mesh,
                at: Vec3::ZERO,
                turn: Quat::from_rotation_y(-FRAC_PI_2 * facing as f32),
            };
            reading_chair(&mut face, [1.; 4]);
            let mut feet = std::collections::BTreeSet::new();
            let mut high_back = 0;
            for [x, y, z] in mesh.positions {
                assert!(y >= 0. && x.abs() < 0.5 && z.abs() < 0.5);
                if y == 0. {
                    feet.insert((x > 0., z > 0.));
                }
                if y > 0.93 {
                    assert!(x * dx as f32 + z * (dz as f32) < -0.18);
                    high_back += 1;
                }
            }
            assert_eq!(feet.len(), 4);
            assert!(high_back > 0);
        }
    }

    #[test]
    fn table_settings_touch_the_support_and_leave_lamp_and_aisle_clear() {
        for kit in ["coastal", "survey"] {
            let kit = Kit::builtin(kit).unwrap();
            let style = kit.style(Role::Table);
            let [width, height, depth] = style.size;
            let mut table = Batch::default();
            fixture(
                &mut table,
                ModelPlacement {
                    role: Role::Table,
                    origin: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: 1.,
                },
                style,
            );
            let support = table
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::MIN, f32::max);
            let lamp = arrange(style, true, 0);
            assert!(!lamp.is_empty());
            let lamp_bottom = lamp.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            assert!((support - lamp_bottom).abs() < 0.00001);
            assert_eq!(arrange(style, false, 1), lamp);
            let lamp_left = lamp.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
            for choice in [1, 2] {
                let all = arrange(style, true, choice);
                let extra = all.strip_prefix(lamp.as_slice()).unwrap();
                let bottom = extra.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                assert!((bottom - height).abs() < 0.00001);
                assert!(extra.iter().all(|p| p[0] < lamp_left
                    && p[0].abs() < width * 0.5
                    && p[2].abs() < depth * 0.5
                    && p[2] < -depth * 0.03));
            }
            let mut imported = style.clone();
            imported.model = Some("replacement.glb".into());
            assert!(arrange(&imported, true, 1).is_empty());
            let mut narrow = style.clone();
            narrow.size = [0.12, 0.57, 0.18];
            assert!(arrange(&narrow, true, 2).is_empty());
        }
    }
}
