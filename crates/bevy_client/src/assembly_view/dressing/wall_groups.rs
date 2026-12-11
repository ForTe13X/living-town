//! Measured wall finishes and their fixed objects, rooted on the occupied side.

use super::*;
use std::f32::consts::TAU;
use worldgen::furnishing::wall_groups::{WallBayRole, WallGroup, WallGroupKind, WallPlane};

const BED_PRINT: Vec2 = Vec2::new(0.580, 0.386);
const PRINT_HEIGHT: f32 = 0.495;

pub(super) fn covers_mark(groups: &[WallGroup], mark: &RoomDressing) -> bool {
    mark.mount == DressingMount::Wall
        && groups.iter().any(|group| {
            let side = (group.facing + 2) % 4;
            let (dx, dz) = SIDES[usize::from(side)];
            side == mark.facing
                && group.bays.iter().any(|bay| {
                    bay.point == mark.anchor
                        || (bay.plane == WallPlane::Tile
                            && Point::new(bay.point.x + dx, bay.point.y + dz) == mark.anchor)
                })
        })
}

pub(super) fn place(
    commands: &mut Commands,
    (root, section): (Entity, inhabited::Section),
    (kind, level): (BuildingKind, i8),
    groups: &[WallGroup],
    (assets, meshes): (&ViewAssets, &mut Assets<Mesh>),
    items: &mut Vec<(Point, Entity)>,
    seed: u64,
) {
    for group in groups {
        let lower = f32::from(group.lower_dm) * 0.1;
        for bay in &group.bays {
            let base = section.base(
                StoreyPosition {
                    point: bay.point,
                    level,
                },
                kind,
            );
            let pose = wall_pose(base, group.facing, bay.plane);
            let bay_root = commands
                .spawn((pose, Visibility::Hidden, ChildOf(root)))
                .id();
            let normal = pose.rotation * Vec3::NEG_Z;
            let mount = commands
                .spawn((
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ExteriorDetailFacing(normal),
                    ChildOf(bay_root),
                ))
                .id();

            let mut batch = Batch::default();
            backing(&mut batch, group.kind);
            match (group.kind, bay.role) {
                (WallGroupKind::HardwarePier, WallBayRole::Center) => tool_board(&mut batch, lower),
                (WallGroupKind::HardwarePier, side) => hardware_card(&mut batch, lower, side),
                (WallGroupKind::Bedside, WallBayRole::Center) => {
                    bedside(&mut batch, lower);
                    let ink = painting::collection_edition(seed, bay.point, group.facing, 2);
                    commands.spawn((
                        Mesh3d(meshes.add(Rectangle::new(BED_PRINT.x, BED_PRINT.y))),
                        MeshMaterial3d(assets.prints.image(ink, true)),
                        Transform::from_xyz(0., lower + PRINT_HEIGHT, -0.060)
                            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                        ChildOf(mount),
                    ));
                }
                (WallGroupKind::Bedside, _) => {}
            }
            batch.spawn(commands, meshes, assets, mount);
            items.push((bay.point, bay_root));
        }
    }
}

fn wall_pose(base: Vec3, facing: u8, plane: WallPlane) -> Transform {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
    let depth = match plane {
        WallPlane::Edge => 0.419,
        WallPlane::Tile => 0.501,
    };
    Transform::from_translation(base + rotation * Vec3::Z * depth).with_rotation(rotation)
}

// The backing is the single admitted structural wall bay, carried with the
// mounted art when the ordinary section lowers the other walls.
fn backing(batch: &mut Batch, kind: WallGroupKind) {
    let (wall, wood, head) = match kind {
        WallGroupKind::HardwarePier => ([0.731, 0.721, 0.658], [0.29, 0.33, 0.32], 2.45),
        WallGroupKind::Bedside => ([0.773, 0.72, 0.637], [0.491, 0.353, 0.237], 2.33),
    };
    part(batch, [0., head * 0.5, 0.040], [0.996, head, 0.078], wall);
    part(batch, [0., 0.074, -0.002], [0.996, 0.123, 0.026], wood);
    part(
        batch,
        [0., head - 0.037, 0.031],
        [0.996, 0.059, 0.104],
        wood,
    );
}

