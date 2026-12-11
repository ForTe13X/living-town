//! Fittings for the signed pottery workshop and its clay teaching bench.
use super::{
    Batch, FLOOR, FacadeFace, Sandbox, Surface, WorldSource, color, ground,
    inhabited::stock::FittedTop, room_floors::FINISH_HEIGHT, surfaces::SurfaceBatches,
    work_block::lettering::letters,
};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use worldgen::{
    BuildingPlan, ChunkCoord, Point,
    design::DesignSchool,
    regional::{VocationalProgram, VocationalRoom, VocationalSite},
};

pub(super) const WORKTOP_HEIGHT: f32 = 0.78;
pub(super) const WHEEL_HEAD: f32 = 0.784;

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const STEEL: [f32; 3] = [0.26, 0.34, 0.37];
const DARK: [f32; 3] = [0.13, 0.17, 0.18];
const ZINC: [f32; 3] = [0.64, 0.66, 0.63];
const GLAZE: [f32; 3] = [0.76, 0.84, 0.80];
const ENAMEL: [f32; 3] = [0.23, 0.52, 0.52];
const OAK: [f32; 3] = [0.64, 0.45, 0.28];
const EDGE: [f32; 3] = [0.40, 0.27, 0.17];
const CLAY: [f32; 3] = [0.70, 0.40, 0.29];
const PAPER: [f32; 3] = [0.92, 0.84, 0.67];
const RINSING_TOP: f32 = 0.86;

pub(super) fn at(world: &Sandbox, id: Point) -> Option<&VocationalSite> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.vocational_site(id)
}

pub(super) fn stock_top(site: &VocationalSite, point: Point) -> Option<FittedTop> {
    let support = if point == site.stock.at {
        (Vec3::Y * WORKTOP_HEIGHT, Vec2::new(0.76, 0.48))
    } else if point == site.reception.at {
        (Vec3::new(0., WORKTOP_HEIGHT, -0.11), Vec2::new(0.76, 0.31))
    } else if site.wash.iter().any(|sink| sink.at == point) {
        (Vec3::new(-0.19, RINSING_TOP, 0.33), Vec2::new(0.43, 0.15))
    } else {
        return None;
    };
    Some(FittedTop::Furniture(support))
}

pub(super) fn floors(
    site: &VocationalSite,
    plan: &BuildingPlan,
    coord: ChunkCoord,
    school: Option<DesignSchool>,
) -> SurfaceBatches {
    let entry = match school {
        Some(DesignSchool::ArtsAndCrafts) => [0.84, 0.72, 0.59],
        Some(DesignSchool::ArtDeco) => [0.87, 0.80, 0.71],
        Some(DesignSchool::Bauhaus) => [0.76, 0.79, 0.76],
        None => [0.83, 0.77, 0.68],
    };
    let mut out = SurfaceBatches::default();
    let origin = ground(coord.origin());
    for &point in plan.tiles.iter().filter(|point| point.chunk() == coord) {
        let Some(room) = site.room(point) else {
            continue;
        };
        let (surface, tint) = match room {
            VocationalRoom::Entry | VocationalRoom::Reception | VocationalRoom::Corridor => {
                (Surface::Terrazzo, entry)
            }
            VocationalRoom::Workshop => (Surface::KitchenQuarry, [0.78, 0.74, 0.63]),
            VocationalRoom::Washroom => (Surface::ClinicalSheet, [0.77, 0.91, 0.86]),
            VocationalRoom::Reserve => (Surface::ShopConcrete, [0.58, 0.61, 0.58]),
        };
        out.with(surface).horizontal(
            ground(point) - origin + Vec3::Y * (FLOOR + FINISH_HEIGHT),
            Vec2::ONE,
            color(tint, 1.0),
        );
    }
    out
}

pub(super) fn draw_fixture(
    mesh: &mut Batch,
    site: &VocationalSite,
    point: Point,
    at: Vec3,
    detailed: bool,
) -> bool {
    for (fixture, draw) in [
        (
            site.reception,
            reception as fn(&mut Batch, &FacadeFace, bool),
        ),
        (site.instructor, demonstration),
        (site.stock, stock),
    ] {
        if fixture.at == point {
            draw(mesh, &frame(at, fixture.facing), detailed);
            return true;
        }
    }
    if let Some(fixture) = site.wheels.iter().find(|fixture| fixture.at == point) {
        wheel(mesh, &frame(at, fixture.facing), detailed);
        return true;
    }
    if let Some(fixture) = site.wash.iter().find(|fixture| fixture.at == point) {
        sink(mesh, &frame(at, fixture.facing), detailed);
        return true;
    }
    false
}

