//! Project surface and circulation finishes over the signed yard cells.
use super::*;
use worldgen::regional::{ConstructionFinish, RegionalWorld};

const SEDGE: &str = "kits/models/frontgarden151-sedge.glb";
const PAINT_HEIGHT: f32 = 0.004;
const WHEEL_OFFSET: f32 = 0.87;

pub(in crate::assembly_view) fn tile(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    yard: &ConstructionYard,
    role: ConstructionTile,
    point: Point,
    lod: Lod,
) {
    let floor = if role.is_building() {
        FLOOR
    } else {
        PAVEMENT_HEIGHT
    };
    let base = ground(point) - ground(point.chunk().origin()) + Vec3::Y * floor;
    let finish = yard.finish(point, role);
    let frame = Frame::new(yard);
    let seed = visual_sample(0xd649_53cb, yard.id);
    let (material, rgb) = palette(finish, role);
    let tint = color(rgb, 1.);
    let surface = geom.ground_surfaces.with(material);
    match finish {
        Some(ConstructionFinish::TruckPavement) if lod != Lod::Far => {
            driveway(surface, &yard.truck_route, point, base, tint);
        }
        Some(ConstructionFinish::GravelApron | ConstructionFinish::Verge) => {
            let tints = std::array::from_fn(|i| {
                loam_tint(seed, point, [(i % 3) as i32 - 1, (i / 3) as i32 - 1], tint)
            });
            surface.ground_patch(base, tints);
        }
        _ => surface.horizontal(base, Vec2::ONE, tint),
    }
    if finish == Some(ConstructionFinish::TruckPavement) {
        gravel_shoulder(geom, region, yard, point, base, seed);
    }

    let paint = base + Vec3::Y * PAINT_HEIGHT;
    match finish {
        Some(ConstructionFinish::Verge) if lod != Lod::Far => {
            let sample = visual_sample(seed, point);
            if sample % 5 < 3 {
                let yaw = unit(sample >> 8) * std::f32::consts::TAU;
                let scale = 0.62 + unit(sample >> 16) * 0.42;
                let offset = Vec3::new(
                    (unit(sample >> 24) - 0.5) * 0.29,
                    0.002,
                    (unit(sample >> 32) - 0.5) * 0.29,
                );
                geom.outdoor_imports.push(ImportedFixture {
                    path: SEDGE,
                    pose: Transform::from_translation(base + offset)
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(Vec3::splat(scale)),
                });
            }
        }
        Some(ConstructionFinish::Drainage) => {
            for edge in [-0.463, 0.463] {
                flat_rect(
                    &mut geom.decor,
                    paint + frame.inward * edge,
                    frame.across,
                    Vec2::new(1., 0.073),
                    color([0.49, 0.47, 0.40], 1.),
                );
            }
        }
        Some(ConstructionFinish::CrusherPad | ConstructionFinish::ServiceConcrete) | None => {
            let local = ground(point) - ground(yard.id);
            contraction_joint(&mut geom.decor, frame, local, base, role);
        }
        _ => {}
    }

    if matches!(
        role,
        ConstructionTile::Fixture(_) | ConstructionTile::OutdoorFixture
    ) {
        outline_equipment(&mut geom.decor, yard, frame, point, paint);
    } else if !role.blocks() {
        let routes = [
            (&yard.service_route, [0.69, 0.57, 0.35]),
            (&yard.operating_route, [0.45, 0.62, 0.60]),
        ];
        if let Some((route, ink)) = routes.into_iter().find(|(route, _)| route.contains(&point)) {
            walkway(&mut geom.decor, route, point, paint, color(ink, 1.));
        }
    }
    if point == yard.dock {
        dock_marks(&mut geom.decor, frame, paint);
    } else if finish == Some(ConstructionFinish::TruckPavement) && lod != Lod::Far {
        drive_arrow(&mut geom.decor, &yard.truck_route, point, paint);
    }
}