fn part(batch: &mut Batch, at: [f32; 3], size: [f32; 3], rgb: [f32; 3]) {
    batch.box_at(Vec3::from_array(at), Vec3::from_array(size), color(rgb, 1.));
}

fn face() -> FacadeFace {
    FacadeFace {
        base: Vec3::ZERO,
        rotation: Quat::IDENTITY,
    }
}

fn tool_board(batch: &mut Batch, y: f32) {
    let dark = [0.192, 0.258, 0.273];
    let board = [0.37, 0.464, 0.47];
    let enamel = [0.23, 0.367, 0.415];
    let paint = [0.92, 0.868, 0.692];
    let steel = [0.72, 0.743, 0.721];
    let handle = [0.62, 0.331, 0.171];
    part(batch, [0., y + 0.36, -0.025], [0.92, 0.72, 0.05], dark);
    part(batch, [0., y + 0.286, -0.048], [0.86, 0.524, 0.013], board);
    part(
        batch,
        [0., y + 0.612, -0.053],
        [0.858, 0.138, 0.021],
        enamel,
    );
    work_block::lettering::letters(
        batch,
        &face(),
        "TOOLS",
        Vec3::new(0., y + 0.61, -0.066),
        0.101,
        paint,
    );
    for r in 0..5 {
        for c in -4..=4 {
            face().panel(
                batch,
                Vec3::new(c as f32 * 0.09, y + 0.10 + r as f32 * 0.093, -0.057),
                Vec2::splat(0.015),
                color(dark, 0.85),
            );
        }
    }
    for x in [-0.394, 0.394] {
        for h in [0.063, 0.521] {
            part(batch, [x, y + h, -0.056], [0.031, 0.031, 0.014], steel);
        }
    }

    // An open jaw, handsaw blade, and a chisel form three distinct silhouettes.
    for (x, h) in [(0.302, 0.35), (-0.336, 0.26), (-0.017, 0.244)] {
        part(batch, [x, y + h, -0.070], [0.021, 0.021, 0.044], dark);
    }
    let rotate = Quat::from_rotation_z(-0.28);
    let wrench = Vec3::new(0.275, y + 0.257, -0.087);
    for (offset, size) in [
        ([0., 0., 0.], [0.041, 0.238, 0.024]),
        ([0., 0.117, 0.], [0.113, 0.038, 0.024]),
        ([-0.039, 0.150, 0.], [0.032, 0.075, 0.024]),
        ([0.040, 0.147, 0.], [0.028, 0.064, 0.024]),
        ([0., -0.125, 0.], [0.055, 0.055, 0.025]),
    ] {
        batch.oriented_box(
            wrench + rotate * Vec3::from_array(offset),
            Vec3::from_array(size),
            rotate,
            color(steel, 1.),
        );
    }
    let [x, h, z] = [-0.23, y + 0.29, -0.095];
    batch.face(
        [
            Vec3::new(x + 0.176, h + 0.031, z),
            Vec3::new(x - 0.090, h - 0.071, z),
            Vec3::new(x - 0.104, h + 0.022, z),
            Vec3::new(x + 0.164, h + 0.132, z),
        ],
        color(steel, 1.),
    );
    part(
        batch,
        [x - 0.106, h - 0.029, z],
        [0.107, 0.093, 0.029],
        handle,
    );
    part(
        batch,
        [-0.017, y + 0.175, -0.084],
        [0.055, 0.150, 0.033],
        handle,
    );
    part(
        batch,
        [-0.017, y + 0.305, -0.084],
        [0.037, 0.143, 0.019],
        steel,
    );
}

