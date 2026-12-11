//! A woven waiting mat and shaded task lamp for a furnished public reception.
use super::*;
use worldgen::PropSlot;
use worldgen::furnishing::dressing::{DressingKind, RoomDressing};
use worldgen::regional::OfficeStation;

fn neighbor(p: Point, facing: u8) -> Point {
    let (dx, dz) = SIDES[usize::from(facing % 4)];
    Point::new(p.x + dx, p.y + dz)
}

/// The left chair generates a single one-piece rug under the actual seat pair.
/// Its front band uses the unobstructed square where each visitor stands.
pub(super) fn rug(
    batch: &mut Batch,
    tenant: WorksTenant,
    floor: &FloorPlan,
    slot: &PropSlot,
    at: Vec3,
) {
    if !tenant.dressed_office
        || slot.role != PropRole::Chair
        || floor.cell(slot.point) != Some(FloorCellKind::Room(RoomKind::Reception))
    {
        return;
    }
    let seat = |p| {
        floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Reception))
            && floor
                .props
                .iter()
                .any(|s| s.point == p && s.role == PropRole::Chair && s.facing == slot.facing)
    };
    let right = (slot.facing + 1) % 4;
    let other = neighbor(slot.point, right);
    if !seat(other) || seat(neighbor(slot.point, right + 2)) || seat(neighbor(other, right)) {
        return;
    }
    for p in [slot.point, other] {
        let front = neighbor(p, slot.facing);
        if floor.cell(front) != Some(FloorCellKind::Room(RoomKind::Reception))
            || floor.props.iter().any(|s| s.point == front)
            || floor.edge_between(p, front).is_some()
        {
            return;
        }
    }
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    // Centered across both seats. The bound rear edge stops inside their cells,
    // 80 mm short of the wall. A 1.07 m forepart catches each pair of shoes.
    let center = at + turn * Vec3::new(0.50, 0.036, -0.325);
    let panel = |mesh: &mut Batch, x: f32, z: f32, w: f32, d: f32, y: f32, tint: [f32; 3]| {
        let point = |x, z| center + turn * Vec3::new(x, y, z);
        mesh.face(
            [
                point(x - w / 2., z - d / 2.),
                point(x - w / 2., z + d / 2.),
                point(x + w / 2., z + d / 2.),
                point(x + w / 2., z - d / 2.),
            ],
            color(tint, 1.),
        );
    };
    let binding = [0.242, 0.254, 0.248];
    let indigo = [0.314, 0.393, 0.415];
    let slate = [0.358, 0.435, 0.440];
    let flax = [0.625, 0.563, 0.452];
    let brick = [0.526, 0.374, 0.288];
    panel(batch, 0., 0., 1.92, 1.49, 0., binding);
    panel(batch, 0., 0., 1.875, 1.445, 0.001, flax);
    panel(batch, 0., 0., 1.831, 1.401, 0.002, indigo);
    for sign in [-1., 1.] {
        panel(batch, 0., sign * 0.599, 1.816, 0.028, 0.003, flax);
        panel(batch, 0., sign * 0.554, 1.816, 0.017, 0.003, brick);
        panel(batch, sign * 0.853, 0., 0.023, 1.173, 0.003, slate);
    }
    // Short stair-stepped lozenges are woven into the visible forepart and
    // mirrored at the back edge. The low contrast leaves the upholstery dominant.
    for end in [-1., 1.] {
        for i in -3_i32..=3 {
            let x = i as f32 * 0.235;
            let z = end * 0.464;
            for j in -2_i32..=2 {
                let w = (3 - j.abs()) as f32 * 0.027;
                panel(
                    batch,
                    x,
                    z + j as f32 * 0.022,
                    w,
                    0.022,
                    0.004,
                    if i % 2 == 0 { flax } else { slate },
                );
            }
            panel(batch, x, z, 0.026, 0.021, 0.005, brick);
        }
    }
    // A broad alternating twill band can still be distinguished at normal zoom.
    for i in -4_i32..=4 {
        panel(batch, 0., i as f32 * 0.086, 1.60, 0.018, 0.003, slate);
    }
}