fn gravel_shoulder(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    yard: &ConstructionYard,
    point: Point,
    base: Vec3,
    seed: u64,
) {
    let neighbors = [
        [-1, -1],
        [0, -1],
        [1, -1],
        [-1, 0],
        [1, 0],
        [-1, 1],
        [0, 1],
        [1, 1],
    ]
    .map(|[dx, dz]| {
        let p = Point::new(point.x + dx, point.y + dz);
        region
            .construction_at(p)
            .is_some_and(|(_, other, role)| {
                other.id == yard.id
                    && other.finish(p, role) == Some(ConstructionFinish::GravelApron)
            })
            .then_some(Vec2::new(dx as f32, dz as f32))
    });
    if neighbors.iter().all(Option::is_none) {
        return;
    }
    let (_, gravel) = palette(
        Some(ConstructionFinish::GravelApron),
        ConstructionTile::Ground,
    );
    let tints = std::array::from_fn(|i| {
        let offsets = [(i % 3) as i32 - 1, (i / 3) as i32 - 1];
        let sample = Vec2::new(offsets[0] as f32, offsets[1] as f32) * 0.5;
        let mut tint = loam_tint(seed, point, offsets, color(gravel, 1.));
        tint[3] = shoulder_alpha(sample, &neighbors);
        tint
    });
    geom.ground_surfaces
        .with(Surface::YardGravelShoulder)
        .ground_patch(base + Vec3::Y * 0.002, tints);
}

fn shoulder_alpha(sample: Vec2, gravel: &[Option<Vec2>; 8]) -> f32 {
    gravel.iter().flatten().fold(0.0_f32, |alpha, &neighbor| {
        let distance = ((sample - neighbor).abs() - Vec2::splat(0.5))
            .max(Vec2::ZERO)
            .length();
        alpha.max((1. - distance / 0.46).clamp(0., 1.))
    })
}

fn palette(finish: Option<ConstructionFinish>, role: ConstructionTile) -> (Surface, [f32; 3]) {
    use ConstructionFinish::*;
    match finish {
        Some(GravelApron) => (Surface::YardGradedStone, [0.67, 0.64, 0.59]),
        Some(CrusherPad) => (Surface::YardSweptConcrete, [0.68, 0.66, 0.60]),
        Some(ServiceConcrete) => (Surface::YardSweptConcrete, [0.64, 0.62, 0.57]),
        Some(PedestrianConcrete) => (Surface::FrontageBroomConcrete, [0.68, 0.66, 0.60]),
        Some(TruckPavement) => (Surface::Asphalt, [0.56, 0.55, 0.52]),
        Some(Drainage) => (Surface::YardDrainStone, [0.70, 0.65, 0.57]),
        Some(Verge) => (Surface::Grass, [0.55, 0.60, 0.43]),
        None => {
            let rgb = match role {
                ConstructionTile::Room(RoomKind::Workshop)
                | ConstructionTile::Fixture(RoomKind::Workshop) => [0.59, 0.60, 0.59],
                ConstructionTile::Room(RoomKind::Storage)
                | ConstructionTile::Fixture(RoomKind::Storage) => [0.67, 0.63, 0.55],
                _ => [0.63, 0.61, 0.56],
            };
            (Surface::YardSweptConcrete, rgb)
        }
    }
}

fn contraction_joint(
    mesh: &mut Batch,
    frame: Frame,
    local: Vec3,
    base: Vec3,
    role: ConstructionTile,
) {
    if role.blocks() {
        return;
    }
    for axis in [frame.across, frame.inward] {
        if (local.dot(axis) as i32).rem_euclid(4) == 0 {
            flat_rect(
                mesh,
                base - axis * 0.485 + Vec3::Y * 0.0015,
                Vec3::Y.cross(axis),
                Vec2::new(1., 0.024),
                color([0.43, 0.41, 0.38], 1.),
            );
        }
    }
}

