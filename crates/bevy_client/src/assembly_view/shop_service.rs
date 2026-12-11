//! Finishes along the open ground-floor service lane behind a shop.
use super::*;
use worldgen::regional::ShopAccess;

pub(super) fn rear_court(access: &ShopAccess) -> bool {
    access.rises_toward_frontage() || access.is_transverse_rear_court()
}

/// One exterior wall mounting and a real occupied merchandise slot in the same shop.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShopDisplay {
    pub wall: Point,
    pub outward: Point,
    pub goods: Point,
}

impl ShopDisplay {
    pub(crate) fn at(version: u32, access: &ShopAccess, grade: &FloorPlan) -> Option<Self> {
        if version < worldgen::regional::TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION
            || !rear_court(access)
        {
            return None;
        }
        let distance = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        let goods = grade
            .props
            .iter()
            .filter(|s| {
                grade.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Retail))
                    && matches!(
                        s.role,
                        worldgen::PropRole::Table | worldgen::PropRole::Shelf
                    )
            })
            .min_by_key(|s| {
                (
                    s.role != worldgen::PropRole::Shelf,
                    distance(s.point, access.shop_entrance),
                    s.point,
                )
            })?
            .point;
        let flank = (access.resident_entrance.x - access.shop_entrance.x).signum();
        let (wall, outward) = grade
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Wall)
            .flat_map(|c| {
                SIDES.map(|(x, y)| {
                    (
                        c.point,
                        Point::new(x, y),
                        Point::new(c.point.x + x, c.point.y + y),
                    )
                })
            })
            .filter(|&(_, _, q)| {
                (access.is_exterior_stair_cell(q, 0)
                    && grade.cell(q) == Some(FloorCellKind::Room(RoomKind::Circulation)))
                    || (grade.cell(q).is_none() && access.resident_approach.contains(&q))
            })
            .filter(|&(w, _, _)| {
                distance(w, access.dwelling_door.point) > 2
                    && distance(w, access.stockroom_door) > 1
            })
            .min_by_key(|&(w, n, q)| {
                (
                    n.x != flank,
                    !access.resident_approach.contains(&q),
                    distance(q, access.resident_entrance).abs_diff(5),
                    distance(w, access.shop_entrance),
                    w,
                    n,
                )
            })
            .map(|(w, n, _)| (w, n))?;
        Some(Self {
            wall,
            outward,
            goods,
        })
    }

    pub(crate) fn base(self) -> Vec3 {
        ground(self.wall) + ground(self.outward) * 0.755 + Vec3::Y * (FLOOR + 1.86)
    }
    pub(super) fn condenser(self, origin: Vec3) -> ModelPlacement {
        let n = ground(self.outward);
        ModelPlacement {
            role: Role::CourtyardCondenser,
            origin: self.base() - origin,
            rotation: Quat::from_rotation_y(n.x.atan2(n.z)),
            scale: 1.,
        }
    }
    pub(super) fn brackets(self, mesh: &mut Batch, origin: Vec3, kit: &Kit) {
        let mount = self.condenser(origin);
        let metal = mix_color(kit.style(Role::Wall).accent, [0.29, 0.32, 0.30], 0.75);
        for side in [-0.32, 0.32] {
            for (offset, size) in [
                (Vec3::new(side, -0.045, 0.), Vec3::new(0.058, 0.09, 0.51)),
                (Vec3::new(side, -0.17, -0.22), Vec3::new(0.062, 0.34, 0.065)),
            ] {
                mesh.oriented_box(
                    mount.origin + mount.rotation * offset,
                    size,
                    mount.rotation,
                    metal,
                );
            }
        }
    }
}

pub(super) fn flat_finish(
    mesh: &mut Batch,
    floor: &FloorPlan,
    translation: Vec3,
    room: RoomKind,
    kit: &Kit,
) {
    let finish = kit.style(Role::Floor);
    let timber = mix_color(kit.style(Role::Wall).accent, [0.43, 0.46, 0.38], 0.65);
    for cell in &floor.cells {
        if cell.kind != FloorCellKind::Room(room) {
            continue;
        }
        let at = ground(cell.point) + translation + Vec3::Y * 0.035;
        match room {
            RoomKind::Kitchen | RoomKind::Bath => {
                let tile = mix_color(finish.color, [0.77, 0.79, 0.69], 0.82);
                mesh.horizontal(at, Vec2::splat(0.999), [0.48, 0.51, 0.47, 1.]);
                for x in [-0.25, 0.25] {
                    for z in [-0.25, 0.25] {
                        mesh.horizontal(at + Vec3::new(x, 0.004, z), Vec2::splat(0.481), tile);
                    }
                }
            }
            RoomKind::Rest => {
                let pile = mix_color(finish.accent, [0.50, 0.47, 0.41], 0.86);
                mesh.horizontal(at, Vec2::splat(1.), pile);
            }
            _ => {}
        }
    }
    if room != RoomKind::Kitchen {
        return;
    }
    for slot in floor.props.iter().filter(|s| {
        s.role == worldgen::PropRole::Counter
            && floor.cell(s.point) == Some(FloorCellKind::Room(room))
    }) {
        // Hang the cupboards against an actual wall behind the fixture, clear of its working side.
        let Some(&(dx, dy)) = SIDES.iter().find(|&&(dx, dy)| {
            floor.cell(Point::new(slot.point.x + dx, slot.point.y + dy))
                == Some(FloorCellKind::Wall)
        }) else {
            continue;
        };
        let back = Vec3::new(dx as f32, 0., dy as f32);
        let rot = Quat::from_rotation_y(back.x.atan2(back.z));
        let at = ground(slot.point) + translation + back * 0.37;
        let mut part = |x, y, z, w, h, d, c| {
            mesh.oriented_box(at + rot * Vec3::new(x, y, z), Vec3::new(w, h, d), rot, c)
        };
        part(0., 1.29, 0.095, 0.9, 0.54, 0.08, [0.67, 0.73, 0.70, 1.]);
        for x in [-0.24, 0.24] {
            part(x, 1.77, 0., 0.465, 0.40, 0.26, timber);
            part(
                x * 0.42,
                1.67,
                -0.143,
                0.048,
                0.073,
                0.033,
                [0.78, 0.78, 0.67, 1.],
            );
        }
    }
}

