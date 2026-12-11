//! One-cell stock samples on the trade showroom's carpet; each leaves room for
//! the associated live stock tray at its right-hand side.
use super::*;

pub(in crate::assembly_view) fn eligible(
    tenant: WorksTenant,
    point: Point,
    role: PropRole,
    room: Option<FloorCellKind>,
) -> bool {
    tenant.kind == WorksTenantKind::Retail
        && matches!(role, PropRole::Chair | PropRole::Table)
        && room == Some(FloorCellKind::Room(RoomKind::Retail))
        && !tenant.showroom_entry_tile(point)
}

pub(in crate::assembly_view) const STAND: Vec3 = Vec3::new(0.353, 0.599, 0.);
pub(in crate::assembly_view) const TRAY: Vec2 = Vec2::new(0.225, 0.52);

pub(super) fn draw(
    b: &mut Batch,
    tenant: WorksTenant,
    slot: &worldgen::PropSlot,
    fixtures: &[worldgen::PropSlot],
    at: Vec3,
) {
    let chair = slot.role == PropRole::Chair;
    let quarter_turns = if chair { 2.0 } else { 0.0 } - f32::from(slot.facing);
    let turn = Quat::from_rotation_y(FRAC_PI_2 * quarter_turns);
    let pos = |x, y, z| at + turn * Vec3::new(x, y, z);
    let block = |b: &mut Batch, x, y, z, w, h, d, t| {
        b.oriented_box(pos(x, y, z), Vec3::new(w, h, d), turn, t)
    };
    let frame = color([0.37, 0.24, 0.15], 1.);
    let wood = color([0.69, 0.48, 0.29], 1.);
    // The narrow stock plinth fits the same one-square occupied footprint.
    if !chair {
        block(b, STAND.x, 0.028, 0., 0.22, 0.052, 0.49, frame);
        block(
            b,
            STAND.x,
            0.30,
            0.,
            0.082,
            0.55,
            0.20,
            color([0.44, 0.42, 0.38], 1.),
        );
        block(b, STAND.x, STAND.y - 0.041, 0., TRAY.x, 0.055, TRAY.y, wood);
    }
    let (x, z) = coordinates(tenant, slot.point);
    let index = if chair {
        0
    } else if fixtures.iter().any(|fixture| {
        fixture.role == PropRole::Chair
            && slot.point.x.abs_diff(fixture.point.x) + slot.point.y.abs_diff(fixture.point.y) == 1
    }) {
        2
    } else {
        (x.div_euclid(5) + z.div_euclid(4)).rem_euclid(5)
    };
    let key = visual_sample(0x0e7a43, slot.point);
    let cloth = color(
        [
            [0.75, 0.29, 0.16],
            [0.31, 0.42, 0.51],
            [0.77, 0.62, 0.39],
            [0.48, 0.51, 0.33],
        ][(key % 4) as usize],
        1.,
    );
    let dark = [cloth[0] * 0.68, cloth[1] * 0.68, cloth[2] * 0.68, 1.];
    let cx = if chair { 0.0 } else { -0.13 };
    match index {
        0 | 3 => {
            for x in [cx - 0.245, cx + 0.245] {
                for z in [-0.26, 0.22] {
                    block(b, x, 0.07, z, 0.064, 0.14, 0.066, frame);
                }
            }
            block(b, cx, 0.237, 0., 0.683, 0.29, 0.72, dark);
            cushion(
                b,
                pos(cx, 0.42, 0.03),
                turn,
                Vec3::new(0.54, 0.124, 0.54),
                cloth,
            );
            cushion(
                b,
                pos(cx, 0.661, -0.272),
                turn * Quat::from_rotation_x(-0.115),
                Vec3::new(0.63, 0.53, 0.16),
                cloth,
            );
            for x in [cx - 0.287, cx + 0.287] {
                cushion(
                    b,
                    pos(x, 0.459, 0.013),
                    turn,
                    Vec3::new(0.116, 0.30, 0.66),
                    dark,
                );
            }
        }
        1 | 4 => {
            let high = if index == 1 { 1.31 } else { 0.83 };
            let paint = if index == 1 {
                wood
            } else {
                color([0.70, 0.69, 0.57], 1.)
            };
            block(b, cx, 0.080, 0., 0.58, 0.16, 0.43, frame);
            block(b, cx, high * 0.5 + 0.07, 0., 0.64, high - 0.10, 0.48, frame);
            for i in 0..3 {
                let unit = (high - 0.19) / 3.;
                let y = 0.17 + (i as f32 + 0.5) * unit;
                block(b, cx, y, 0.254, 0.60, unit - 0.024, 0.044, paint);
                block(
                    b,
                    cx,
                    y + 0.04,
                    0.285,
                    0.145,
                    0.024,
                    0.030,
                    color([0.53, 0.52, 0.43], 1.),
                );
            }
            block(b, cx, high + 0.02, 0., 0.69, 0.065, 0.54, paint);
        }
        _ => {
            for x in [cx - 0.238, cx + 0.238] {
                for z in [-0.197, 0.197] {
                    block(b, x, 0.31, z, 0.046, 0.58, 0.055, frame);
                }
            }
            block(b, cx, 0.52, 0., 0.55, 0.108, 0.47, frame);
            block(b, cx, 0.608, 0., 0.65, 0.059, 0.57, wood);
            block(b, cx, 0.207, 0., 0.50, 0.04, 0.42, wood);
        }
    }
}

