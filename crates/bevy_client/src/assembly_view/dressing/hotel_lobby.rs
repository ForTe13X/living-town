//! Fitted waiting furniture and service objects on the signed hotel counter.
use super::*;
use inhabited::stock::FittedTop;
use worldgen::{
    PropSlot,
    furnishing::{
        lodging::{HotelReceptionKind, public_waiting, reception},
        seating::{SeatForm, SeatingGroup, SeatingRug},
    },
    regional::HOTEL_CHECK_IN_REGION_GENERATOR_VERSION,
};

const COFFEE_TOP: f32 = 0.44;
const SIDE_TOP: f32 = 0.64;
// The textured hotel floor is 21 mm above the fixture base.
const RUG_TOP: f32 = 0.024;
// hotel::interior raises the counter mesh above Section::base.
const HOTEL_FIXTURE_LIFT: f32 = 0.018;

pub(super) fn desk_dressing_at(world: &Sandbox, plan: &BuildingPlan) -> Option<Point> {
    if world.generation_version() < HOTEL_CHECK_IN_REGION_GENERATOR_VERSION {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    reception(region, plan).map(|desk| desk.counter.point)
}

pub(super) fn table_at(group: &SeatingGroup, point: Point) -> bool {
    group.side_table == Some(point) || group.coffee_table.is_some_and(|s| s.point == point)
}

pub(super) fn replaces(plan: &BuildingPlan, slot: &PropSlot) -> bool {
    public_waiting(plan).is_some_and(|g| match slot.role {
        PropRole::Chair => g.seats.contains(&slot.point),
        PropRole::Table => table_at(g, slot.point),
        _ => false,
    })
}

pub(super) fn stock_trays(plan: &BuildingPlan, trays: &mut Vec<(Point, FittedTop)>) {
    if let Some(g) = public_waiting(plan) {
        for (p, h) in [
            (g.coffee_table.map(|s| s.point), COFFEE_TOP),
            (g.side_table, SIDE_TOP),
        ] {
            if let Some(p) = p {
                trays.push((
                    p,
                    FittedTop::Furniture((
                        Vec3::new(0., h + 0.001, -0.163),
                        Vec2::new(0.54, 0.129),
                    )),
                ));
            }
        }
    }
}

pub(super) struct View<'a> {
    pub world: &'a Sandbox,
    pub plan: &'a BuildingPlan,
    pub floor: &'a FloorPlan,
    pub section: inhabited::Section,
    pub root: Entity,
    pub server: &'a AssetServer,
    pub assets: &'a ViewAssets,
    pub meshes: &'a mut Assets<Mesh>,
    pub items: &'a mut Vec<(Point, Entity)>,
}

