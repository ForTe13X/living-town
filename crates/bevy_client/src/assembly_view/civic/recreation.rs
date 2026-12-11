//! Render the fitted fieldhouse court, envelope, and working equipment contacts.
use super::*;
use crate::assembly_view::{ImportedFixture, work_block::office::Light};
use worldgen::regional::{RecreationFacility, RecreationFixture, RecreationZone};

pub(in crate::assembly_view) const HIGH_BAY: f32 = 2.22;
const FINISH: f32 = 0.024;
const TEAL: [f32; 3] = [0.19, 0.36, 0.36];

pub(super) fn roof_step(
    mesh: &mut Batch,
    base: Vec3,
    point: Point,
    edges: [bool; 4],
    outer: [bool; 4],
    palette: &Palette,
    lod: Lod,
) {
    for (side, edge) in edges.into_iter().enumerate() {
        if !edge {
            continue;
        }
        let face = facade_face(base, side);
        let axis = if SIDES[side].0 == 0 { point.x } else { point.y };
        let high = ROOF_TOP + HIGH_BAY;
        let skin = mix_color(palette.masonry, [0.56, 0.62, 0.60], 0.78);
        if outer[side] && axis.rem_euclid(3) != 1 {
            let sash = super::super::Opening::new(super::super::Sash::Steel, 0.78, 0.89, 4.64);
            sash.wall(mesh, &face, ROOF_TOP, high, skin, Surface::WorksBlock);
            sash.fit(mesh, &face, point, lod, palette.frame, palette.glass);
        } else {
            face.wall_finish(mesh, ROOF_TOP, high, skin, Surface::WorksBlock);
        }
    }
}

pub(super) fn floor(out: &mut BuildingGeometry, site: CivicSite, zone: RecreationZone, base: Vec3) {
    use RecreationZone::*;
    let (surface, tint) = match zone {
        Court => (
            if site.forward[0] == 0 {
                Surface::GymMaple
            } else {
                Surface::GymMapleAcross
            },
            [0.61, 0.54, 0.45],
        ),
        Lobby => (Surface::Terrazzo, [0.56, 0.52, 0.44]),
        Clubroom => (Surface::Oak, [0.63, 0.56, 0.42]),
        Access => (Surface::LibraryStairLinoleum, [0.43, 0.55, 0.52]),
        Changing => (Surface::ClinicalSheet, [0.47, 0.56, 0.55]),
        Equipment | Staff => (Surface::ShopConcrete, [0.58, 0.58, 0.54]),
    };
    out.room_faces
        .with(surface)
        .horizontal(base + Vec3::Y * FINISH, Vec2::ONE, color(tint, 1.0));
}

pub(super) fn fixture(
    out: &mut BuildingGeometry,
    fitting: RecreationFixture,
    placement: ModelPlacement,
) {
    use RecreationFixture::*;
    let path = match fitting {
        BallCart => "kits/models/recreation170-ball-cart.glb",
        Locker => "kits/models/recreation170-locker.glb",
        CheckIn => "kits/models/recreation170-checkin.glb",
    };
    let backing = if fitting == Locker { 0.275 } else { 0.0 };
    out.interior_imports.push(ImportedFixture {
        path,
        pose: Transform::from_translation(
            placement.origin + Vec3::Y * FINISH + placement.rotation * Vec3::Z * backing,
        )
        .with_rotation(placement.rotation),
    });
}

pub(super) fn court(
    out: &mut BuildingGeometry,
    facility: RecreationFacility,
    coord: ChunkCoord,
    lod: Lod,
) {
    if lod == Lod::Far || facility.backstop_wall.chunk() != coord {
        return;
    }
    let [fx, fz] = facility.forward;
    let run = Vec3::new(fx as f32, 0.0, fz as f32);
    let turn = Quat::from_rotation_y(run.x.atan2(run.z));
    let mount = ground(facility.backstop_wall) - ground(coord.origin()) - run * 0.50
        + Vec3::Y * (FLOOR + FINISH);
    out.interior_imports.push(ImportedFixture {
        path: "kits/models/recreation170-backstop.glb",
        pose: Transform::from_translation(mount).with_rotation(turn),
    });
    // Keep the wall bay that holds the bracket in the cutaway.
    for (y, height, depth, rgb) in [
        (2.38, 4.76, 0.19, [0.66, 0.65, 0.54]),
        (0.86, 1.58, 0.025, TEAL),
        (3.75, 0.065, 0.020, [0.57, 0.56, 0.45]),
    ] {
        let z = if depth > 0.1 {
            depth * 0.5
        } else {
            -depth / 2.0
        };
        out.interior.oriented_box(
            mount + turn * Vec3::new(0.0, y, z),
            Vec3::new(2.38, height, depth),
            turn,
            color(rgb, 1.0),
        );
    }

    let width = facility.room_size[0] as f32 * 0.5 - 1.0;
    let depth = facility.room_size[1] as f32 - 0.8;
    let mut stripe = |a: [f32; 2], b: [f32; 2], rgb| {
        let a = Vec2::from_array(a);
        let b = Vec2::from_array(b);
        let offset = (b - a).normalize().perp() * 0.025;
        let p = |v: Vec2| mount + turn * Vec3::new(v.x, 0.003, v.y);
        out.interior.face(
            [p(a - offset), p(a + offset), p(b + offset), p(b - offset)],
            color(rgb, 1.0),
        );
    };
    let perimeter = [
        [-width, -0.80],
        [width, -0.80],
        [width, -depth],
        [-width, -depth],
    ];
    let key = [[-2.45, -0.80], [-2.45, -5.80], [2.45, -5.80], [2.45, -0.80]];
    for (i, &corner) in perimeter.iter().enumerate() {
        stripe(corner, perimeter[(i + 1) % perimeter.len()], TEAL);
    }
    let cream = [0.88, 0.84, 0.71];
    for pair in key.windows(2) {
        stripe(pair[0], pair[1], cream);
    }
    let arc = |step: i32| {
        let (sin, cos) = (std::f32::consts::PI * step as f32 / 20.0).sin_cos();
        [1.80 * cos, -5.80 - 1.80 * sin]
    };
    // Shallow halls leave their cross-court runout available at the free-throw end.
    if depth >= 7.65 {
        for i in 0..20 {
            stripe(arc(i), arc(i + 1), cream);
        }
    }
    for z in [0.24, 0.66] {
        for x in [-0.24, 0.24] {
            out.interior_lights.push(Light {
                position: mount + turn * Vec3::new(x * width, 4.63, -depth * z),
                lumens: 135_000.0,
                range: 8.0,
            });
        }
    }
}