fn outline_equipment(
    mesh: &mut Batch,
    yard: &ConstructionYard,
    frame: Frame,
    point: Point,
    at: Vec3,
) {
    let row = |p| {
        let delta = ground(p) - ground(yard.machine.point);
        frame.across.dot(delta).abs() <= 1. && (-1. ..=0.).contains(&frame.inward.dot(delta))
    };
    let safety = color([0.72, 0.59, 0.32], 1.);
    for (x, z) in SIDES {
        if row(point) && row(Point::new(point.x + x, point.y + z)) {
            continue;
        }
        let outward = Vec3::new(x as f32, 0., z as f32);
        flat_rect(
            mesh,
            at + outward * 0.473,
            Vec3::Y.cross(outward),
            Vec2::new(0.97, 0.047),
            safety,
        );
    }
}

fn walkway(mesh: &mut Batch, route: &[Point], point: Point, at: Vec3, ink: Tint) {
    let half = 0.27;
    let inner = 0.24;
    for (dx, dz) in SIDES {
        let peer = Point::new(point.x + dx, point.y + dz);
        let axis = Vec3::new(dx as f32, 0., dz as f32);
        let side = Vec3::Y.cross(axis);
        if route
            .windows(2)
            .any(|edge| edge == [point, peer] || edge == [peer, point])
        {
            for offset in [-half, half] {
                flat_rect(
                    mesh,
                    at + axis * ((half + 0.5) * 0.5) + side * offset,
                    axis,
                    Vec2::new(0.5 - half, 0.042),
                    ink,
                );
            }
        } else {
            flat_rect(
                mesh,
                at + axis * half,
                side,
                Vec2::new(inner * 2., 0.042),
                ink,
            );
        }
    }
}

fn dock_marks(mesh: &mut Batch, frame: Frame, paint: Vec3) {
    let ink = color([0.78, 0.64, 0.34], 1.);
    for lateral in [-1.34, 1.34] {
        let side = paint + frame.across * lateral;
        flat_rect(mesh, side, frame.inward, Vec2::new(3.16, 0.085), ink);
        for end in [-1.55, 1.55] {
            flat_rect(
                mesh,
                side + frame.inward * end - frame.across * lateral.signum() * 0.21,
                frame.across,
                Vec2::new(0.42, 0.085),
                ink,
            );
        }
    }
}

fn drive_arrow(mesh: &mut Batch, route: &[Point], point: Point, at: Vec3) {
    let Some(index) = route.iter().position(|p| *p == point) else {
        return;
    };
    if index < 4 || index + 4 >= route.len() || index % 13 != 6 {
        return;
    }
    let before = ground(point) - ground(route[index - 1]);
    let forward = ground(route[index + 1]) - ground(point);
    if before != forward {
        return;
    }
    let side = Vec3::Y.cross(forward);
    let ink = color([0.73, 0.69, 0.58], 1.);
    flat_rect(
        mesh,
        at - forward * 0.14,
        forward,
        Vec2::new(0.58, 0.09),
        ink,
    );
    for wing in [-1., 1.] {
        let from = at + forward * 0.35;
        let to = at + forward * 0.08 + side * (wing * 0.23);
        let edge = to - from;
        flat_rect(
            mesh,
            (from + to) * 0.5,
            edge.normalize(),
            Vec2::new(edge.length(), 0.09),
            ink,
        );
    }
}

fn flat_rect(mesh: &mut Batch, at: Vec3, along: Vec3, size: Vec2, tint: Tint) {
    let u = along * (size.x * 0.5);
    let v = along.cross(Vec3::Y) * (size.y * 0.5);
    mesh.face([at - u - v, at - u + v, at + u + v, at + u - v], tint);
}