fn frame(base: Vec3, facing: u8) -> FacadeFace {
    FacadeFace {
        base,
        rotation: Quat::from_rotation_y(-f32::from(facing) * FRAC_PI_2),
    }
}

fn oriented(base: Vec3, normal: [i32; 2]) -> Option<FacadeFace> {
    let index = CARDINAL.iter().position(|&dir| dir == normal)?;
    Some(frame(base, index as u8))
}

fn block(mesh: &mut Batch, face: &FacadeFace, at: [f32; 3], size: [f32; 3], tint: [f32; 3]) {
    mesh.oriented_box(
        face.base + face.rotation * Vec3::from_array(at),
        Vec3::from_array(size),
        face.rotation,
        color(tint, 1.0),
    );
}

fn profile(
    mesh: &mut Batch,
    face: &FacadeFace,
    center: Vec3,
    profile: &[(f32, f32)],
    tint: [f32; 3],
    sides: usize,
) {
    let at = |i, (y, r)| {
        let angle = TAU * i as f32 / sides as f32;
        face.base + face.rotation * (center + Vec3::new(r * angle.cos(), y, r * angle.sin()))
    };
    for pair in profile.windows(2) {
        let [low, high] = [pair[0], pair[1]];
        for i in 0..sides {
            mesh.face(
                [at(i, low), at(i, high), at(i + 1, high), at(i + 1, low)],
                color(tint, 1.0),
            );
        }
    }
}

fn legs(mesh: &mut Batch, face: &FacadeFace, tint: [f32; 3]) {
    for x in [-0.35, 0.35] {
        for z in [-0.24, 0.24] {
            block(mesh, face, [x, 0.36, z], [0.055, 0.72, 0.055], tint);
        }
    }
    block(mesh, face, [0.0, 0.19, 0.24], [0.76, 0.045, 0.05], tint);
}

fn top(mesh: &mut Batch, face: &FacadeFace, tint: [f32; 3]) {
    block(
        mesh,
        face,
        [0.0, WORKTOP_HEIGHT - 0.031, 0.0],
        [0.88, 0.062, 0.64],
        tint,
    );
}

fn reception(mesh: &mut Batch, face: &FacadeFace, detailed: bool) {
    block(mesh, face, [0.0, 0.36, 0.02], [0.79, 0.72, 0.48], EDGE);
    block(mesh, face, [0.0, 0.09, -0.24], [0.79, 0.13, 0.035], DARK);
    block(mesh, face, [0.0, 0.43, -0.24], [0.71, 0.44, 0.035], ENAMEL);
    top(mesh, face, OAK);
    if detailed {
        letters(
            mesh,
            face,
            "CLASS",
            Vec3::new(0.0, 0.44, -0.26),
            0.11,
            PAPER,
        );
        block(mesh, face, [-0.23, 0.786, 0.17], [0.20, 0.012, 0.14], PAPER);
        block(mesh, face, [0.23, 0.797, 0.18], [0.11, 0.034, 0.083], STEEL);
    }
}

fn demonstration(mesh: &mut Batch, face: &FacadeFace, detailed: bool) {
    legs(mesh, face, EDGE);
    block(mesh, face, [0.0, 0.64, 0.10], [0.76, 0.17, 0.33], EDGE);
    top(mesh, face, OAK);
    if !detailed {
        return;
    }
    block(mesh, face, [0.23, 0.789, 0.14], [0.24, 0.018, 0.26], PAPER);
    for (x, steps, glaze) in [
        (
            -0.26,
            [
                (0.0, 0.05),
                (0.058, 0.084),
                (0.126, 0.106),
                (0.123, 0.095),
                (0.02, 0.041),
            ],
            GLAZE,
        ),
        (
            -0.06,
            [
                (0.0, 0.046),
                (0.09, 0.073),
                (0.17, 0.046),
                (0.17, 0.035),
                (0.02, 0.028),
            ],
            CLAY,
        ),
    ] {
        profile(
            mesh,
            face,
            Vec3::new(x, WORKTOP_HEIGHT, 0.17),
            &steps,
            glaze,
            14,
        );
    }
    block(mesh, face, [0.20, 0.806, 0.085], [0.15, 0.009, 0.014], EDGE);
    block(mesh, face, [0.24, 0.806, 0.14], [0.12, 0.009, 0.020], ZINC);
}