pub(super) fn pavement(mesh: &mut Batch, access: &ShopAccess, point: Point, base: Vec3, kit: &Kit) {
    let stone = kit.style(Role::Floor);
    let aggregate = mix_color(stone.color, [0.64, 0.58, 0.47], 0.79);
    let variation =
        0.95 + (point.x.wrapping_add(point.y.wrapping_mul(3)).rem_euclid(7) as f32) * 0.012;
    mesh.horizontal(
        base + Vec3::Y * 0.017,
        Vec2::splat(1.),
        color([aggregate[0], aggregate[1], aggregate[2]], variation),
    );
    // Seed loose aggregate in each metre. The tile borders share one level.
    let mut bits =
        (point.x as u32).wrapping_mul(1597334677) ^ (point.y as u32).wrapping_mul(3812015801);
    for n in 0..12 {
        bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
        let dx = ((bits >> 8) & 255) as f32 / 265. - 0.48;
        let dz = ((bits >> 20) & 255) as f32 / 265. - 0.48;
        let tint = if n % 3 == 0 {
            [0.53, 0.49, 0.41, 1.]
        } else {
            [0.69, 0.64, 0.53, 1.]
        };
        mesh.horizontal(
            base + Vec3::new(dx, 0.020, dz),
            Vec2::new(0.023, 0.036),
            tint,
        );
    }
    // A flush drain along the outer walk leaves every supported surface clear.
    let Some(curb) = access.resident_approach.first() else {
        return;
    };
    if point.x == curb.x && (point.y - curb.y).rem_euclid(5) == 2 {
        let edge = (curb.x - access.shop_entrance.x).signum() as f32;
        let at = base + Vec3::new(edge * 0.32, 0.028, 0.);
        let iron = mix_color(stone.accent, [0.22, 0.25, 0.24], 0.78);
        mesh.horizontal(at, Vec2::new(0.20, 0.49), iron);
        for bar in -3..=3 {
            mesh.horizontal(
                at + Vec3::new(0., 0.004, bar as f32 * 0.060),
                Vec2::new(0.16, 0.021),
                color([aggregate[0], aggregate[1], aggregate[2]], 0.88),
            );
        }
    }
}

pub(super) fn lane_wall(
    levels: &mut ExteriorLevels,
    access: &ShopAccess,
    point: Point,
    base: Vec3,
    height: f32,
    kit: &Kit,
) {
    let masonry = kit.style(Role::Wall);
    let brick = mix_color(masonry.color, [0.54, 0.34, 0.25], 0.62);
    let coping = mix_color(masonry.accent, [0.42, 0.40, 0.34], 0.67);
    for (side, &(dx, dy)) in SIDES.iter().enumerate() {
        let next = Point::new(point.x + dx, point.y + dy);
        if !access.is_exterior_stair_cell(next, 0) {
            continue;
        }
        let rot = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let face = FacadeFace {
            base,
            rotation: rot,
        };
        // The wall's existing windows and door openings remain clear above the masonry plinth.
        for story in 0..=1 {
            let batch = levels.at(story);
            let y = height * f32::from(story);
            face.panel(
                batch,
                Vec3::new(0., y + 0.35, -0.514),
                Vec2::new(1., 0.70),
                coping,
            );
            for course in 0..4 {
                let mid = y + 0.09 + course as f32 * 0.166;
                if course % 2 == 0 {
                    for x in [-0.25, 0.25] {
                        face.panel(
                            batch,
                            Vec3::new(x, mid, -0.518),
                            Vec2::new(0.485, 0.151),
                            brick,
                        );
                    }
                } else {
                    for (x, width) in [(-0.377, 0.232), (0., 0.487), (0.377, 0.232)] {
                        face.panel(
                            batch,
                            Vec3::new(x, mid, -0.518),
                            Vec2::new(width, 0.151),
                            brick,
                        );
                    }
                }
            }
        }
        let frontage_depth = (point.y - access.shop_entrance.y).abs();
        if frontage_depth % 5 == 2 {
            let mesh = levels.at(0);
            let mut part = |x, y, z, w, h, d, c| {
                mesh.oriented_box(base + rot * Vec3::new(x, y, z), Vec3::new(w, h, d), rot, c)
            };
            let steel = mix_color(masonry.accent, [0.25, 0.32, 0.31], 0.72);
            part(-0.33, 1.08, -0.549, 0.046, 2.16, 0.075, steel);
            part(-0.33, 0.95, -0.59, 0.24, 0.38, 0.13, steel);
            part(-0.33, 1.08, -0.667, 0.16, 0.04, 0.022, coping);
            part(
                -0.28,
                2.01,
                -0.601,
                0.17,
                0.28,
                0.15,
                [0.97, 0.83, 0.52, 1.],
            );
            part(-0.28, 2.18, -0.606, 0.25, 0.068, 0.28, steel);
        }
    }
}
