//! Auditorium seats, bench-mounted reel projectors and fitted screens.
use super::*;

pub(super) const CANVAS_WIDTH: f32 = 7.0;
pub(super) const NEIGHBORHOOD_CANVAS_WIDTH: f32 = 5.76;
pub(super) const CANVAS_HEIGHT: f32 = 2.42;
pub(super) const CANVAS_CENTER: f32 = 1.74;
const CUSHION_X: f32 = 0.22;

pub(in crate::assembly_view) fn occupant_offset(facing: u8, patron: u64) -> Vec3 {
    let x = if patron.is_multiple_of(2) {
        -CUSHION_X
    } else {
        CUSHION_X
    };
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing)) * Vec3::new(x, 0., 0.02)
}

struct Fixture<'a> {
    mesh: &'a mut Batch,
    at: Vec3,
    turn: Quat,
}

pub(super) fn shade(rgb: [u8; 3]) -> Tint {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
        .to_linear()
        .to_f32_array()
}

impl Fixture<'_> {
    fn block(&mut self, at: [f32; 3], size: [f32; 3], tilt: f32, rgb: [u8; 3]) {
        self.mesh.oriented_box(
            self.at + self.turn * Vec3::from_array(at),
            Vec3::from_array(size),
            self.turn * Quat::from_rotation_x(tilt),
            shade(rgb),
        );
    }

    // Two rounded fabric faces and a broad seam around the edge of the cushion.
    fn upholstery(&mut self, at: [f32; 3], size: [f32; 3], angle: f32, rgb: [u8; 3], cloth: bool) {
        let center = self.at + self.turn * Vec3::from_array(at);
        let rot = self.turn * Quat::from_rotation_x(angle);
        let [w, h, d] = size.map(|s| s * 0.5);
        let loop_at = |inset: f32, z: f32| {
            let (x, y) = (w - inset, h - inset);
            let bevel = 0.036_f32.min(x * 0.30).min(y * 0.30);
            [
                (-x + bevel, -y),
                (-x, -y + bevel),
                (-x, y - bevel),
                (-x + bevel, y),
                (x - bevel, y),
                (x, y - bevel),
                (x, -y + bevel),
                (x - bevel, -y),
            ]
            .map(|(x, y)| center + rot * Vec3::new(x, y, z))
        };
        let front = loop_at(0.017, -d);
        let seam = loop_at(0., -d + 0.026);
        let back = loop_at(0.007, d);
        let tint = shade(rgb);
        let front_center = center - rot * Vec3::Z * d;
        let back_center = center + rot * Vec3::Z * d;
        // A broad worn nap on the upper roll catches more light than the inset face.
        let welt = if cloth && angle.abs() < 0.2 {
            shade([rgb[0] + 19, rgb[1] + 27, rgb[2] + 32])
        } else {
            tint
        };
        let mut finish = |vertices, tint| {
            if cloth {
                self.mesh.surface_face(vertices, tint, Surface::CinemaCloth);
            } else {
                self.mesh.face(vertices, tint);
            }
        };
        for i in 0..8 {
            let j = (i + 1) % 8;
            let lip = if i == 3 { welt } else { tint };
            finish([front[j], front[i], seam[i], seam[j]], lip);
            finish([seam[j], seam[i], back[i], back[j]], lip);
            if i % 2 == 0 {
                let k = (i + 2) % 8;
                finish([front_center, front[i], front[j], front[k]], tint);
                finish([back_center, back[k], back[j], back[i]], tint);
            }
        }
    }

    fn seats(&mut self, point: Point) {
        let steel = [45, 44, 44];
        for (index, x) in [-CUSHION_X, CUSHION_X].into_iter().enumerate() {
            let fade = (visual_sample(0x88147 + index as u64, point) % 6) as u8;
            let royal = [37 + fade, 59 + fade, 115 + fade];
            self.block([x, 0.032, 0.035], [0.082, 0.047, 0.44], 0., steel);
            self.block([x, 0.224, 0.065], [0.061, 0.38, 0.067], 0., steel);
            self.upholstery(
                [x, 0.437, -0.028],
                [0.405, 0.45, 0.145],
                FRAC_PI_2,
                royal,
                true,
            );
            self.upholstery([x, 0.666, 0.222], [0.414, 0.586, 0.145], 0.12, royal, true);
            self.upholstery(
                [x, 0.668, 0.294],
                [0.348, 0.462, 0.043],
                0.12,
                [24, 11, 10],
                false,
            );
            self.upholstery(
                [x, 0.625, 0.145],
                [0.255, 0.282, 0.052],
                0.12,
                [28 + fade, 44 + fade, 91 + fade],
                true,
            );
        }
        for x in [-0.439, 0., 0.439] {
            self.block([x, 0.47, -0.035], [0.042, 0.28, 0.405], 0., steel);
            self.block([x, 0.621, -0.044], [0.067, 0.040, 0.437], 0., [73, 55, 44]);
        }
    }

    fn neighborhood_seat(&mut self, point: Point) {
        let wear = (visual_sample(0xa08bb, point) % 7) as u8;
        let teal = [44 + wear, 94 + wear, 90 + wear];
        let steel = [50, 58, 55];
        let beech = [127, 92, 59];
        // Separate bolt feet carry the pedestal. The cushion and both arms
        // stay inside the seat's signed square at all four turns.
        for x in [-0.153, 0.153] {
            self.block([x, 0.026, 0.046], [0.113, 0.052, 0.52], 0., steel);
            self.block([x, 0.224, 0.042], [0.059, 0.36, 0.075], 0., steel);
            for z in [-0.145, 0.235] {
                self.block([x, 0.067, z], [0.034, 0.019, 0.046], 0., [126, 114, 93]);
            }
        }
        self.upholstery(
            [0., 0.443, -0.047],
            [0.568, 0.485, 0.127],
            FRAC_PI_2,
            teal,
            true,
        );
        self.upholstery([0., 0.688, 0.225], [0.588, 0.614, 0.146], 0.12, teal, true);
        self.upholstery(
            [0., 0.691, 0.296],
            [0.513, 0.471, 0.041],
            0.12,
            [47, 58, 52],
            false,
        );
        self.upholstery(
            [0., 0.660, 0.155],
            [0.440, 0.321, 0.049],
            0.12,
            [34 + wear, 80 + wear, 77 + wear],
            true,
        );
        for x in [-0.359, 0.359] {
            self.block([x, 0.481, -0.019], [0.056, 0.275, 0.39], 0., steel);
            self.block([x, 0.627, -0.041], [0.074, 0.039, 0.438], 0., beech);
            self.block(
                [x, 0.611, -0.264],
                [0.056, 0.029, 0.011],
                0.,
                [168, 120, 66],
            );
        }
    }

    fn reel(&mut self, y: f32, z: f32) {
        let ring = |x: f32, r: f32, i: usize| {
            let angle = i as f32 * std::f32::consts::TAU / 20.;
            self.at + self.turn * Vec3::new(x, y + r * angle.cos(), z + r * angle.sin())
        };
        let tint = shade([154, 151, 141]);
        for i in 0..20 {
            let j = (i + 1) % 20;
            for [x, sign] in [[-0.202, -1.], [0.034, 1.]] {
                let mut face = [
                    ring(x, 0.229, i),
                    ring(x, 0.229, j),
                    ring(x, 0.195, j),
                    ring(x, 0.195, i),
                ];
                if sign < 0. {
                    face.reverse();
                }
                self.mesh.face(face, tint);
            }
            for r in [0.229, 0.195] {
                let mut face = [
                    ring(-0.202, r, i),
                    ring(-0.202, r, j),
                    ring(0.034, r, j),
                    ring(0.034, r, i),
                ];
                if r < 0.2 {
                    face.reverse();
                }
                self.mesh.face(face, tint);
            }
        }
        for x in [-0.194, 0.025] {
            for a in [0.20, 1.25, 2.30] {
                self.block([x, y, z], [0.019, 0.407, 0.018], a, [126, 124, 116]);
            }
        }
        self.block([-0.087, y, z], [0.268, 0.062, 0.067], 0., [80, 80, 75]);
    }

    fn workbench(&mut self) {
        self.block([0., 0.79, 0.], [0.93, 0.072, 0.86], 0., [123, 78, 49]);
        for x in [-0.39, 0.39] {
            for z in [-0.34, 0.34] {
                self.block([x, 0.39, z], [0.062, 0.78, 0.066], 0., [88, 64, 46]);
            }
        }
    }

    fn film_cabinet(&mut self) {
        self.block([0., 0.067, 0.035], [0.84, 0.13, 0.56], 0., [62, 49, 40]);
        self.block([0., 0.77, 0.030], [0.93, 1.39, 0.61], 0., [94, 72, 57]);
        for x in [-0.224, 0.224] {
            self.block([x, 0.77, -0.291], [0.435, 1.32, 0.042], 0., [111, 85, 65]);
            self.block(
                [x * 0.27, 0.77, -0.324],
                [0.023, 0.093, 0.025],
                0.,
                [102, 98, 82],
            );
        }
    }

    fn projector(&mut self) {
        let metal = [97, 105, 100];
        let body = [52, 61, 60];
        self.workbench();
        self.block([0., 0.907, 0.], [0.51, 0.167, 0.64], 0., metal);
        for z in [-0.20, -0.14, -0.08, -0.02, 0.04, 0.10, 0.16, 0.22] {
            self.block([-0.259, 0.903, z], [0.008, 0.085, 0.022], 0., [47, 51, 49]);
        }
        self.block([0., 1.167, 0.030], [0.36, 0.37, 0.431], 0., body);
        self.block(
            [-0.189, 1.20, -0.02],
            [0.025, 0.215, 0.207],
            0.,
            [147, 144, 125],
        );
        for z in [-0.073, -0.014, 0.048] {
            self.block([-0.205, 1.218, z], [0.015, 0.025, 0.026], 0., [47, 52, 50]);
        }
        self.block(
            [0.044, 1.197, -0.245],
            [0.15, 0.125, 0.167],
            0.,
            [44, 48, 49],
        );
        self.block(
            [0.044, 1.197, -0.332],
            [0.10, 0.088, 0.012],
            0.,
            [149, 171, 171],
        );
        for (z, tilt) in [(-0.258, -0.46), (0.284, 0.48)] {
            self.block(
                [-0.06, 1.385, z * 0.65],
                [0.071, 0.40, 0.062],
                tilt,
                [55, 60, 57],
            );
            self.reel(1.563, z);
        }
    }

    fn screen(&mut self, width: f32, frame: [u8; 3]) {
        self.block(
            [0., CANVAS_CENTER, 0.292],
            [width + 0.095, CANVAS_HEIGHT + 0.09, 0.12],
            0.,
            frame,
        );
        self.block(
            [0., CANVAS_CENTER, 0.217],
            [width, CANVAS_HEIGHT, 0.056],
            0.,
            [213, 207, 191],
        );
    }
}

