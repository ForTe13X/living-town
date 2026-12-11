//! Exterior openings in metre units. The shell returns into the reveal and
//! the glazing sits behind the sill, casing and operable sash.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sash {
    DoubleHung,
    Domestic,
    Shopfront,
    Stocked,
    Steel,
    Privacy,
}

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub(super) sash: Sash,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) center: f32,
}

impl Opening {
    pub(super) fn retail(bottom: f32) -> Self {
        Self::new(Sash::Stocked, 0.90, 1.56, bottom + 1.27)
    }

    pub(super) fn new(sash: Sash, width: f32, height: f32, center: f32) -> Self {
        Self {
            sash,
            width,
            height,
            center,
        }
    }

    pub(super) fn wall(
        self,
        batch: &mut Batch,
        face: &FacadeFace,
        bottom: f32,
        top: f32,
        tint: Tint,
        surface: Surface,
    ) {
        let w = self.width * 0.5;
        let sill = self.center - self.height * 0.5;
        let head = self.center + self.height * 0.5;
        for [x0, x1, y0, y1] in [
            [-0.5, 0.5, bottom, sill],
            [-0.5, 0.5, head, top],
            [-0.5, -w, sill, head],
            [w, 0.5, sill, head],
        ] {
            if x1 > x0 && y1 > y0 {
                let at = |x, y| face.base + face.rotation * Vec3::new(x, y, -0.5);
                batch.surface_face(
                    [at(x1, y0), at(x0, y0), at(x0, y1), at(x1, y1)],
                    tint,
                    surface,
                );
            }
        }
    }

    pub(super) fn fit_architecture(
        self,
        batch: &mut Batch,
        face: &FacadeFace,
        (point, lod): (Point, Lod),
        (frame, glass): (Tint, Tint),
        fitting: highstreet_facade::Fitting,
    ) {
        if lod != Lod::Near {
            self.fit(batch, face, point, lod, frame, glass);
            return;
        }
        let detail = face.outward_detail(batch);
        detail.facade_fittings.push(highstreet_facade::Mount {
            fitting,
            pose: Transform::from_translation(
                face.base + face.rotation * Vec3::new(0.0, self.center, -0.5),
            )
            .with_rotation(face.rotation),
        });
        self.pane(
            detail,
            face,
            self.width - 0.108,
            self.height - 0.108,
            sky(glass),
        );
    }

