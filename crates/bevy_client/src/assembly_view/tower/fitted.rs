//! Masonry and recessed glazing for the scheduled rooms behind occupied tower bays.

use super::super::*;
use super::{
    Bay, PODIUM_STOREYS, TowerSkin,
    room_windows::{BayDetail, BayUse},
};

const WALL: f32 = -0.5;
const GLASS: f32 = -0.405;
const LINING: f32 = -0.272;

impl TowerSkin {
    pub(in crate::assembly_view) fn fitted_bay(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        bay: Bay,
        use_at: BayDetail,
        finish: Surface,
        street: bool,
    ) {
        let bottom = f32::from(bay.level) * bay.height;
        let top = bottom + bay.height;
        let podium = bay.level < PODIUM_STOREYS;
        let crown = bay.level + 1 == self.storeys;
        let masonry = self.fitted_wall(bay.level, street);
        let key = visual_sample(
            0xec31_2d50_84b6_3f17 ^ u64::from(bay.level),
            Point::new(bay.axis, i32::from(bay.level)),
        );
        let stone = mix_color(
            [0.80, 0.76, 0.68],
            [0.67, 0.63, 0.57],
            if podium { 0.14 } else { 0.32 },
        );
        let stone = tone(stone, 0.96 + 0.08 * unit(key));
        let purpose = if bay.corner {
            BayUse::Opaque
        } else {
            use_at.purpose
        };
        if let Some(opening) = opening(purpose, bottom, bay.height, crown) {
            opening.wall(batch, face, bottom, top, masonry, finish);
            lining(batch, face, opening, purpose, use_at.room_key);
            let detail = face.outward_detail(batch);
            self.reveal(detail, face, opening, purpose, stone, bay.lod);
        } else {
            face.wall_finish(batch, bottom, top, masonry, finish);
        }

        let detail = face.outward_detail(batch);
        if purpose == BayUse::Opaque && !bay.corner {
            let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
            let (gl_w, gl_y0, gl_y1) = if bay.level == 0 {
                (0.68, bottom + 0.30, bottom + bay.height * 0.84)
            } else if crown {
                (0.58, bottom + bay.height * 0.27, bottom + bay.height * 0.80)
            } else {
                (0.62, bottom + bay.height * 0.25, bottom + bay.height * 0.83)
            };
            let half_w = gl_w * 0.5;
            let spandrel_glass = if bay.level == 0 {
                color([0.16, 0.25, 0.30], 0.98)
            } else {
                color([0.17, 0.27, 0.33], 0.96)
            };
            detail.surface_face(
                [
                    at(half_w, gl_y0, -0.518),
                    at(-half_w, gl_y0, -0.518),
                    at(-half_w, gl_y1, -0.518),
                    at(half_w, gl_y1, -0.518),
                ],
                spandrel_glass,
                Surface::FacadeGlass,
            );
            dressed_block(
                detail,
                face,
                Vec3::new(0.0, gl_y0 - 0.032, -0.528),
                Vec3::new(gl_w + 0.08, 0.064, 0.056),
                stone,
            );
            dressed_block(
                detail,
                face,
                Vec3::new(0.0, gl_y1 + 0.034, -0.526),
                Vec3::new(gl_w + 0.08, 0.068, 0.052),
                tone(stone, 0.92),
            );
            if bay.lod != Lod::Far {
                let bronze = color([0.24, 0.22, 0.19], 1.0);
                let gl_mid = (gl_y0 + gl_y1) * 0.5;
                let gl_h = gl_y1 - gl_y0;
                dressed_block(
                    detail,
                    face,
                    Vec3::new(0.0, gl_mid, -0.526),
                    Vec3::new(0.034, gl_h, 0.032),
                    bronze,
                );
                dressed_block(
                    detail,
                    face,
                    Vec3::new(0.0, gl_y0 + gl_h * 0.66, -0.526),
                    Vec3::new(gl_w, 0.030, 0.030),
                    bronze,
                );
            }
        }
        if purpose == BayUse::Living
            && bay.level >= PODIUM_STOREYS
            && !crown
            && bay.lod != Lod::Far
            && (bay.axis + i32::from(bay.level)).rem_euclid(2) == 0
        {
            let iron = color([0.16, 0.16, 0.18], 1.0);
            let ledge_y = bottom + 0.20;
            dressed_block(
                detail,
                face,
                Vec3::new(0.0, ledge_y, -0.568),
                Vec3::new(0.76, 0.062, 0.136),
                stone,
            );
            dressed_block(
                detail,
                face,
                Vec3::new(0.0, ledge_y + 0.56, -0.624),
                Vec3::new(0.74, 0.028, 0.028),
                iron,
            );
            for bx in [-0.34, -0.17, 0.0, 0.17, 0.34] {
                dressed_block(
                    detail,
                    face,
                    Vec3::new(bx, ledge_y + 0.29, -0.624),
                    Vec3::new(0.020, 0.52, 0.020),
                    iron,
                );
            }
        }
        if podium && bay.level == 0 {
            dressed_block(
                detail,
                face,
                Vec3::new(0., bottom + 0.098, -0.512),
                Vec3::new(1., 0.196, 0.047),
                tone(stone, 0.78),
            );
            dressed_block(
                detail,
                face,
                Vec3::new(0., bottom + 0.215, -0.523),
                Vec3::new(1., 0.039, 0.057),
                stone,
            );
        }
        if bay.corner || bay.axis.rem_euclid(self.cadence) == 0 {
            let pier = tone(stone, if podium { 0.96 } else { 0.87 });
            dressed_block(
                detail,
                face,
                Vec3::new(-0.411, bottom + bay.height * 0.5, -0.522),
                Vec3::new(0.164, bay.height - 0.014, 0.071),
                pier,
            );
            if !bay.corner && (podium || crown) && bay.lod != Lod::Far {
                dressed_block(
                    detail,
                    face,
                    Vec3::new(-0.411, top - 0.221, -0.541),
                    Vec3::new(0.178, 0.103, 0.088),
                    stone,
                );
            }
        }
        if bay.level + 1 == PODIUM_STOREYS || crown {
            dressed_block(
                detail,
                face,
                Vec3::new(0., top - 0.131, -0.541),
                Vec3::new(1., 0.092, 0.108),
                tone(stone, 0.89),
            );
            dressed_block(
                detail,
                face,
                Vec3::new(0., top - 0.068, -0.564),
                Vec3::new(1., 0.035, 0.140),
                stone,
            );
        }
    }