fn hardware_card(batch: &mut Batch, y: f32, side: WallBayRole) {
    let left = side == WallBayRole::Left;
    let title = if left { "PARTS" } else { "CARE" };
    let ink = if left {
        [0.63, 0.79, 0.81]
    } else {
        [0.83, 0.70, 0.44]
    };
    let back = if left {
        [0.26, 0.39, 0.45]
    } else {
        [0.40, 0.327, 0.247]
    };
    part(batch, [0., y + 0.265, -0.017], [0.67, 0.53, 0.034], back);
    part(
        batch,
        [0., y + 0.233, -0.034],
        [0.608, 0.385, 0.008],
        [0.833, 0.793, 0.684],
    );
    part(batch, [0., y + 0.447, -0.047], [0.605, 0.114, 0.022], back);
    work_block::lettering::letters(
        batch,
        &face(),
        title,
        Vec3::new(0., y + 0.448, -0.060),
        0.077,
        ink,
    );
    for (row, w) in [0.294, 0.219, 0.273].into_iter().enumerate() {
        let h = y + 0.343 - row as f32 * 0.099;
        face().panel(
            batch,
            Vec3::new(-0.194, h, -0.040),
            Vec2::new(0.071, 0.049),
            color(back, 1.),
        );
        for (dy, width) in [(0.014, w), (-0.016, w * 0.76)] {
            face().panel(
                batch,
                Vec3::new(-0.114 + width * 0.5, h + dy, -0.041),
                Vec2::new(width, 0.010),
                color(back, 0.72),
            );
        }
    }
}

fn bedside(batch: &mut Batch, y: f32) {
    let walnut = [0.395, 0.258, 0.170];
    let brass = [0.58, 0.45, 0.26];
    let mat = [0.904, 0.861, 0.76];
    part(
        batch,
        [0., y + PRINT_HEIGHT, -0.025],
        [0.744, 0.495, 0.052],
        walnut,
    );
    part(
        batch,
        [0., y + PRINT_HEIGHT, -0.051],
        [0.693, 0.441, 0.014],
        mat,
    );
    // The ledge projects 18 cm from the wall. Both objects rest on its 30 mm top.
    part(
        batch,
        [0., y + 0.015, -0.096],
        [0.636, 0.030, 0.180],
        walnut,
    );
    for x in [-0.236, 0.236] {
        part(batch, [x, y + 0.047, -0.022], [0.029, 0.094, 0.032], brass);
        part(batch, [x, y + 0.024, -0.091], [0.028, 0.012, 0.146], brass);
    }
    let top = y + 0.030;
    for (x, height, w, dye) in [
        (-0.119, 0.012, 0.173, [0.29, 0.37, 0.39]),
        (-0.137, 0.037, 0.137, [0.478, 0.389, 0.262]),
    ] {
        part(batch, [x, top + height, -0.104], [w, 0.024, 0.109], dye);
        part(
            batch,
            [x + 0.004, top + height, -0.113],
            [w - 0.017, 0.015, 0.095],
            mat,
        );
    }
    bud_vase(batch, Vec3::new(0.165, top, -0.103));
}

fn bud_vase(batch: &mut Batch, base: Vec3) {
    let stalls = [
        (0., 0.035),
        (0.017, 0.047),
        (0.069, 0.052),
        (0.112, 0.024),
        (0.139, 0.026),
    ];
    let ring = |(h, r), i: usize| {
        let (s, c) = (i as f32 * TAU / 12.).sin_cos();
        base + Vec3::new(c * r, h, s * r)
    };
    for pair in stalls.windows(2) {
        for i in 0..12 {
            let j = i + 1;
            batch.face(
                [
                    ring(pair[0], j),
                    ring(pair[0], i),
                    ring(pair[1], i),
                    ring(pair[1], j),
                ],
                color([0.39, 0.529, 0.493], 0.94 + 0.07 * (i % 3) as f32),
            );
        }
    }
    batch.horizontal(
        base + Vec3::Y * 0.138,
        Vec2::splat(0.033),
        color([0.16, 0.213, 0.199], 1.),
    );
}