fn stock(mesh: &mut Batch, face: &FacadeFace, detailed: bool) {
    legs(mesh, face, STEEL);
    top(mesh, face, OAK);
    block(mesh, face, [0.0, 0.28, 0.04], [0.79, 0.045, 0.56], OAK);
    block(mesh, face, [0.0, 0.50, 0.28], [0.75, 0.38, 0.032], DARK);
    if detailed {
        block(mesh, face, [-0.22, 0.36, 0.05], [0.21, 0.13, 0.27], CLAY);
        for (i, y) in [0.32, 0.346, 0.372].into_iter().enumerate() {
            let tint = if i.is_multiple_of(2) { PAPER } else { GLAZE };
            block(mesh, face, [0.17, y, 0.07], [0.26, 0.022, 0.22], tint);
        }
    }
}

fn wheel(mesh: &mut Batch, face: &FacadeFace, detailed: bool) {
    block(mesh, face, [0.0, 0.050, 0.036], [0.75, 0.10, 0.57], DARK);
    block(mesh, face, [0.0, 0.323, 0.09], [0.57, 0.52, 0.43], ENAMEL);
    block(mesh, face, [0.0, 0.58, 0.018], [0.74, 0.065, 0.61], STEEL);
    block(mesh, face, [0.24, 0.063, -0.29], [0.17, 0.055, 0.18], DARK);
    block(mesh, face, [0.24, 0.101, -0.28], [0.13, 0.028, 0.14], ZINC);
    let sides = if detailed { 24 } else { 12 };
    profile(
        mesh,
        face,
        Vec3::ZERO,
        &[
            (0.60, 0.254),
            (0.632, 0.345),
            (0.754, 0.352),
            (0.762, 0.329),
            (0.728, 0.304),
            (0.656, 0.282),
            (0.651, 0.013),
        ],
        GLAZE,
        sides,
    );
    profile(
        mesh,
        face,
        Vec3::ZERO,
        &[
            (0.65, 0.073),
            (0.728, 0.073),
            (0.730, 0.239),
            (0.764, 0.244),
            (0.781, 0.22),
            (0.781, 0.002),
        ],
        ZINC,
        sides,
    );
    if detailed {
        for radius in [0.062, 0.111, 0.162, 0.207] {
            profile(
                mesh,
                face,
                Vec3::ZERO,
                &[(0.783, radius + 0.002), (0.783, radius - 0.002)],
                STEEL,
                sides,
            );
        }
        for x in [-0.14, -0.07, 0.0, 0.07, 0.14] {
            block(mesh, face, [x, 0.319, -0.13], [0.018, 0.077, 0.012], DARK);
        }
    }
}

fn sink(mesh: &mut Batch, face: &FacadeFace, detailed: bool) {
    legs(mesh, face, STEEL);
    block(mesh, face, [0.0, 0.51, 0.03], [0.65, 0.27, 0.42], ENAMEL);
    for x in [-0.38, 0.38] {
        block(mesh, face, [x, 0.795, 0.0], [0.10, 0.075, 0.64], GLAZE);
    }
    for z in [-0.27, 0.27] {
        block(mesh, face, [0.0, 0.795, z], [0.68, 0.075, 0.10], GLAZE);
    }
    let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
    let rim = [(-0.33, -0.22), (-0.33, 0.22), (0.33, 0.22), (0.33, -0.22)];
    for i in 0..4 {
        let (x, z) = rim[i];
        let (a, b) = rim[(i + 1) % 4];
        mesh.face(
            [
                at(x, 0.813, z),
                at(a, 0.813, b),
                at(a * 0.82, 0.657, b * 0.73),
                at(x * 0.82, 0.657, z * 0.73),
            ],
            color(GLAZE, 0.88),
        );
    }
    let floor = rim.map(|(x, z)| at(x * 0.82, 0.657, z * 0.73));
    mesh.face(floor, color(ENAMEL, 0.71));
    block(
        mesh,
        face,
        [-0.19, RINSING_TOP - 0.018, 0.33],
        [0.46, 0.036, 0.18],
        ZINC,
    );

    block(mesh, face, [0.12, 0.934, 0.25], [0.044, 0.22, 0.042], ZINC);
    block(mesh, face, [0.12, 1.04, 0.15], [0.043, 0.038, 0.23], ZINC);
    block(
        mesh,
        face,
        [0.12, 1.005, 0.041],
        [0.039, 0.074, 0.039],
        ZINC,
    );
    if detailed {
        for x in [0.038, 0.202] {
            block(mesh, face, [x, 0.855, 0.245], [0.057, 0.045, 0.064], STEEL);
        }
        profile(
            mesh,
            face,
            Vec3::ZERO,
            &[(0.657, 0.045), (0.663, 0.045), (0.663, 0.002)],
            DARK,
            12,
        );
    }
}