    fn reveal(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        opening: Opening,
        purpose: BayUse,
        stone: Tint,
        lod: Lod,
    ) {
        let half = opening.width * 0.5;
        let sill = opening.center - opening.height * 0.5;
        let head = opening.center + opening.height * 0.5;
        let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
        let jamb = tone(stone, 0.56);
        for x in [-half, half] {
            let mut wall = [
                at(x, sill, WALL),
                at(x, sill, LINING),
                at(x, head, LINING),
                at(x, head, WALL),
            ];
            if x < 0. {
                wall.reverse();
            }
            batch.surface_face(wall, jamb, Surface::TowerDressedStone);
        }
        batch.surface_face(
            [
                at(-half, head, WALL),
                at(half, head, WALL),
                at(half, head, LINING),
                at(-half, head, LINING),
            ],
            tone(jamb, 0.72),
            Surface::TowerDressedStone,
        );
        let projection = if purpose == BayUse::Lobby {
            0.08
        } else {
            0.064
        };
        dressed_block(
            batch,
            face,
            Vec3::new(0., sill - 0.026, WALL + (LINING - WALL - projection) * 0.5),
            Vec3::new(opening.width + 0.076, 0.057, LINING - WALL + projection),
            stone,
        );
        if lod == Lod::Near {
            dressed_block(
                batch,
                face,
                Vec3::new(0., sill - 0.055, WALL - projection * 0.70),
                Vec3::new(opening.width + 0.060, 0.018, 0.035),
                tone(stone, 0.80),
            );
        }
        let enamel = mix_color(
            [0.31, 0.35, 0.36],
            [0.33, 0.26, 0.19],
            if purpose == BayUse::Lobby { 0.65 } else { 0.23 },
        );
        let frame_width = if matches!(purpose, BayUse::Landing | BayUse::Service) {
            0.030
        } else {
            0.036
        };
        let frame = |b: &mut Batch, x, y, width, height| {
            b.oriented_box(
                at(x, y, GLASS - 0.012),
                Vec3::new(width, height, 0.047),
                face.rotation,
                enamel,
            );
        };
        for x in [-half + frame_width * 0.5, half - frame_width * 0.5] {
            frame(batch, x, opening.center, frame_width, opening.height);
        }
        for y in [sill + frame_width * 0.5, head - frame_width * 0.5] {
            frame(batch, 0., y, opening.width - 2. * frame_width, frame_width);
        }
        let inner = half - frame_width;
        let lower = sill + frame_width;
        let upper = head - frame_width;
        batch.surface_face(
            [
                at(inner, lower, GLASS),
                at(-inner, lower, GLASS),
                at(-inner, upper, GLASS),
                at(inner, upper, GLASS),
            ],
            self.glass,
            Surface::Glass,
        );
        if lod != Lod::Far {
            if matches!(purpose, BayUse::Lobby | BayUse::Living) {
                frame(batch, 0., opening.center, 0.032, upper - lower);
            }
            if purpose != BayUse::Service {
                let fraction = if purpose == BayUse::Rest { 0.5 } else { 0.68 };
                frame(
                    batch,
                    0.,
                    lower + (upper - lower) * fraction,
                    inner * 2.,
                    0.031,
                );
            }
        }
    }
}