pub(super) fn seats(mesh: &mut Batch, at: Vec3, facing: u8, point: Point, neighborhood: bool) {
    let mut fit = Fixture {
        mesh,
        at,
        turn: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing)),
    };
    if neighborhood {
        fit.neighborhood_seat(point);
    } else {
        fit.seats(point);
    }
}

pub(super) fn canvas(mesh: &mut Batch, at: Vec3, turn: Quat, neighborhood: bool) {
    let (width, frame) = if neighborhood {
        (NEIGHBORHOOD_CANVAS_WIDTH, [68, 98, 91])
    } else {
        (CANVAS_WIDTH, [53, 52, 49])
    };
    Fixture { mesh, at, turn }.screen(width, frame);
}

pub(super) fn lobby_program(mesh: &mut Batch, at: Vec3, inward: Vec3) {
    let mut fit = Fixture {
        mesh,
        at,
        turn: Quat::from_rotation_y(inward.x.atan2(inward.z)),
    };
    let frame = [105, 78, 54];
    let mat = [211, 189, 142];
    let ink = [38, 73, 72];
    fit.block([0., 0., 0.], [0.79, 0.72, 0.041], 0., frame);
    fit.block([0., 0., 0.023], [0.73, 0.66, 0.012], 0., mat);
    fit.block([0., 0.084, 0.030], [0.65, 0.40, 0.005], 0., ink);
    for i in 0..9 {
        let t = (i as f32 - 4.) / 4.;
        fit.block(
            [t * 0.287, -0.036 + 0.043 * (i as f32 * 1.56).sin(), 0.034],
            [0.060, 0.096, 0.003],
            0.,
            [106, 137, 107],
        );
    }
    fit.block(
        [-0.167, 0.203, 0.034],
        [0.073, 0.073, 0.003],
        0.,
        [224, 179, 94],
    );
    for (y, w) in [(-0.151, 0.56), (-0.208, 0.42), (-0.264, 0.49)] {
        fit.block([0., y, 0.030], [w, 0.014, 0.006], 0., ink);
    }
}