/// Each tile contributes only its own board span. The caller supplies the visible
/// supporting wall cell with the same cutaway and distance policy as the wall.
pub(super) fn draw_board(mesh: &mut Batch, site: &VocationalSite, point: Point, at: Vec3) -> bool {
    let board = site.board;
    let [dx, dz] = [board.last.x - board.first.x, board.last.y - board.first.y];
    let [x, z] = [point.x - board.first.x, point.y - board.first.y];
    let along = x * dx.signum() + z * dz.signum();
    if dx == 0 && dz == 0 && point != board.first {
        return false;
    }
    if x * dz != z * dx || !(0..=dx.abs() + dz.abs()).contains(&along) {
        return false;
    }
    let Some(face) = oriented(at, board.facing) else {
        return false;
    };
    // Keep the solid audience face under the board in the open-floor view.
    block(
        mesh,
        &face,
        [0.0, 1.08, -0.407],
        [1.0, 2.16, 0.18],
        [0.77, 0.72, 0.64],
    );
    block(mesh, &face, [0.0, 1.51, -0.508], [0.995, 0.78, 0.060], EDGE);
    face.panel(
        mesh,
        Vec3::new(0., 1.51, -0.540),
        Vec2::new(0.985, 0.70),
        color(ENAMEL, 0.53),
    );
    block(
        mesh,
        &face,
        [0.0, 1.168, -0.550],
        [0.995, 0.026, 0.098],
        OAK,
    );
    if along == 0 || along == dx.abs() + dz.abs() {
        block(mesh, &face, [0.0, 2.042, -0.500], [0.11, 0.12, 0.027], EDGE);
        block(
            mesh,
            &face,
            [0.0, 2.061, -0.576],
            [0.052, 0.038, 0.16],
            ZINC,
        );
        block(
            mesh,
            &face,
            [0.0, 2.030, -0.663],
            [0.27, 0.080, 0.111],
            STEEL,
        );
        block(
            mesh,
            &face,
            [0.0, 1.988, -0.663],
            [0.22, 0.012, 0.082],
            PAPER,
        );
    }
    let chalk = color(PAPER, 1.);
    if along == 0 {
        letters(
            mesh,
            &face,
            "CLAY",
            Vec3::new(0.02, 1.73, -0.543),
            0.16,
            PAPER,
        );
        for (y, width) in [(1.52, 0.72), (1.44, 0.61), (1.36, 0.67)] {
            face.panel(
                mesh,
                Vec3::new(0., y, -0.543),
                Vec2::new(width, 0.012),
                chalk,
            );
        }
    } else {
        let paper = color(PAPER, 0.89);
        face.panel(
            mesh,
            Vec3::new(0., 1.52, -0.543),
            Vec2::new(0.55, 0.53),
            paper,
        );
        for x in [-0.17, 0.17] {
            for (y, width) in [(1.68, 0.031), (1.62, 0.054), (1.56, 0.083), (1.5, 0.106)] {
                face.panel(
                    mesh,
                    Vec3::new(x * (width * 8. + 0.27), y, -0.546),
                    Vec2::new(0.026, 0.065),
                    color(DARK, 0.9),
                );
            }
        }
        for (y, width) in [(1.46, 0.37), (1.43, 0.32), (1.40, 0.27), (1.37, 0.19)] {
            face.panel(
                mesh,
                Vec3::new(0., y, -0.546),
                Vec2::new(width, 0.012),
                color(CLAY, 0.80),
            );
        }
        block(
            mesh,
            &face,
            [0.12, 1.19, -0.561],
            [0.09, 0.019, 0.019],
            PAPER,
        );
    }
    true
}

pub(super) fn draw_entrance(mesh: &mut Batch, site: &VocationalSite, at: Vec3) {
    let [dx, dy] = site.forward;
    let Some(face) = oriented(at, [-dx, -dy]) else {
        return;
    };
    let front = face.outward_detail(mesh);
    block(front, &face, [0., 2.50, -0.522], [0.96, 0.36, 0.045], EDGE);
    face.panel(
        front,
        Vec3::new(0., 2.50, -0.546),
        Vec2::new(0.90, 0.31),
        color(ENAMEL, 0.67),
    );
    letters(
        front,
        &face,
        "CLAY",
        Vec3::new(0., 2.558, -0.548),
        0.172,
        PAPER,
    );
    let line = match site.program {
        VocationalProgram::CompactWorkshop => "CLASS",
        VocationalProgram::TeachingStudio => "STUDIO",
    };
    letters(
        front,
        &face,
        line,
        Vec3::new(0., 2.41, -0.548),
        0.079,
        PAPER,
    );
}