fn opening(purpose: BayUse, bottom: f32, height: f32, crown: bool) -> Option<Opening> {
    let (width, sill, head): (f32, f32, f32) = match purpose {
        BayUse::Opaque => return None,
        BayUse::Lobby => (0.646, 0.192, 0.86),
        BayUse::Corridor => (0.462, 0.30, 0.84),
        BayUse::Landing => (0.394, 0.253, 0.84),
        BayUse::Living => (0.644, 0.255, 0.855),
        BayUse::Rest => (0.593, 0.31, 0.82),
        BayUse::Service => (0.421, 0.414, 0.78),
    };
    let head = if crown { head.min(0.82) } else { head };
    Some(Opening::new(
        Sash::Steel,
        width,
        (head - sill) * height,
        bottom + (head + sill) * height * 0.5,
    ))
}

fn lining(batch: &mut Batch, face: &FacadeFace, opening: Opening, purpose: BayUse, key: u64) {
    let (w, h, middle) = (opening.width, opening.height, opening.center);
    let plate = |b: &mut Batch, [x, y, z]: [f32; 3], [width, height]: [f32; 2], tint: Tint| {
        face.panel(
            b,
            Vec3::new(x, middle + y, z),
            Vec2::new(width, height),
            tint,
        );
    };
    let shadow = match purpose {
        BayUse::Lobby => [0.225, 0.286, 0.269],
        BayUse::Landing => [0.21, 0.29, 0.31],
        BayUse::Corridor => [0.145, 0.214, 0.236],
        BayUse::Service => [0.52, 0.60, 0.572],
        _ => [0.158, 0.207, 0.203],
    };
    // A backing keeps a dark window behind the retained occlusion plane when
    // the explorer is looking at the shell from the street.
    plate(batch, [0., 0., LINING], [w, h], color(shadow, 1.));
    if purpose == BayUse::Service {
        plate(
            batch,
            [0., h * 0.26, LINING - 0.006],
            [w, h * 0.42],
            color([0.68, 0.71, 0.66], 0.88),
        );
    } else if matches!(purpose, BayUse::Lobby | BayUse::Landing | BayUse::Corridor) {
        let sky_return = color(
            [0.31, 0.414, 0.446],
            if purpose == BayUse::Landing {
                0.83
            } else {
                0.64
            },
        );
        plate(
            batch,
            [0., h * 0.24, LINING - 0.006],
            [w, h * 0.50],
            sky_return,
        );
    } else {
        let cloth =
            [[0.64, 0.60, 0.514], [0.55, 0.59, 0.558], [0.57, 0.47, 0.36]][(key % 3) as usize];
        let width = w * if purpose == BayUse::Rest {
            0.28 + 0.08 * unit(key >> 9)
        } else {
            0.18 + 0.04 * unit(key >> 9)
        };
        for sign in [-1., 1.] {
            let center = sign * (w - width) * 0.5;
            plate(
                batch,
                [center, 0., LINING - 0.006],
                [width, h],
                color(cloth, 0.79),
            );
            plate(
                batch,
                [center + sign * width * 0.18, 0., LINING - 0.009],
                [width * 0.22, h],
                color(cloth, 0.65),
            );
        }
    }
}