/// Centered on the clear half of the 0.966 m lower worktop. The bonsai takes
/// its left rear corner and the live inventory tray uses the raised front ledge.
pub(in crate::assembly_view) fn counter_lamp(
    mesh: &mut Batch,
    mark: &RoomDressing,
    station: Option<OfficeStation>,
    turn: Quat,
    top: f32,
) {
    if mark.kind != DressingKind::Bonsai || station != Some(OfficeStation::ReceptionDesk) {
        return;
    }
    let mut m = office::Fixture {
        mesh,
        at: turn * Vec3::new(0.257, top, 0.182),
        turn,
    };
    let enamel = [0.211, 0.297, 0.292];
    let brass = [0.595, 0.462, 0.293];
    m.rings(
        [0., 0., 0.],
        Quat::IDENTITY,
        &[
            [0., 0.080, 0.073],
            [0.009, 0.084, 0.076],
            [0.030, 0.075, 0.067],
            [0.043, 0.047, 0.042],
        ],
        enamel,
    );
    m.rings(
        [0., 0., 0.],
        Quat::IDENTITY,
        &[
            [0.039, 0.042, 0.038],
            [0.049, 0.041, 0.037],
            [0.053, 0.017, 0.017],
            [0.258, 0.014, 0.014],
            [0.278, 0.034, 0.034],
        ],
        brass,
    );
    // Sloping linen gores surround a slightly wider lower hem. Construct an
    // open shade with a parchment lining, so its underside reads from the aisle.
    let rim = |i: usize, y: f32, r: f32| {
        let a = std::f32::consts::TAU * i as f32 / 20.;
        m.at + turn * Vec3::new(r * a.cos(), y, r * a.sin())
    };
    for i in 0..20 {
        let j = i + 1;
        let outside = if i % 2 == 0 {
            [0.849, 0.757, 0.574]
        } else {
            [0.786, 0.691, 0.522]
        };
        m.mesh.face(
            [
                rim(i, 0.235, 0.138),
                rim(i, 0.397, 0.080),
                rim(j, 0.397, 0.080),
                rim(j, 0.235, 0.138),
            ],
            color(outside, 1.),
        );
        m.mesh.face(
            [
                rim(j, 0.236, 0.133),
                rim(j, 0.397, 0.075),
                rim(i, 0.397, 0.075),
                rim(i, 0.236, 0.133),
            ],
            color([0.931, 0.829, 0.608], 1.),
        );
        for (y, r) in [(0.235, 0.139), (0.393, 0.0815)] {
            m.mesh.face(
                [
                    rim(i, y, r),
                    rim(i, y + 0.007, r),
                    rim(j, y + 0.007, r),
                    rim(j, y, r),
                ],
                color([0.655, 0.558, 0.416], 1.),
            );
        }
    }
    m.rings(
        [0., 0., 0.],
        Quat::IDENTITY,
        &[
            [0.271, 0.021, 0.021],
            [0.299, 0.039, 0.039],
            [0.325, 0.033, 0.033],
            [0.339, 0.012, 0.012],
        ],
        [0.955, 0.863, 0.659],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::furnishing::dressing::room_dressings;

    #[test]
    fn woven_mat_is_one_clear_panel_for_the_registered_visitor_pair() {
        for forward in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            for version in [52, 53, 54] {
                let tenant =
                    WorksTenant::new(WorksTenantKind::Office, Point::new(80, 96), forward, 19, 14)
                        .with_region_version(version);
                let b = tenant.plan();
                let f = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
                let mut panels = 0;
                for slot in &f.props {
                    let mut mesh = Batch::default();
                    rug(&mut mesh, tenant, f, slot, Vec3::ZERO);
                    if mesh.positions.is_empty() {
                        continue;
                    }
                    panels += 1;
                    assert_eq!(slot.role, PropRole::Chair);
                    let inverse = Quat::from_rotation_y(FRAC_PI_2 * f32::from(slot.facing));
                    for &p in &mesh.positions {
                        let q = inverse * Vec3::from_array(p);
                        assert!((-0.461..=1.461).contains(&q.x) && (-1.071..=0.421).contains(&q.z));
                        assert!((0.0359..0.042).contains(&q.y));
                    }
                    let other = neighbor(slot.point, slot.facing + 1);
                    let mut single = f.clone();
                    single.props.retain(|s| s.point != other);
                    let mut empty = Batch::default();
                    rug(&mut empty, tenant, &single, slot, Vec3::ZERO);
                    assert!(empty.positions.is_empty());
                }
                assert_eq!(panels, usize::from(version == 54));
            }
        }
    }

    #[test]
    fn lamp_uses_the_clear_counter_half_and_only_the_fitted_reception_plant() {
        let t = WorksTenant::new(WorksTenantKind::Office, Point::new(80, 96), [0, 1], 19, 14);
        let plan = t.plan();
        let f = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        assert!(room_dressings(170219, 53, &plan, f).is_empty());
        let marks = room_dressings(170219, 54, &plan, f);
        let mut lamps = 0;
        for mark in marks {
            for station in [
                Some(OfficeStation::ReceptionDesk),
                Some(OfficeStation::ClerkDesk),
                None,
            ] {
                let mut mesh = Batch::default();
                counter_lamp(&mut mesh, &mark, station, Quat::IDENTITY, 0.851);
                if mesh.positions.is_empty() {
                    continue;
                }
                lamps += 1;
                assert_eq!(
                    (mark.kind, station),
                    (DressingKind::Bonsai, Some(OfficeStation::ReceptionDesk))
                );
                // Clear of the maximum bonsai canopy (+0.037 x), the raised
                // counter lip (z <= -0.046) and the shelf inventory (-x,-z).
                for [x, y, z] in mesh.positions {
                    assert!((0.116..0.399).contains(&x) && (0.041..0.323).contains(&z));
                    assert!((0.850..1.255).contains(&y));
                }
            }
        }
        assert_eq!(lamps, 1);
    }
}
