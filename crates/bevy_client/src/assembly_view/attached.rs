//! Continuous masonry terraces with individually owned doors, roof tiles and cutaways.
use super::*;
use worldgen::regional::AttachedBay;

pub(super) fn dress(bay: AttachedBay, facade: &mut RegionalFacade, kit: &Kit) {
    // Neighbors share masonry and roof material. Door paint may vary by address.
    let wall = kit.style(Role::Wall);
    let brick = [0.66, 0.41, 0.32];
    facade.skin = std::array::from_fn(|i| 0.31 * wall.color[i] + 0.69 * brick[i]);
    facade.frame = mix_color(wall.accent, [0.81, 0.76, 0.64], 0.71);
    facade.street_face = if bay.sidewalk.y > bay.door.y { 2 } else { 0 };
    facade.compact_home = true;
    facade.finish = Surface::StripBrick;
}

pub(super) fn wall(
    batch: &mut Batch,
    bay: AttachedBay,
    floor: &FloorPlan,
    (point, edges): (Point, [bool; 4]),
    base: Vec3,
    facade: &RegionalFacade,
    lod: Lod,
) {
    if floor.cell(point) != Some(FloorCellKind::Wall) {
        return;
    }
    for (side, visible) in edges.into_iter().enumerate() {
        if !visible {
            continue;
        }
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let party = match side {
            1 => bay.party_walls[1],
            3 => bay.party_walls[0],
            _ => point.y != bay.min.y && point.y != bay.max.y - 1,
        };
        let face = FacadeFace {
            base: if party {
                base + rotation * Vec3::Z * 0.016
            } else {
                base
            },
            rotation,
        };
        if !party
            && facade
                .upper_front
                .draw(batch, &face, point, (floor.level, side, 0.), facade, lod)
        {
            continue;
        }
        let height = facade.storey_height;
        let tint = color(facade.skin, if party { 0.80 } else { 1.0 });
        let opening = if party {
            None
        } else {
            match compact::window_at(floor, point, side) {
                Some(RoomKind::Bath) => {
                    Some(Opening::new(Sash::Privacy, 0.61, 0.55, height * 0.71))
                }
                Some(_) => Some(facade.opening(0., false)),
                None => None,
            }
        };
        if let Some(opening) = opening {
            opening.wall(batch, &face, 0., height, tint, facade.finish);
            opening.fit(batch, &face, point, lod, facade.frame, facade.glazing);
        } else {
            face.wall_finish(batch, 0., height, tint, facade.finish);
        }
        if !party {
            face.panel(
                batch,
                Vec3::new(0., height - 0.08, -0.509),
                Vec2::new(1., 0.10),
                facade.frame,
            );
        }
    }
}

pub(super) fn entry(
    bay: AttachedBay,
    opening: &Entry,
    batch: &mut Batch,
    height: f32,
    lod: Lod,
    front: bool,
) {
    let accent = if bay.mirrored {
        [0.18, 0.32, 0.27]
    } else {
        [0.40, 0.24, 0.19]
    };
    opening.draw_with_skin(
        batch,
        height,
        lod,
        mix_color(opening.door.color, accent, 0.71),
    );
    if !front || height < 1.0 {
        return;
    }
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * opening.facing as f32);
    let mut block = |x, y, z, w, h, d, tint| {
        batch.oriented_box(
            opening.base + rotation * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            rotation,
            tint,
        )
    };
    let stone = mix_color(opening.wall.accent, [0.73, 0.68, 0.58], 0.75);
    let copper = mix_color(opening.door.accent, [0.24, 0.34, 0.31], 0.80);
    block(0.0, 0.07, -0.79, 1.48, 0.14, 0.58, stone);
    block(0.0, 0.028, -1.22, 1.64, 0.056, 0.28, stone);
    block(0.0, height - 0.21, -0.84, 1.60, 0.13, 0.70, copper);
    for x in [-0.61, 0.61] {
        block(x, height - 0.40, -0.66, 0.085, 0.28, 0.20, stone);
    }
    let paving = mix_color(opening.wall.color, [0.61, 0.59, 0.52], 0.79);
    for distance in 2..bay.door.y.abs_diff(bay.sidewalk.y) {
        block(0.0, 0.018, -(distance as f32), 1.16, 0.036, 0.96, paving);
    }
    if lod == Lod::Near {
        block(0.62, 1.73, -0.65, 0.16, 0.24, 0.15, [0.84, 0.76, 0.56, 1.0]);
        block(0.62, 1.89, -0.65, 0.20, 0.055, 0.20, copper);
    }
}

