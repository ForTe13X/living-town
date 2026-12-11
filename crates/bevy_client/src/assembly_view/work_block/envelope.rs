use super::*;

pub(super) struct Envelope {
    tenant: WorksTenant,
    pub(super) body: [f32; 3],
    pub(super) metal: [f32; 3],
    height: f32,
    phase: i32,
    loading_bays: usize,
}

impl Envelope {
    pub(super) fn new(tenant: WorksTenant, seed: u64, loading_bays: usize) -> Self {
        let (body, metal, height) = match tenant.kind {
            WorksTenantKind::Office => ([0.80, 0.70, 0.55], [0.26, 0.34, 0.34], 3.38),
            WorksTenantKind::Retail => ([0.89, 0.80, 0.64], [0.22, 0.36, 0.34], 3.55),
            WorksTenantKind::Warehouse => ([0.77, 0.65, 0.55], [0.32, 0.34, 0.32], 4.64),
            WorksTenantKind::Service => ([0.67, 0.63, 0.53], [0.31, 0.35, 0.29], 3.97),
        };
        Self {
            tenant,
            body,
            metal,
            height,
            phase: (visual_sample(seed, tenant.door) % 3) as i32,
            loading_bays,
        }
    }
    pub(super) fn coordinates(&self, p: Point) -> (i32, i32) {
        coordinates(self.tenant, p)
    }

    fn high_bay(&self) -> bool {
        matches!(
            self.tenant.kind,
            WorksTenantKind::Warehouse | WorksTenantKind::Service
        )
    }

    fn roof_axis(&self) -> f32 {
        let t = self.tenant;
        if self.loading_bays > 1 || t.left_of_aisle != t.width / 2 {
            (t.width - 1) as f32 * 0.5 - t.left_of_aisle as f32
        } else {
            0.0
        }
    }

    pub(super) fn roof(&self, b: &mut Batch, at: Vec3, p: Point, outer: [bool; 4], lod: Lod) {
        let [dx, dy] = self.tenant.inward;
        let tangent = Vec3::new(dy as f32, 0., -dx as f32);
        let (lateral, _) = self.coordinates(p);
        let incline = |v: Vec3| {
            if self.high_bay() {
                let x = lateral as f32 + v.dot(tangent) - self.roof_axis();
                let half = self.tenant.width as f32 * 0.5;
                (1. - (x / half).abs()).max(0.) * 0.67
            } else {
                0.
            }
        };
        let edge = [
            Vec3::new(-0.5, 0., -0.5),
            Vec3::new(-0.5, 0., 0.5),
            Vec3::new(0.5, 0., 0.5),
            Vec3::new(0.5, 0., -0.5),
        ];
        let top = |v: Vec3| at + v + Vec3::Y * (self.height + incline(v));
        b.surface_face(
            edge.map(top),
            if self.high_bay() {
                color([0.53, 0.55, 0.54], 1.)
            } else {
                color([0.44, 0.43, 0.40], 1.)
            },
            if self.high_bay() {
                Surface::Sheet
            } else {
                Surface::Felt
            },
        );
        for (side, true_edge) in outer.into_iter().enumerate() {
            if !true_edge {
                continue;
            }
            let (x, z) = SIDES[side];
            let out = Vec3::new(x as f32, 0., z as f32);
            let local = Vec3::new(-out.z, 0., out.x);
            let (a, c) = ((out - local) * 0.5, (out + local) * 0.5);
            let extra = if self.high_bay() { 0.07 } else { 0.25 };
            let p = |v| top(v) + Vec3::Y * extra;
            b.face(
                [
                    at + a + Vec3::Y * (self.height - 0.09),
                    at + c + Vec3::Y * (self.height - 0.09),
                    p(c),
                    p(a),
                ],
                color(self.metal, 0.87),
            );
            if lod != Lod::Far {
                // Folded cap covers the top of the parapet. It follows both pitched ends.
                b.face(
                    [
                        p(a) + out * 0.048,
                        p(a) - out * 0.104,
                        p(c) - out * 0.104,
                        p(c) + out * 0.048,
                    ],
                    color([0.58, 0.57, 0.52], 1.),
                );
            }
        }
    }