fn cushion(b: &mut Batch, c: Vec3, turn: Quat, size: Vec3, paint: Tint) {
    let corners = [
        (-0.42, -0.50),
        (-0.50, -0.40),
        (-0.50, 0.40),
        (-0.42, 0.50),
        (0.42, 0.50),
        (0.50, 0.40),
        (0.50, -0.40),
        (0.42, -0.50),
    ];
    let ring = |scale: f32, y: f32| {
        corners
            .map(|(x, z)| c + turn * Vec3::new(x * size.x * scale, y * size.y, z * size.z * scale))
    };
    let rings = [
        ring(0.87, -0.50),
        ring(1., -0.29),
        ring(1., 0.29),
        ring(0.86, 0.50),
    ];
    for pair in rings.windows(2) {
        for i in 0..8 {
            let j = (i + 1) % 8;
            b.face([pair[0][i], pair[0][j], pair[1][j], pair[1][i]], paint);
        }
    }
    let top = rings[3];
    for i in 1..7 {
        b.face([top[0], top[i], top[i + 1], top[0]], paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::PropSlot;

    #[test]
    fn catalog_furniture_fits_its_occupied_cell_on_every_bearing() {
        for inward in [[0, 1], [1, 0], [-1, 0], [0, -1]] {
            let tenant =
                WorksTenant::new(WorksTenantKind::Retail, Point::new(6, 3), inward, 19, 17);
            let sales = Some(FloorCellKind::Room(RoomKind::Retail));
            for role in [PropRole::Chair, PropRole::Table] {
                assert!(!eligible(tenant, tenant.point(0, 2), role, sales));
                for depth in 4..12 {
                    let p = tenant.point(2, depth);
                    assert!(eligible(tenant, p, role, sales));
                    assert!(!eligible(
                        tenant,
                        p,
                        role,
                        Some(FloorCellKind::Room(RoomKind::Storage))
                    ));
                    for facing in 0..4 {
                        let slot = PropSlot {
                            point: p,
                            role,
                            facing,
                        };
                        let mut b = Batch::default();
                        draw(&mut b, tenant, &slot, &[slot], Vec3::ZERO);
                        assert!(!b.positions.is_empty());
                        assert!(
                            b.positions
                                .iter()
                                .all(|p| p[0].abs() < 0.5 && p[2].abs() < 0.5)
                        );
                    }
                }
            }
        }
    }
}