fn driveway(mesh: &mut Batch, route: &[Point], point: Point, at: Vec3, tint: Tint) {
    let tracks = nearby_tracks(route, point);
    if tracks.is_empty() {
        mesh.horizontal(at, Vec2::ONE, tint);
        return;
    }
    let tints: [Tint; 25] = std::array::from_fn(|i| {
        let sample = Vec2::new(i as f32 % 5., (i / 5) as f32) * 0.25 - Vec2::splat(0.5);
        let strongest = tracks.iter().fold(0.0_f32, |wear, &[start, end]| {
            let line = end - start;
            let t = ((sample - start).dot(line) / line.length_squared().max(1e-6)).clamp(0., 1.);
            let distance = sample.distance(start + line * t);
            wear.max((1. - distance / 0.29).clamp(0., 1.))
        });
        let darken = 1. - strongest * 0.34;
        [
            tint[0] * darken,
            tint[1] * darken,
            tint[2] * darken,
            tint[3],
        ]
    });
    let vertex = |x, y| at + Vec3::new(x as f32 * 0.25 - 0.5, 0., y as f32 * 0.25 - 0.5);
    for y in 0..4 {
        for x in 0..4 {
            mesh.face_colors(
                [
                    vertex(x, y),
                    vertex(x, y + 1),
                    vertex(x + 1, y + 1),
                    vertex(x + 1, y),
                ],
                [
                    tints[y * 5 + x],
                    tints[(y + 1) * 5 + x],
                    tints[(y + 1) * 5 + x + 1],
                    tints[y * 5 + x + 1],
                ],
            );
        }
    }
}

fn nearby_tracks(route: &[Point], tile: Point) -> Vec<[Vec2; 2]> {
    let local = |p: Point| Vec2::new((p.x - tile.x) as f32, (p.y - tile.y) as f32);
    let miter = |i: usize| {
        let p = local(route[i]);
        let prev = route
            .get(i.wrapping_sub(1))
            .map(|q| (p - local(*q)).normalize_or_zero());
        let next = route
            .get(i + 1)
            .map(|q| (local(*q) - p).normalize_or_zero());
        let incoming = prev.or(next).unwrap_or(Vec2::Y);
        let outgoing = next.unwrap_or(incoming);
        (incoming + outgoing).perp() / (1. + incoming.dot(outgoing)).max(0.25)
    };
    let mut tracks = Vec::new();
    for (index, edge) in route.windows(2).enumerate() {
        let [a, b] = [local(edge[0]), local(edge[1])];
        if a.abs().max_element() > 3. && b.abs().max_element() > 3. {
            continue;
        }
        let [left, right] = [miter(index) * WHEEL_OFFSET, miter(index + 1) * WHEEL_OFFSET];
        tracks.extend([[a + left, b + right], [a - left, b - right]]);
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_marks_share_join_vertices_at_turns_and_across_chunks() {
        let edge = worldgen::CHUNK_SIZE;
        let route = [
            Point::new(edge - 1, edge - 1),
            Point::new(edge, edge - 1),
            Point::new(edge, edge),
        ];
        let first = nearby_tracks(&route, route[0]);
        let next = nearby_tracks(&route, route[2]);
        let seam = Vec2::ONE;
        assert_eq!(route[0].chunk(), ChunkCoord::new(0, 0));
        assert_ne!(route[0].chunk(), route[2].chunk());
        for wheel in 0..2 {
            assert_eq!(first[wheel][1], first[wheel + 2][0]);
            assert!(first[wheel][1].abs_diff_eq(next[wheel][1] + seam, 0.00001));
        }
    }

    #[test]
    fn shoulder_follows_gravel_at_straight_and_stepped_pavement_edges() {
        let edges = |step| [Some(step), None, None, None, None, None, None, None];
        let side = edges(Vec2::X);
        let corner = edges(Vec2::ONE);
        assert_eq!(shoulder_alpha(Vec2::new(0.5, 0.), &side), 1.);
        assert_eq!(shoulder_alpha(Vec2::new(0.5, 0.), &corner), 0.);
        assert_eq!(shoulder_alpha(Vec2::splat(0.5), &corner), 1.);
        assert_eq!(
            shoulder_alpha(Vec2::new(0.5, 0.25), &corner),
            shoulder_alpha(Vec2::new(-0.5, 0.25), &edges(Vec2::Y))
        );
        assert_eq!(shoulder_alpha(Vec2::ZERO, &side), 0.);
    }
}