    fn shutter(&self, side: usize, front: usize, lateral: i32, depth: i32) -> bool {
        let rear = side == (front + 2) % 4;
        if self.loading_bays > 1 || (rear && self.loading_bays > 0) {
            return false;
        }
        match self.tenant.kind {
            WorksTenantKind::Warehouse | WorksTenantKind::Service if rear =>
            // Independent hand doors stay centered. Adjacent loading doors have
            // closed curtains and guides and occupy physically solid wall bays.
            {
                (2..=4).contains(&lateral.abs()) && lateral.abs() < self.tenant.width / 2 - 1
            }
            WorksTenantKind::Warehouse if side != front && !rear => {
                (4..=6).contains(&depth)
                    || (11..=13).contains(&depth) && depth < self.tenant.depth - 2
            }
            WorksTenantKind::Retail if rear => {
                (2..=4).contains(&lateral) && lateral < self.tenant.width / 2 - 1
            }
            _ => false,
        }
    }

    fn outer_material(&self) -> (Tint, Surface) {
        if self.tenant.kind == WorksTenantKind::Office {
            // Golden face brick is distinct from the painted concrete block inside.
            ([0.94, 1.32, 0.66, 1.], Surface::MillBrick)
        } else {
            ([0.74, 0.70, 0.64, 1.], Surface::MillBrick)
        }
    }

    pub(super) fn loading_lintel(&self, batch: &mut Batch, face: &FacadeFace) {
        let height = super::loading::HOOD_HEIGHT;
        let (tint, material) = self.outer_material();
        face.wall_finish(batch, height, self.height, tint, material);
        let reverse = FacadeFace {
            base: face.base + face.rotation * Vec3::new(0.0, 0.0, -0.89),
            rotation: face.rotation * Quat::from_rotation_y(std::f32::consts::PI),
        };
        reverse.wall_finish(batch, height, self.height, tint, material);
        let corner = |x, z| face.base + face.rotation * Vec3::new(x, height, z);
        batch.face(
            [
                corner(-0.5, -0.50),
                corner(0.5, -0.50),
                corner(0.5, -0.39),
                corner(-0.5, -0.39),
            ],
            color(self.metal, 0.93),
        );
    }

    fn opening(
        &self,
        p: Point,
        side: usize,
        front: usize,
        room: Option<FloorCellKind>,
    ) -> Option<Opening> {
        let (x, row) = self.coordinates(p);
        let public = side == front;
        let rear = side == (front + 2) % 4;
        if self.shutter(side, front, x, row) {
            return None;
        }
        let axis = if public || rear { x } else { row };
        let ends = if public || rear {
            let left = -self.tenant.left_of_aisle;
            x == left || x == left + self.tenant.width - 1
        } else {
            row == 0 || row == self.tenant.depth - 1
        };
        let bath = room == Some(FloorCellKind::Room(RoomKind::Bath));
        let show = public && !ends && !bath && x.abs() <= self.tenant.width / 2 - 2;
        if bath || ends {
            None
        } else {
            match self.tenant.kind {
                WorksTenantKind::Office if public && x.abs() <= 3 => {
                    Some(Opening::new(Sash::Stocked, 0.96, 1.62, 1.64))
                }
                WorksTenantKind::Office if !rear && (axis + self.phase).rem_euclid(4) < 2 => {
                    Some(Opening::new(Sash::Steel, 0.85, 1.18, 1.75))
                }
                WorksTenantKind::Retail if show => {
                    Some(Opening::new(Sash::Stocked, 0.975, 1.91, 1.42))
                }
                WorksTenantKind::Retail if !rear && !public && row <= 3 => {
                    Some(Opening::new(Sash::Stocked, 0.91, 1.75, 1.48))
                }
                WorksTenantKind::Warehouse | WorksTenantKind::Service
                    if (axis + self.phase).rem_euclid(5) < 3 =>
                {
                    Some(Opening::new(Sash::Steel, 0.91, 0.76, self.height - 1.0))
                }
                _ => None,
            }
        }
    }