pub(super) fn roof(
    batch: &mut Batch,
    bay: AttachedBay,
    (p, edges): (Point, [bool; 4]),
    base: Vec3,
    facade: &RegionalFacade,
    kit: &Kit,
    lod: Lod,
) {
    let h = facade.wall_top();
    // Tile-relative arithmetic keeps the ridge and party seams exact at large coordinates.
    let depth = bay.max.y - bay.min.y;
    let y = (p.y - bay.min.y) as f32;
    let ridge = (depth - 1) as f32 * 0.5;
    let at = |x: f32, z: f32| {
        base + Vec3::new(
            x,
            h + 0.18 + (ridge + 0.5 - (y + z - ridge).abs()) * 0.33,
            z,
        )
    };
    let front = if p.y == bay.min.y { -0.66 } else { -0.50 };
    let back = if p.y == bay.max.y - 1 { 0.66 } else { 0.50 };
    let style = kit.style(Role::Roof);
    let slate = mix_color(style.color, [0.27, 0.30, 0.33], 0.72);
    let trim = mix_color(style.accent, [0.47, 0.49, 0.45], 0.73);
    let split = (ridge - y).clamp(front, back);
    for (za, zb) in [(front, split), (split, back)] {
        if za >= zb {
            continue;
        }
        if lod == Lod::Near {
            // Disjoint, course-sized slate faces follow both roof slopes across stream seams.
            for (course, (low, high)) in [(front, -0.18), (-0.18, 0.16), (0.16, back)]
                .into_iter()
                .enumerate()
            {
                let lo = za.max(low);
                let hi = zb.min(high);
                if lo >= hi {
                    continue;
                }
                let joint = if (p.y * 3 + course as i32).rem_euclid(2) == 0 {
                    -0.21
                } else {
                    0.23
                };
                for (piece, (left, right)) in [(-0.5, joint), (joint, 0.5)].into_iter().enumerate()
                {
                    let shade = 0.93
                        + 0.14
                            * unit(visual_sample(
                                0x21fb,
                                Point::new(2 * p.x + piece as i32, 3 * p.y + course as i32),
                            ));
                    let shingle = [slate[0] * shade, slate[1] * shade, slate[2] * shade, 1.0];
                    batch.surface_face(
                        [at(left, lo), at(left, hi), at(right, hi), at(right, lo)],
                        shingle,
                        super::Surface::RoofTile,
                    );
                }
            }
        } else {
            batch.surface_face(
                [at(-0.5, za), at(-0.5, zb), at(0.5, zb), at(0.5, za)],
                slate,
                super::Surface::RoofTile,
            );
        }
        for (west, x) in [(true, -0.5), (false, 0.5)] {
            if !edges[if west { 3 } else { 1 }] {
                continue;
            }
            let party = bay.party_walls[usize::from(!west)];
            let x = if party { x * 0.98 } else { x };
            let (a, b) = if west {
                (at(x, zb), at(x, za))
            } else {
                (at(x, za), at(x, zb))
            };
            batch.face(
                [
                    a,
                    b,
                    Vec3::new(b.x, base.y + h, b.z),
                    Vec3::new(a.x, base.y + h, a.z),
                ],
                color(facade.skin, 0.88),
            );
        }
    }
    for (side, z) in [(0, front), (2, back)] {
        if !edges[side] {
            continue;
        }
        let (a, b) = if side == 0 {
            (at(-0.5, z), at(0.5, z))
        } else {
            (at(0.5, z), at(-0.5, z))
        };
        if p.y == bay.min.y || p.y == bay.max.y - 1 {
            batch.face([a, b, b - Vec3::Y * 0.12, a - Vec3::Y * 0.12], trim);
        } else {
            let inset = Vec3::Z * (if side == 0 { 0.014 } else { -0.014 });
            let (a, b) = (a + inset, b + inset);
            batch.face(
                [
                    a,
                    b,
                    Vec3::new(b.x, base.y + h, b.z),
                    Vec3::new(a.x, base.y + h, a.z),
                ],
                color(facade.skin, 0.87),
            );
        }
    }
    if p.x == bay.min.x + 1 && p.y == bay.min.y + depth / 2 + 1 {
        let chimney = at(0.0, 0.0);
        batch.box_at(
            chimney + Vec3::Y * 0.39,
            Vec3::new(0.60, 1.12, 0.66),
            color(facade.skin, 0.85),
        );
        batch.box_at(chimney + Vec3::Y * 1.0, Vec3::new(0.72, 0.10, 0.78), trim);
        if lod == Lod::Near {
            batch.box_at(chimney + Vec3::Y * 1.13, Vec3::new(0.29, 0.16, 0.31), slate);
        }
    }
}