    pub(super) fn fit(
        self,
        batch: &mut Batch,
        face: &FacadeFace,
        point: Point,
        lod: Lod,
        frame: Tint,
        glass: Tint,
    ) {
        let batch = face.outward_detail(batch);
        let Self {
            width: w,
            height: h,
            center: y,
            sash,
        } = self;
        let at = |x, dy, z| face.base + face.rotation * Vec3::new(x, y + dy, z);
        let plate = |b: &mut Batch, x, dy, z, w, h, t| {
            face.panel(b, Vec3::new(x, y + dy, z), Vec2::new(w, h), t)
        };
        let block = |b: &mut Batch, x, dy, z, w, h, d, t| {
            b.oriented_box(at(x, dy, z), Vec3::new(w, h, d), face.rotation, t)
        };
        let trim = |k: f32| [frame[0] * k, frame[1] * k, frame[2] * k, 1.0];
        let key = visual_sample((y * 16.).round() as u64, point);
        let sky = sky(glass);
        let recess = color([0.19, 0.18, 0.16], 1.0);
        if lod == Lod::Far {
            plate(batch, 0., 0., -0.501, w, h, trim(0.83));
            plate(batch, 0., 0., -0.504, w - 0.09, h - 0.10, sky);
            return;
        }

        // Deep jambs cast a visible moving shadow over the window dressing.
        let jamb = if sash == Sash::Steel { 0.036 } else { 0.054 };
        for sign in [-1., 1.] {
            block(
                batch,
                sign * (w - jamb) * 0.5,
                0.,
                -0.474,
                jamb,
                h,
                0.148,
                frame,
            );
        }
        block(batch, 0., (h - jamb) * 0.5, -0.485, w, jamb, 0.164, frame);
        block(
            batch,
            0.,
            -h * 0.5,
            -0.492,
            w + 0.064,
            0.073,
            0.22,
            trim(1.11),
        );
        if !matches!(sash, Sash::Stocked | Sash::Domestic) {
            plate(batch, 0., 0., -0.388, w, h, recess);
            plate(batch, 0., h * 0.17, -0.396, w - 0.06, h * 0.55, sky);
        }

        let inside_width = w - 2. * jamb;
        let inside_height = h - 2. * jamb;
        if sash == Sash::Privacy {
            plate(
                batch,
                0.,
                0.,
                -0.409,
                inside_width,
                inside_height,
                color([0.65, 0.71, 0.67], 0.9),
            );
        } else if sash == Sash::DoubleHung && !key.is_multiple_of(6) {
            let linen = if key & 4 == 0 {
                color([0.70, 0.61, 0.46], 0.92)
            } else {
                color([0.75, 0.74, 0.66], 0.92)
            };
            if key & 1 == 0 {
                let drop = inside_height * (0.19 + 0.40 * unit(key.rotate_right(8)));
                plate(
                    batch,
                    0.,
                    (inside_height - drop) * 0.5,
                    -0.412,
                    inside_width,
                    drop,
                    linen,
                );
                plate(
                    batch,
                    0.,
                    inside_height * 0.5 - drop,
                    -0.414,
                    inside_width,
                    0.022,
                    trim(0.55),
                );
            } else {
                let cw = inside_width * (0.17 + 0.12 * unit(key.rotate_right(8)));
                for sign in [-1., 1.] {
                    let x = sign * (inside_width - cw) * 0.5;
                    plate(batch, x, 0., -0.411, cw, inside_height, linen);
                    if lod == Lod::Near {
                        plate(
                            batch,
                            x + cw * 0.15,
                            0.,
                            -0.414,
                            cw * 0.16,
                            inside_height,
                            trim(0.78),
                        );
                    }
                }
            }
        }

        self.pane(batch, face, inside_width, inside_height, sky);
        let rail = match sash {
            Sash::DoubleHung | Sash::Domestic => 0.,
            Sash::Shopfront | Sash::Stocked => h * 0.27,
            Sash::Steel => 0.,
            Sash::Privacy => return,
        };
        block(
            batch,
            0.,
            rail,
            -0.472,
            inside_width,
            if sash == Sash::Steel { 0.026 } else { 0.042 },
            0.052,
            trim(0.90),
        );
        if sash == Sash::Steel || (sash == Sash::DoubleHung && key.is_multiple_of(4)) {
            block(
                batch,
                0.,
                0.,
                -0.471,
                0.029,
                inside_height,
                0.046,
                trim(0.86),
            );
        }
        if lod == Lod::Near && matches!(sash, Sash::DoubleHung | Sash::Domestic) {
            block(
                batch,
                0.,
                h * 0.5 + 0.026,
                -0.526,
                w + 0.08,
                0.052,
                0.090,
                trim(1.09),
            );
        }
    }

    fn pane(self, batch: &mut Batch, face: &FacadeFace, width: f32, height: f32, tint: Tint) {
        let at = |x, dy| face.base + face.rotation * Vec3::new(x, self.center + dy, -0.451);
        let (hw, hh) = (width * 0.5, height * 0.5);
        batch.surface_face(
            [at(hw, -hh), at(-hw, -hh), at(-hw, hh), at(hw, hh)],
            tint,
            if self.sash == Sash::Stocked {
                Surface::DisplayGlass
            } else {
                Surface::Glass
            },
        );
    }
}

fn sky(glass: Tint) -> Tint {
    [
        glass[0] * 0.55 + 0.045,
        glass[1] * 0.55 + 0.083,
        glass[2] * 0.55 + 0.109,
        1.0,
    ]
}

/// End casing on actual exposed corners, fitted within each storey's cutaway.
pub(super) fn corner(
    batch: &mut Batch,
    face: &FacadeFace,
    sides: [bool; 4],
    side: usize,
    bottom: f32,
    facade: &RegionalFacade,
    lod: Lod,
) {
    if lod == Lod::Far {
        return;
    }
    let batch = face.outward_detail(batch);
    let (finish, trim, height) = (facade.finish, facade.frame, facade.storey_height);
    let stone = limestone(trim);
    for (sign, edge) in [(1., (side + 1) % 4), (-1., (side + 3) % 4)] {
        if !sides[edge] {
            continue;
        }
        let block = |b: &mut Batch, w, h, dy, d, t| {
            b.oriented_box(
                face.base + face.rotation * Vec3::new(sign * (0.5 - w * 0.5), bottom + dy, -0.512),
                Vec3::new(w, h, d),
                face.rotation,
                t,
            )
        };
        match finish {
            Surface::Siding => block(batch, 0.105, height, height * 0.5, 0.047, trim),
            Surface::StripBrick if lod == Lod::Near => {
                let rows = (height / 0.33).round().max(1.) as i32;
                let h = height / rows as f32;
                for row in 0..rows {
                    let long = (row + side as i32) % 2 == 0;
                    block(
                        batch,
                        if long { 0.31 } else { 0.16 },
                        h - 0.019,
                        (row as f32 + 0.5) * h,
                        0.066,
                        stone,
                    );
                }
            }
            _ => {}
        }
    }
}