impl View<'_> {
    fn at(&self, point: Point) -> Vec3 {
        self.section.base(
            StoreyPosition {
                point,
                level: self.floor.level,
            },
            self.plan.kind,
        )
    }

    fn socket(&mut self, commands: &mut Commands, point: Point, facing: u8) -> Entity {
        let e = commands
            .spawn((
                Transform::from_translation(self.at(point)).with_rotation(turn(facing)),
                Visibility::Hidden,
                ChildOf(self.root),
            ))
            .id();
        self.items.push((point, e));
        e
    }

    pub(super) fn place(&mut self, commands: &mut Commands, group: &SeatingGroup) {
        let [left, right] = group.seats.as_slice() else {
            return;
        };
        let joined = group.form == SeatForm::Sofa;
        let variant = usize::from(joined);
        let detail = if joined {
            "parlor-chenille-sofa"
        } else {
            "parlor-chenille-chair"
        };
        let upholstery = self
            .server
            .load(GltfAssetLabel::Scene(variant).from_asset(format!("kits/models/{detail}.glb")));
        let start = self.socket(commands, *left, group.facing);
        let midpoint = if joined {
            turn(group.facing).inverse() * (self.at(*right) - self.at(*left)) * 0.5
        } else {
            let other = self.socket(commands, *right, group.facing);
            commands.spawn((
                WorldAssetRoot(upholstery.clone()),
                Transform::IDENTITY,
                ChildOf(other),
            ));
            Vec3::ZERO
        };
        commands.spawn((
            WorldAssetRoot(upholstery),
            Transform::from_translation(midpoint),
            ChildOf(start),
        ));

        if let Some(rug) = &group.rug {
            for &p in &rug.cells {
                let floor = self.socket(commands, p, 0);
                let mut textile = Batch::default();
                rug_cell(&mut textile, rug, p);
                self.attach(commands, textile, floor);
            }
        }
        for (point, h) in [
            (group.coffee_table.map(|s| s.point), COFFEE_TOP),
            (group.side_table, SIDE_TOP),
        ] {
            let Some(point) = point else { continue };
            let Some(slot) = self
                .floor
                .props
                .iter()
                .find(|s| s.point == point && s.role == PropRole::Table)
            else {
                continue;
            };
            let facing = slot.facing;
            let root = self.socket(commands, point, facing);
            let mut furniture = Batch::default();
            let side = h == SIDE_TOP;
            table(&mut furniture, h, side);
            if side {
                objects::draw(
                    &mut furniture,
                    Vec3::new(0.02, h, 0.095),
                    Quat::IDENTITY,
                    DressingKind::Earthenware,
                    group.variant,
                );
            } else {
                reading(&mut furniture, h);
            }
            self.attach(commands, furniture, root);
        }
        if let WorldSource::Region(region) = self.world.worldgen()
            && let Some(desk) = reception(region, self.plan)
        {
            let root = self.socket(commands, desk.counter.point, desk.counter.facing);
            let mut desk_objects = Batch::default();
            if self.world.generation_version() >= HOTEL_CHECK_IN_REGION_GENERATOR_VERSION {
                check_in(
                    &mut desk_objects,
                    self.assets.kit.style(Role::Counter),
                    desk.kind,
                );
            } else {
                let (front, height) = match desk.kind {
                    HotelReceptionKind::MixedUse => (0.398, 0.80),
                    HotelReceptionKind::DiningHall => (0.325, 0.68),
                };
                plaque(&mut desk_objects, front, height, 1.);
            }
            self.attach(commands, desk_objects, root);
        }
    }

    fn attach(&mut self, commands: &mut Commands, mut batch: Batch, root: Entity) {
        batch.extract_surfaces().spawn(
            commands,
            self.meshes,
            self.assets,
            root,
            Point::new(0, 0),
            |_, _, _| {},
        );
        batch.spawn(commands, self.meshes, self.assets, root);
    }
}