    pub(super) fn solid_office_bay(
        &self,
        point: Point,
        side: usize,
        front: usize,
        room: RoomKind,
    ) -> bool {
        point != self.tenant.door
            && point != self.tenant.service_door()
            && self
                .opening(point, side, front, Some(FloorCellKind::Room(room)))
                .is_none()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn interior_face(
        &self,
        panels: &mut surfaces::SurfaceBatches,
        details: &mut Batch,
        face: &FacadeFace,
        p: Point,
        side: usize,
        front: usize,
        room: Option<FloorCellKind>,
        open: bool,
        lod: Lod,
    ) {
        let inside = FacadeFace {
            base: face.base,
            rotation: face.rotation * Quat::from_rotation_y(std::f32::consts::PI),
        };
        let surface = if self.tenant.kind == WorksTenantKind::Warehouse {
            Surface::MillBrick
        } else {
            Surface::WorksBlock
        };
        let paint = if surface == Surface::MillBrick {
            [0.80, 0.69, 0.62, 1.]
        } else if self.tenant.fitted_office {
            [1.19, 1.20, 1.16, 1.]
        } else {
            [0.76, 0.74, 0.63, 1.]
        };
        let panel = panels.with(surface);
        let (x, row) = self.coordinates(p);
        if p == self.tenant.door || p == self.tenant.service_door() {
            inside.wall_finish(panel, 2.31, self.height, paint, surface);
            if !open {
                inside.panel(
                    inside.outward_detail(details),
                    Vec3::new(0., 1.155, -0.498),
                    Vec2::new(0.86, 2.31),
                    color(self.metal, 1.),
                );
            }
        } else if self.shutter(side, front, x, row) {
            let h = if self.high_bay() { 3.11 } else { 2.53 };
            inside.wall_finish(panel, h, self.height, paint, surface);
            let d = inside.outward_detail(details);
            inside.panel(
                d,
                Vec3::new(0., h * 0.5, -0.50),
                Vec2::new(1., h),
                color([0.53, 0.55, 0.52], 1.),
            );
            if lod != Lod::Far {
                for n in 1..(h / 0.155) as i32 {
                    inside.panel(
                        d,
                        Vec3::new(0., n as f32 * 0.155, -0.504),
                        Vec2::new(1., 0.024),
                        color([0.38, 0.37, 0.35], 1.),
                    );
                }
            }
        } else if let Some(window) = self.opening(p, side, front, room) {
            window.wall(panel, &inside, 0., self.height, paint, surface);
            window.fit(
                details,
                &inside,
                p,
                lod,
                color(self.metal, 1.),
                color([0.44, 0.53, 0.54], 1.),
            );
        } else {
            inside.wall_finish(panel, 0., self.height, paint, surface);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn bay(
        &self,
        b: &mut Batch,
        face: &FacadeFace,
        p: Point,
        side: usize,
        front: usize,
        room: Option<FloorCellKind>,
        lod: Lod,
    ) {
        let (x, row) = self.coordinates(p);
        let public = side == front;
        let rear = side == (front + 2) % 4;
        let axis = if public || rear { x } else { row };
        let (body, skin) = self.outer_material();
        if self.shutter(side, front, x, row) {
            let left = if public || rear {
                self.tenant.point(x - 1, row)
            } else {
                self.tenant.point(x, row - 1)
            };
            let right = if public || rear {
                self.tenant.point(x + 1, row)
            } else {
                self.tenant.point(x, row + 1)
            };
            let ab = self.coordinates(left);
            let cd = self.coordinates(right);
            let borders = [
                !self.shutter(side, front, ab.0, ab.1),
                !self.shutter(side, front, cd.0, cd.1),
            ];
            // Convert local run ends into the face's handedness.
            let positive = if public || rear {
                self.tenant.point(x + 1, row)
            } else {
                self.tenant.point(x, row + 1)
            };
            let along = ground(positive) - ground(p);
            let borders = if along.dot(face.rotation * Vec3::X) < 0. {
                [borders[1], borders[0]]
            } else {
                borders
            };
            self.closed_bay(b, face, borders, lod);
            return;
        }
        let opening = self.opening(p, side, front, room);
        if let Some(opening) = opening {
            opening.wall(b, face, 0., self.height, body, skin);
            opening.fit(
                b,
                face,
                p,
                lod,
                color(self.metal, 1.1),
                color([0.45, 0.55, 0.55], 1.),
            );
            if self.tenant.kind == WorksTenantKind::Office && public && lod != Lod::Far {
                // A venetian blind hangs behind the window head; drawers, desks and the
                // floor remain visible through the independent panes underneath.
                let details = face.outward_detail(b);
                for n in 0..4 {
                    face.panel(
                        details,
                        Vec3::new(0., 2.36 - 0.071 * n as f32, -0.348),
                        Vec2::new(0.82, 0.034),
                        color([0.63, 0.62, 0.54], 0.92),
                    );
                }
            }
        } else {
            face.wall_finish(b, 0., self.height, body, skin);
        }
        let details = face.outward_detail(b);
        let block = |b_: &mut Batch, x, y, z, w, h, d, t| block(b_, face, [x, y, z], [w, h, d], t);
        block(
            details,
            0.,
            0.12,
            -0.528,
            1.,
            0.24,
            0.084,
            color([0.52, 0.49, 0.43], 1.),
        );
        if self.tenant.kind == WorksTenantKind::Retail && public {
            block(
                details,
                0.,
                2.64,
                -0.574,
                1.,
                0.18,
                0.16,
                color(self.metal, 1.),
            );
            block(
                details,
                0.,
                2.69,
                -0.59,
                1.,
                0.041,
                0.19,
                color([0.75, 0.72, 0.58], 1.),
            );
        } else if self.high_bay() && (axis + self.phase).rem_euclid(5) == 4 {
            block(
                details,
                -0.41,
                self.height * 0.5,
                -0.53,
                0.14,
                self.height,
                0.105,
                color([0.43, 0.38, 0.33], 1.),
            );
        }
    }

    fn closed_bay(&self, b: &mut Batch, face: &FacadeFace, ends: [bool; 2], lod: Lod) {
        let h = if self.high_bay() { 3.11 } else { 2.53 };
        face.wall_finish(
            b,
            h,
            self.height,
            [0.74, 0.70, 0.64, 1.],
            Surface::MillBrick,
        );
        let gray = color([0.53, 0.55, 0.52], 1.);
        face.panel(b, Vec3::new(0., h * 0.5, -0.483), Vec2::new(1., h), gray);
        let b = face.outward_detail(b);
        if lod != Lod::Far {
            let folds = (h / 0.155).round() as i32;
            for i in 1..folds {
                let y = h * i as f32 / folds as f32;
                block(
                    b,
                    face,
                    [0., y, -0.50],
                    [1., 0.026, 0.043],
                    color([0.36, 0.37, 0.35], 1.),
                );
            }
        }
        for (i, end) in ends.into_iter().enumerate() {
            if end {
                block(
                    b,
                    face,
                    [i as f32 - 0.5, h * 0.5, -0.535],
                    [0.11, h, 0.107],
                    color(self.metal, 1.),
                );
            }
        }
        block(
            b,
            face,
            [0., h + 0.081, -0.57],
            [1., 0.17, 0.19],
            color(self.metal, 1.),
        );
        block(
            b,
            face,
            [0., 0.052, -0.515],
            [1., 0.104, 0.081],
            color([0.28, 0.29, 0.27], 1.),
        );
    }

    pub(super) fn entry(
        &self,
        b: &mut Batch,
        face: &FacadeFace,
        public: bool,
        open: bool,
        lod: Lod,
    ) {
        let h = if self.high_bay() { 2.42 } else { 2.31 };
        let shown = public
            && matches!(
                self.tenant.kind,
                WorksTenantKind::Retail | WorksTenantKind::Office
            );
        let (body, surface) = self.outer_material();
        face.wall_finish(b, h, self.height, body, surface);
        let frame = color(self.metal, 1.);
        for x in [-0.463, 0.463] {
            block(b, face, [x, h * 0.5, -0.37], [0.074, h, 0.25], frame);
        }
        block(b, face, [0., h - 0.038, -0.37], [1., 0.076, 0.25], frame);
        if !open {
            block(
                b,
                face,
                [0., h * 0.49, -0.29],
                [0.854, h - 0.124, 0.066],
                color(
                    if shown {
                        [0.32, 0.42, 0.42]
                    } else {
                        self.metal
                    },
                    1.,
                ),
            );
            let glass = if shown {
                [0.51, 0.62, 0.60]
            } else {
                [0.34, 0.39, 0.39]
            };
            let (gw, gh) = if shown {
                (0.73, h * 0.66)
            } else {
                (0.33, 0.35)
            };
            face.panel(
                b,
                Vec3::new(0., h * 0.59, -0.331),
                Vec2::new(gw, gh),
                color(glass, 1.),
            );
            block(
                b,
                face,
                [0.30, 1.04, -0.356],
                [0.14, 0.035, 0.079],
                color([0.65, 0.65, 0.60], 1.),
            );
            if shown {
                block(
                    b,
                    face,
                    [0., 0.29, -0.33],
                    [0.79, 0.27, 0.022],
                    color([0.51, 0.53, 0.49], 1.),
                );
            }
        }
        let details = face.outward_detail(b);
        if public {
            let (label, back, ink) = match self.tenant.kind {
                WorksTenantKind::Office => ("OFFICE", [0.37, 0.42, 0.39], [0.93, 0.89, 0.69]),
                WorksTenantKind::Retail => ("SUPPLY", [0.15, 0.27, 0.29], [0.94, 0.83, 0.56]),
                WorksTenantKind::Warehouse => ("DISPATCH", [0.64, 0.37, 0.20], [0.97, 0.88, 0.68]),
                WorksTenantKind::Service => ("REPAIR", [0.6, 0.59, 0.51], [0.20, 0.23, 0.19]),
            };
            lettering::sign(
                details,
                face,
                label,
                h + 0.42,
                back,
                ink,
                if self.tenant.kind == WorksTenantKind::Office {
                    0.39
                } else {
                    0.51
                },
                lod,
            );
            let projection = if shown { 0.65 } else { 0.38 };
            block(
                details,
                face,
                [0., h + 0.03, -0.47 - projection * 0.5],
                [2.03, 0.067, projection],
                frame,
            );
        } else {
            lettering::sign(
                details,
                face,
                "GOODS",
                h + 0.23,
                [0.68, 0.65, 0.52],
                [0.22, 0.24, 0.20],
                0.29,
                lod,
            );
            if lod != Lod::Far {
                block(
                    details,
                    face,
                    [0.67, 1.97, -0.56],
                    [0.15, 0.23, 0.12],
                    color([0.87, 0.83, 0.58], 1.),
                );
                block(
                    details,
                    face,
                    [0.67, 2.10, -0.57],
                    [0.21, 0.055, 0.20],
                    frame,
                );
            }
        }
    }
}

pub(super) fn block(b: &mut Batch, f: &FacadeFace, at: [f32; 3], size: [f32; 3], t: Tint) {
    b.oriented_box(
        f.base + f.rotation * Vec3::from_array(at),
        Vec3::from_array(size),
        f.rotation,
        t,
    );
}