fn limestone(trim: Tint) -> Tint {
    let stone = color([0.79, 0.75, 0.67], 1.);
    std::array::from_fn(|i| stone[i] * 0.88 + trim[i] * 0.12)
}

/// Continuous cut-stone cornice. Four bevels form its shadow line and
/// sloping weather surface without coincident end caps at each metre.
pub(super) fn cornice(batch: &mut Batch, face: &FacadeFace, top: f32, trim: Tint) {
    let batch = face.outward_detail(batch);
    let profile = [
        (-0.50, -0.195),
        (-0.53, -0.17),
        (-0.54, -0.095),
        (-0.596, -0.076),
        (-0.596, -0.018),
        (-0.50, 0.0),
    ];
    let stone = limestone(trim);
    for segment in profile.windows(2) {
        let at = |x, i: usize| {
            face.base + face.rotation * Vec3::new(x, top + segment[i].1, segment[i].0)
        };
        batch.face([at(0.5, 0), at(-0.5, 0), at(-0.5, 1), at(0.5, 1)], stone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protruding_sashes_follow_the_outward_wall_as_the_camera_turns() {
        let mut app = App::new();
        app.add_systems(Update, face_exterior_detail);
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Transform::from_xyz(6., 4., 8.).looking_at(Vec3::ZERO, Vec3::Y),
            ))
            .id();
        let panes = SIDES.map(|(x, z)| {
            app.world_mut()
                .spawn(ExteriorDetailFacing(Vec3::new(x as f32, 0., z as f32)))
                .id()
        });
        for (where_at, expected) in [
            (Vec3::new(6., 4., 8.), [false, true, true, false]),
            (Vec3::new(-6., 4., -8.), [true, false, false, true]),
        ] {
            *app.world_mut().get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(where_at).looking_at(Vec3::ZERO, Vec3::Y);
            app.update();
            assert_eq!(
                panes.map(|p| app.world().get::<Visibility>(p) == Some(&Visibility::Inherited)),
                expected
            );
        }
    }

    #[test]
    fn masonry_leaves_the_actual_glazed_aperture_clear_in_every_orientation() {
        let opening = Opening::new(Sash::DoubleHung, 0.78, 1.18, 1.4);
        for side in 0..4 {
            let face = FacadeFace {
                base: Vec3::new(3., 0.02, 5.),
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
            };
            let mut batch = Batch::default();
            opening.wall(&mut batch, &face, 0., 2.8, [1.; 4], Surface::Brick);
            let mut area = 0.;
            let inverse = face.rotation.inverse();
            for quad in batch.positions.chunks_exact(4) {
                let local = |i: usize| inverse * (Vec3::from_array(quad[i]) - face.base);
                let (a, c) = (local(0), local(2));
                let xmin = a.x.min(c.x);
                let xmax = a.x.max(c.x);
                let ymin = a.y.min(c.y);
                let ymax = a.y.max(c.y);
                assert!(
                    xmax <= -0.39 + 1e-5
                        || xmin >= 0.39 - 1e-5
                        || ymax <= 0.81 + 1e-5
                        || ymin >= 1.99 - 1e-5
                );
                area += (xmax - xmin) * (ymax - ymin);
            }
            assert!((area - (2.8 - 0.78 * 1.18)).abs() < 1e-4);
            opening.fit(
                &mut batch,
                &face,
                Point::new(-43, -25),
                Lod::Near,
                [0.5; 4],
                [0.25; 4],
            );
            let batch = face.outward_detail(&mut batch);
            let &(index, _) = batch
                .surface_quads
                .iter()
                .find(|(_, s)| *s == Surface::Glass)
                .unwrap();
            let pane = inverse
                * (Vec3::from_array(batch.positions[batch.indices[index] as usize]) - face.base);
            assert!(pane.z > -0.5 && pane.z < -0.4);
        }
    }
}