pub(super) fn fixture(
    mesh: &mut Batch,
    room: RoomKind,
    slot: &worldgen::PropSlot,
    at: Vec3,
    booth: bool,
    neighborhood: bool,
) -> bool {
    let mut fit = Fixture {
        mesh,
        at,
        turn: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
    };
    match (room, slot.role) {
        // The live room groups its chairs before the depth pass so another hall cannot eclipse this one.
        (RoomKind::Meeting, PropRole::Chair) => {}
        (RoomKind::Staff, PropRole::Table) if booth => fit.workbench(),
        (RoomKind::Staff, PropRole::Shelf) if booth => fit.film_cabinet(),
        (_, PropRole::CinemaScreen) if neighborhood => {
            fit.block([0., 0.131, -0.015], [7.35, 0.262, 0.83], 0., [77, 70, 61]);
            fit.block(
                [0., 0.170, -0.438],
                [7.34, 0.036, 0.025],
                0.,
                [156, 111, 64],
            );
            for x in [-3.48, 3.48] {
                fit.block(
                    [x, 0.229, -0.393],
                    [0.195, 0.030, 0.075],
                    0.,
                    [195, 144, 80],
                );
            }
        }
        (_, PropRole::CinemaScreen) => {
            fit.block([0., 0.142, -0.015], [9.68, 0.284, 0.86], 0., [56, 50, 47])
        }
        (_, PropRole::FilmProjector) => fit.projector(),
        _ => return false,
    }
    true
}
