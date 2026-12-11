use super::*;

const TOP: f32 = 1.123;
const DEPTH: f32 = 0.384;
const WIDTH: f32 = 0.853;
const BOARD_DEPTH: f32 = 0.204;

pub(super) fn eligible(
    collection_house: bool,
    room: RoomKind,
    role: PropRole,
    mark: &RoomDressing,
    kit: &Kit,
) -> bool {
    collection_house
        && room == RoomKind::Kitchen
        && role == PropRole::Counter
        && mark.kind == DressingKind::Earthenware
        && kit.style(Role::Counter).model.is_none()
}

pub(super) fn pottery(lateral: i8) -> Vec3 {
    Vec3::new(f32::from(lateral) * 0.10, TOP, DEPTH)
}

pub(super) fn stock() -> (Vec3, Vec2) {
    (Vec3::new(0.263, TOP, DEPTH), Vec2::new(0.284, 0.167))
}

/// The turned feet land behind the appliance. All four rings and the front controls remain clear.
pub(super) fn draw(mesh: &mut Batch, turn: Quat) {
    let steel = color([0.37, 0.43, 0.44], 1.);
    let enamel = color([0.72, 0.74, 0.65], 1.);
    let mut part = |x, y, z, w, h, d, material| {
        mesh.oriented_box(
            turn * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            turn,
            material,
        );
    };
    for x in [-0.364, 0.364] {
        part(x, 0.011, 0.466, 0.070, 0.022, 0.057, steel);
        part(x, 0.553, 0.466, 0.028, 1.104, 0.032, steel);
        part(x, 1.091, DEPTH, 0.036, 0.031, 0.190, steel);
    }
    part(0., TOP - 0.012, DEPTH, WIDTH, 0.024, BOARD_DEPTH, enamel);
    part(0., TOP + 0.014, 0.482, WIDTH, 0.038, 0.008, steel);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rear_ledge_bears_the_vessel_feet_and_goods_and_clears_all_four_cooking_rings() {
        let pot = pottery(-1);
        let (goods, area) = stock();
        let front = DEPTH - BOARD_DEPTH * 0.5;
        assert!(front > 0.180 + 0.198 * 0.5);
        assert!(pot.z - 0.085 >= front && pot.z + 0.096 <= DEPTH + BOARD_DEPTH * 0.5);
        assert!(pot.x - 0.171 >= -WIDTH * 0.5 && pot.x + 0.175 < goods.x - area.x * 0.5);
        assert!(goods.x + area.x * 0.5 < WIDTH * 0.5);
        assert_eq!(pot.y, goods.y);
        for facing in 0..4 {
            let turn = Quat::from_rotation_y(-FRAC_PI_2 * facing as f32);
            let mut mesh = Batch::default();
            draw(&mut mesh, turn);
            assert!(
                mesh.positions
                    .chunks_exact(4)
                    .any(|face| { face.iter().all(|p| (p[1] - TOP).abs() < 1e-5) })
            );
        }
    }
}