fn tone(tint: Tint, light: f32) -> Tint {
    [tint[0] * light, tint[1] * light, tint[2] * light, tint[3]]
}

fn dressed_block(batch: &mut Batch, face: &FacadeFace, center: Vec3, size: Vec3, tint: Tint) {
    let at = |x, y, z| face.base + face.rotation * (center + Vec3::new(x, y, z) * size * 0.5);
    let lower = [
        at(-1., -1., -1.),
        at(-1., -1., 1.),
        at(1., -1., 1.),
        at(1., -1., -1.),
    ];
    let upper = lower.map(|point| point + Vec3::Y * size.y);
    for i in 0..4 {
        let j = (i + 1) % 4;
        batch.surface_face(
            [lower[i], lower[j], upper[j], upper[i]],
            tint,
            Surface::TowerDressedStone,
        );
    }
    batch.surface_face(upper, tint, Surface::TowerDressedStone);
    batch.surface_face(
        [lower[3], lower[2], lower[1], lower[0]],
        tint,
        Surface::TowerDressedStone,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_tower_shell_has_apertures_and_keeps_the_recessed_backing() {
        let kit = Kit::default();
        let plan = super::super::fixture();
        let tower =
            TowerSkin::from_plan(&plan, kit.style(Role::Wall), kit.style(Role::Door), 42).unwrap();
        let height = 2.8;
        for side in 0..4 {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let face = FacadeFace {
                base: Vec3::new(-31., FLOOR, 48.),
                rotation,
            };
            for purpose in [
                BayUse::Opaque,
                BayUse::Lobby,
                BayUse::Corridor,
                BayUse::Landing,
                BayUse::Living,
                BayUse::Rest,
                BayUse::Service,
            ] {
                let mut shell = Batch::default();
                tower.fitted_bay(
                    &mut shell,
                    &face,
                    Bay {
                        level: 0,
                        height,
                        axis: 1,
                        corner: false,
                        lod: Lod::Near,
                    },
                    BayDetail {
                        purpose,
                        room_key: 42,
                    },
                    Surface::Brick,
                    true,
                );
                let ray = Ray3d::new(
                    face.base + rotation * Vec3::new(0., height * 0.59, -2.),
                    Dir3::new(rotation * Vec3::Z).unwrap(),
                );
                let mesh = shell.into_mesh();
                assert_eq!(
                    exterior_blocks_actor(&mesh, &Affine3A::IDENTITY, ray, 1.58),
                    purpose == BayUse::Opaque
                );
                assert!(exterior_blocks_actor(&mesh, &Affine3A::IDENTITY, ray, 2.));
            }
        }
    }
}