fn turn(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn step(point: Point, facing: u8) -> Point {
    let (dx, dz) = SIDES[usize::from(facing)];
    Point::new(point.x + dx, point.y + dz)
}

fn table(batch: &mut Batch, h: f32, side: bool) {
    let edge = color([0.34, 0.217, 0.138], 1.0);
    let wood = color([0.49, 0.34, 0.239], 1.0);
    let ferrule = color([0.53, 0.456, 0.315], 1.0);
    let w = if side { 0.71 } else { 0.867 };
    let d = if side { 0.638 } else { 0.585 };
    batch.surface_box(
        Vec3::new(0., h - 0.026, 0.),
        Vec3::new(w, 0.052, d),
        edge,
        Surface::Concrete,
    );
    batch.surface_top(
        Vec3::new(0.0, h + 0.001, 0.),
        Vec2::new(w - 0.016, d - 0.016),
        wood,
        Surface::Oak,
    );
    for x in [-w * 0.409, w * 0.409] {
        for z in [-d * 0.395, d * 0.395] {
            batch.surface_box(
                Vec3::new(x, (h - 0.06) * 0.5, z),
                Vec3::new(0.055, h - 0.06, 0.055),
                edge,
                Surface::Concrete,
            );
            batch.surface_box(
                Vec3::new(x, 0.020, z),
                Vec3::new(0.061, 0.039, 0.061),
                ferrule,
                Surface::Concrete,
            );
        }
    }
    batch.surface_box(
        Vec3::new(0., 0.118, 0.101),
        Vec3::new(w * 0.84, 0.042, 0.045),
        edge,
        Surface::Concrete,
    );
}

fn reading(batch: &mut Batch, y: f32) {
    let paper = color([0.82, 0.789, 0.69], 1.0);
    for (x, h, w, turn, cover) in [
        (-0.16, 0.012, 0.229, -0.09, [0.371, 0.455, 0.437]),
        (-0.151, 0.036, 0.176, 0.115, [0.643, 0.413, 0.258]),
    ] {
        let origin = Vec3::new(x, y + h + 0.001, 0.097);
        let spin = Quat::from_rotation_y(turn);
        batch.surface_oriented_box(
            origin,
            Vec3::new(w, 0.024, 0.151),
            spin,
            color(cover, 1.),
            Surface::Concrete,
        );
        batch.surface_oriented_box(
            origin + spin * Vec3::new(0., 0.0, -0.008),
            Vec3::new(w * 0.95, 0.014, 0.15),
            spin,
            paper,
            Surface::Concrete,
        );
    }
    let green = color([0.332, 0.43, 0.406], 1.0);
    for (height, radius, thick) in [(0.006, 0.098, 0.012), (0.014, 0.079, 0.008)] {
        batch.surface_box(
            Vec3::new(0.144, y + height + 0.001, 0.098),
            Vec3::new(radius * 2.0, thick, radius * 2.0),
            green,
            Surface::Concrete,
        );
    }
}

fn rug_cell(batch: &mut Batch, rug: &SeatingRug, p: Point) {
    let joins = [3, 1, 0, 2].map(|d| rug.cells.contains(&step(p, d)));
    let [left, right, near, far] = joins.map(|joins| if joins { 0.5 } else { 0.456 });
    let dye = color([0.296, 0.382, 0.367], 1.);
    let rim = color([0.56, 0.49, 0.333], 0.92);
    let width = left + right;
    let depth = near + far;
    let x = (right - left) * 0.5;
    let z = (far - near) * 0.5;
    batch.surface_top(
        Vec3::new(x, RUG_TOP, z),
        Vec2::new(width, depth),
        dye,
        Surface::Carpet,
    );
    for (i, (at, size)) in [
        (Vec2::new(-left + 0.043, z), Vec2::new(0.042, depth)),
        (Vec2::new(right - 0.043, z), Vec2::new(0.042, depth)),
        (Vec2::new(x, -near + 0.043), Vec2::new(width, 0.042)),
        (Vec2::new(x, far - 0.043), Vec2::new(width, 0.042)),
    ]
    .into_iter()
    .enumerate()
    {
        if !joins[i] {
            batch.horizontal(Vec3::new(at.x, RUG_TOP + 0.001, at.y), size, rim);
        }
    }
}

fn check_in(batch: &mut Batch, style: &Style, kind: HotelReceptionKind) {
    let ([width, height, depth], front, sign_height, backset) = if style.model.is_none() {
        // The installed design-school desk has a 0.98 × 0.94 top and a 0.68-wide apron.
        let [width, height, depth] = style.size;
        (
            [width * 0.98, height, depth * 0.94],
            depth * 0.295,
            height * 0.52,
            0.,
        )
    } else {
        // Counter stock is absent at these desks. A model-bearing kit falls through to the
        // hotel's own counter mesh, whose showroom equipment sits in the middle of the top.
        match kind {
            HotelReceptionKind::MixedUse => ([1., 1.14, 0.87], 0.398, 0.80, 0.085),
            HotelReceptionKind::DiningHall => ([0.97, 0.91, 0.72], 0.325, 0.68, 0.),
        }
    };
    plaque(
        batch,
        front,
        sign_height + HOTEL_FIXTURE_LIFT,
        (width * 0.60 / 0.742).min(1.),
    );
    let scale = (width / 0.8232).min(depth / 0.4888).min(1.);
    let y = height + HOTEL_FIXTURE_LIFT;
    register(
        batch,
        Vec3::new(-0.145 * scale, y, 0.055 * scale + backset),
        scale,
    );
    bell(
        batch,
        Vec3::new(0.279 * scale, y, -0.126 * scale - backset),
        scale,
    );
    key_tray(
        batch,
        Vec3::new(0.244 * scale, y, 0.105 * scale + backset),
        scale,
    );
}

fn register(batch: &mut Batch, at: Vec3, scale: f32) {
    let leather = color([0.29, 0.17, 0.125], 1.);
    let ivory = color([0.91, 0.855, 0.73], 1.);
    let ruled = color([0.53, 0.60, 0.55], 1.);
    let edge = color([0.68, 0.61, 0.50], 1.);
    let top = |x: f32, z: f32| at + Vec3::new(x, 0.034, z) * scale;
    batch.surface_box(
        at + Vec3::Y * 0.007 * scale,
        Vec3::new(0.314, 0.014, 0.224) * scale,
        leather,
        Surface::Concrete,
    );
    for x in [-0.076, 0.076] {
        batch.surface_box(
            at + Vec3::new(x, 0.024, 0.) * scale,
            Vec3::new(0.142, 0.020, 0.209) * scale,
            ivory,
            Surface::UpperLimewash,
        );
        for z in [-0.067, -0.041, -0.015, 0.011, 0.037] {
            batch.horizontal(
                top(x, z) + Vec3::Y * 0.001,
                Vec2::new(0.122, 0.0026) * scale,
                ruled,
            );
        }
        batch.horizontal(
            top(x - 0.033, -0.013) + Vec3::Y * 0.001,
            Vec2::new(0.0022, 0.115) * scale,
            edge,
        );
    }
    batch.surface_box(
        at + Vec3::Y * 0.015 * scale,
        Vec3::new(0.011, 0.007, 0.217) * scale,
        leather,
        Surface::Concrete,
    );
    work_block::lettering::letters(
        batch,
        &FacadeFace {
            base: top(-0.076, 0.073) + Vec3::Y * 0.001,
            rotation: Quat::from_rotation_x(FRAC_PI_2),
        },
        "SIGN IN",
        Vec3::ZERO,
        0.019 * scale,
        [0.245, 0.36, 0.295],
    );
    batch.surface_oriented_box(
        at + Vec3::new(0.101, 0.040, -0.024) * scale,
        Vec3::new(0.012, 0.012, 0.131) * scale,
        Quat::from_rotation_y(-0.19),
        color([0.21, 0.30, 0.30], 1.),
        Surface::Concrete,
    );
}

fn bell(batch: &mut Batch, at: Vec3, scale: f32) {
    let mut fixture = work_block::office::Fixture {
        mesh: batch,
        at,
        turn: Quat::IDENTITY,
    };
    for (profile, paint) in [
        (
            &[[0., 0.062], [0.012, 0.062], [0.019, 0.054]][..],
            [0.22, 0.16, 0.123],
        ),
        (
            &[
                [0.019, 0.053],
                [0.028, 0.057],
                [0.053, 0.048],
                [0.070, 0.029],
                [0.074, 0.014],
            ][..],
            [0.75, 0.58, 0.32],
        ),
        (
            &[
                [0.073, 0.009],
                [0.093, 0.009],
                [0.0935, 0.016],
                [0.103, 0.016],
            ][..],
            [0.91, 0.73, 0.43],
        ),
    ] {
        let rings: Vec<_> = profile
            .iter()
            .map(|[y, r]| [y * scale, r * scale, r * scale])
            .collect();
        fixture.rings([0.; 3], Quat::IDENTITY, &rings, paint);
    }
}

fn key_tray(batch: &mut Batch, at: Vec3, scale: f32) {
    let frame = color([0.40, 0.245, 0.16], 1.);
    let felt = color([0.275, 0.389, 0.322], 1.);
    let card = color([0.885, 0.82, 0.65], 1.);
    let brass = color([0.74, 0.57, 0.31], 1.);
    let mut piece = |offset, size, tint| {
        batch.surface_box(
            at + Vec3::from_array(offset) * scale,
            Vec3::from_array(size) * scale,
            tint,
            Surface::Concrete,
        )
    };
    piece([0., 0.007, 0.], [0.216, 0.014, 0.148], frame);
    piece([0., 0.013, 0.], [0.194, 0.008, 0.126], felt);
    for z in [-0.067, 0.067] {
        piece([0., 0.020, z], [0.216, 0.025, 0.014], frame);
    }
    for x in [-0.101, 0.101] {
        piece([x, 0.020, 0.], [0.014, 0.025, 0.12], frame);
    }
    piece([-0.041, 0.022, 0.], [0.079, 0.010, 0.105], card);
    piece([-0.041, 0.028, 0.032], [0.063, 0.002, 0.009], felt);
    piece([0.057, 0.021, -0.007], [0.009, 0.008, 0.069], brass);
    piece([0.049, 0.021, -0.035], [0.016, 0.008, 0.015], brass);
    piece([0.057, 0.021, 0.024], [0.039, 0.008, 0.031], brass);
    piece([0.057, 0.026, 0.024], [0.017, 0.003, 0.013], felt);
}

fn plaque(batch: &mut Batch, front: f32, height: f32, scale: f32) {
    let shade = color([0.231, 0.277, 0.269], 1.0);
    let brass = color([0.66, 0.54, 0.34], 1.0);
    batch.surface_box(
        Vec3::new(0.0, height, -front - 0.008 * scale),
        Vec3::new(0.742, 0.123, 0.020) * scale,
        brass,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(0.0, height, -front - 0.020 * scale),
        Vec3::new(0.71, 0.099, 0.009) * scale,
        shade,
        Surface::Concrete,
    );
    let face = FacadeFace {
        base: Vec3::ZERO,
        rotation: Quat::IDENTITY,
    };
    work_block::lettering::letters(
        batch,
        &face,
        "RECEPTION",
        Vec3::new(0., height, -front - 0.025 * scale),
        0.076 * scale,
        [0.965, 0.86, 0.61],
    );
}
