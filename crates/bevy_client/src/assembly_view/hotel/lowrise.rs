use super::*;
use worldgen::{
    PropRole,
    hall_hotel::{HallHotelProgram, HallHotelSpace as Space},
};
pub(super) fn finish(s: Space) -> HotelSpace {
    match s {
        Space::Hall => HotelSpace::Hall,
        Space::Guest { index } => HotelSpace::Guest { index },
        Space::Bath { index } => HotelSpace::Bath { index },
        Space::Dining => HotelSpace::Dining,
        Space::Kitchen => HotelSpace::Kitchen,
        Space::Office => HotelSpace::Staff,
        Space::Laundry => HotelSpace::Kitchen,
        Space::Storage => HotelSpace::Storage,
        Space::StaffLiving => HotelSpace::Lounge,
        Space::StaffRest => HotelSpace::Staff,
        Space::StaffBath => HotelSpace::Staff,
    }
}
pub(in crate::assembly_view) fn shell(
    plan: &BuildingPlan,
    building: &worldgen::regional::HallHotelBuilding,
    world: &Sandbox,
    coord: ChunkCoord,
    kit: &Kit,
    lod: Lod,
) -> BuildingGeometry {
    let mut result = BuildingGeometry {
        exterior: ExteriorLevels::new(3),
        ..default()
    };
    let Some(stack) = &plan.resolved_storeys else {
        return result;
    };
    let p = Finishes::new(kit);
    let origin = ground(coord.origin());
    let site = building.site;
    if coord == site.entrance.chunk() {
        let apron = result.exterior.at(0);
        for (min, max) in building.parking_bays() {
            let center = (ground(min) + ground(max) - Vec3::new(1., 0., 1.)) * 0.5 - origin;
            let narrow_x = max.x - min.x == 3;
            let side = if narrow_x { Vec3::X } else { Vec3::Z };
            let size = if narrow_x {
                Vec2::new(0.075, 4.8)
            } else {
                Vec2::new(4.8, 0.075)
            };
            for side_sign in [-1., 1.] {
                apron.horizontal(
                    center + side * side_sign * 1.46 + Vec3::Y * 0.072,
                    size,
                    color([0.81, 0.77, 0.62], 1.),
                );
            }
        }
    }
    let compact = site.program == HallHotelProgram::Compact32;
    let ends = site.exterior_doors(world.seed());
    for f in &stack.floors {
        let z = f.level;
        let y = FLOOR + storey_elevation(plan.kind, z);
        let h = FLOOR + storey_elevation(plan.kind, z + 1) - y;
        for e in &f.edges {
            let (a, b) = match (f.cell(e.a), f.cell(e.b)) {
                (Some(_), None) => (e.a, e.b),
                (None, Some(_)) => (e.b, e.a),
                _ => continue,
            };
            if a.chunk() != coord {
                continue;
            }
            let face = face_at(a, b, origin, y);
            let m = result.exterior.at(z as u8);
            let room = site.space_at(world.seed(), a, z);
            let public = matches!(room, Some(Space::Hall | Space::Dining));
            let timber = if compact { p.cloth } else { p.frame };
            let bay = (a.x + a.y).rem_euclid(4) == 0;
            match e.kind {
                FloorEdgeKind::Door { anchor } => {
                    entrance(
                        m,
                        &face,
                        &p,
                        world.door_open_at(StoreyPosition {
                            point: anchor,
                            level: z,
                        }),
                        h,
                    );
                    if a == site.entrance {
                        marquee(m, &face, &p);
                    } else if ends.iter().any(|&(p, _)| p == a) {
                        block(m, &face, [0., 2.36, -0.92], [1.36, 0.16, 0.92], timber);
                        block(
                            m,
                            &face,
                            [0.33, 1.95, -0.53],
                            [0.12, 0.22, 0.12],
                            p.porcelain,
                        );
                    }
                }
                kind => {
                    let facade = if z == 0 && !compact {
                        p.brick
                    } else if z == 0 {
                        shade(p.stone, 0.80)
                    } else if compact {
                        shade(p.brick, 0.82)
                    } else {
                        p.stone
                    };
                    let finish = if (z == 0 && !compact) || (z != 0 && compact) {
                        Surface::StripBrick
                    } else {
                        Surface::Siding
                    };
                    if kind != FloorEdgeKind::Window {
                        face.wall_finish(m, 0., h, facade, finish);
                    }
                    if kind == FloorEdgeKind::Window {
                        let opening =
                            hotel_window(h, room.map(self::finish), if public { 0 } else { 2 });
                        opening.wall(m, &face, 0., h, facade, finish);
                        opening.fit(m, &face, a, lod, p.frame, p.glass);
                        if !public && lod == Lod::Near {
                            block(
                                m,
                                &face,
                                [0., 0.46, -0.59],
                                [0.65, 0.30, 0.20],
                                shade(p.frame, 0.9),
                            );
                            for x in [-0.18, -0.08, 0.02, 0.12, 0.22] {
                                block(m, &face, [x, 0.46, -0.699], [0.023, 0.20, 0.018], p.stone);
                            }
                        }
                    }
                    if bay && (z == 0 || compact) {
                        block(
                            m,
                            &face,
                            [-0.44, h * 0.5, -0.54],
                            [0.12, h, 0.13],
                            shade(p.stone, 0.89),
                        );
                    }
                    if z == 0 && public {
                        block(m, &face, [0., h - 0.24, -0.83], [1.02, 0.16, 0.70], timber);
                        block(m, &face, [0., h - 0.34, -1.14], [1.0, 0.08, 0.065], p.brass);
                    }
                }
            }
            block(m, &face, [0., h - 0.1, -0.54], [1., 0.16, 0.13], timber);
        }
        let above = stack.floor(z + 1);
        for c in f
            .cells
            .iter()
            .filter(|c| c.point.chunk() == coord && above.is_none_or(|u| u.cell(c.point).is_none()))
        {
            let at = c.point;
            let m = result.exterior.at((z + 1) as u8);
            let roof = ground(at) - origin + Vec3::Y * (y + h);
            m.horizontal(
                roof,
                Vec2::ONE,
                shade(
                    p.frame,
                    if (at.x + at.y).rem_euclid(8) == 0 {
                        0.91
                    } else {
                        0.82
                    },
                ),
            );
            for (dx, dy) in SIDES {
                let q = Point::new(at.x + dx, at.y + dy);
                if f.cell(q).is_none() {
                    let face = face_at(at, q, origin, y + h);
                    block(m, &face, [0., 0.18, -0.42], [1.01, 0.36, 0.18], p.stone);
                    block(m, &face, [0., 0.38, -0.42], [1.04, 0.055, 0.24], p.frame);
                }
            }
        }
    }
    if let Some((min, max)) = site.service_roof_bounds() {
        for x in min.x..max.x {
            for y in min.y..max.y {
                let q = Point::new(x, y);
                if q.chunk() != coord {
                    continue;
                }
                let m = result.exterior.at(3);
                let base = ground(q) - origin + Vec3::Y * (FLOOR + storey_elevation(plan.kind, 3));
                if x == min.x || x + 1 == max.x || y == min.y || y + 1 == max.y {
                    m.box_at(base + Vec3::Y * 0.48, Vec3::new(1., 0.96, 1.), p.brick);
                }
                m.horizontal(base + Vec3::Y * 1.0, Vec2::ONE, p.frame);
            }
        }
    }
    result
}
pub(super) fn water_closet(m: &mut Batch, f: &FacadeFace, p: &Finishes) {
    block(m, f, [0., 0.18, 0.01], [0.27, 0.35, 0.41], p.porcelain);
    block(m, f, [0., 0.39, 0.08], [0.47, 0.12, 0.56], p.porcelain);
    block(m, f, [0., 0.451, 0.10], [0.30, 0.01, 0.35], p.glass);
    block(m, f, [0., 0.63, -0.22], [0.48, 0.42, 0.19], p.porcelain);
    block(m, f, [0.13, 0.73, -0.11], [0.08, 0.025, 0.035], p.brass);
}
pub(super) fn fixture(
    m: &mut Batch,
    f: &FacadeFace,
    space: Option<Space>,
    role: PropRole,
    p: &Finishes,
) -> bool {
    let mut piece = |c, s, t| block(m, f, c, s, t);
    match (space, role) {
        (Some(Space::StaffBath), PropRole::Counter) => {
            water_closet(m, f, p);
        }
        (Some(Space::Guest { index }), PropRole::Cot) => {
            piece([0., 0.23, 0.], [0.87, 0.42, 0.97], p.wood);
            piece([0., 0.49, 0.], [0.91, 0.16, 0.99], p.porcelain);
            piece(
                [0., 0.59, 0.13],
                [0.92, 0.075, 0.67],
                shade(p.cloth, 0.83 + 0.06 * f32::from(index % 4)),
            );
            piece([0., 0.633, 0.29], [0.92, 0.019, 0.09], p.brass);
            for x in [-0.21, 0.21] {
                piece([x, 0.61, -0.29], [0.35, 0.105, 0.22], p.porcelain);
            }
            piece([0., 0.64, -0.475], [0.96, 1.02, 0.06], p.wood);
            piece([0., 0.87, -0.432], [0.77, 0.36, 0.029], p.cloth);
        }
        (Some(Space::Guest { .. } | Space::StaffRest), PropRole::Table) => {
            for x in [-0.34, 0.34] {
                piece([x, 0.35, 0.], [0.07, 0.66, 0.49], p.wood);
            }
            piece([0., 0.71, 0.], [0.89, 0.08, 0.54], p.wood);
            piece([0., 0.79, -0.05], [0.30, 0.06, 0.21], p.frame);
            piece([0., 0.91, -0.07], [0.048, 0.25, 0.045], p.frame);
            piece([0., 1.09, -0.08], [0.58, 0.37, 0.057], p.frame);
            piece([0., 1.09, -0.045], [0.51, 0.30, 0.018], p.glass);
        }
        (Some(Space::Laundry), PropRole::Counter) => {
            piece([0., 0.48, 0.], [0.85, 0.92, 0.72], p.porcelain);
            piece([0., 0.43, 0.376], [0.53, 0.49, 0.04], p.frame);
            piece([0., 0.43, 0.40], [0.41, 0.36, 0.018], p.glass);
            piece([0.28, 0.80, 0.38], [0.085, 0.085, 0.042], p.frame);
        }
        _ => return false,
    }
    true
}
