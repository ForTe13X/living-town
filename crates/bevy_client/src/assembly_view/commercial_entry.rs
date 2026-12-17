//! Door leaves and wall heads fitted to supported ground-floor openings.
use super::*;
use std::f32::consts::TAU;
use worldgen::{
    design::DesignSchool,
    regional::{
        CONNECTED_WORKS_REGION_GENERATOR_VERSION, LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
        LIBRARY_PRINT_REGION_GENERATOR_VERSION, POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
    },
};

#[path = "commercial_entry/solid_leaf.rs"]
mod solid_leaf;

const CLEAR_WIDTH: f32 = 0.78;
const SILL: f32 = 0.023;
const LEAF_TOP: f32 = 2.079;
const TRANSOM_BOTTOM: f32 = 2.16;
const TRANSOM_TOP: f32 = 2.43;
const HEAD_TOP: f32 = 2.49;
const HINGE: Vec3 = Vec3::new(-CLEAR_WIDTH / 2., 0., -0.44);
const WALL_FACE: f32 = -0.50;
const LEAF_DEPTH: f32 = 0.060;
const HINGE_PIN_INSET: f32 = LEAF_DEPTH * 0.5;
const LEAF_BOTTOM: f32 = SILL + 0.006;
const LEAF_RIGHT: f32 = CLEAR_WIDTH - 0.004;
const LEAF_LEFT: f32 = 0.004;
pub(super) const SOLID_HEAD: f32 = 2.16;
pub(super) const WORKSHOP_HOOD: f32 = SOLID_HEAD + 0.16;

#[derive(Clone, Copy)]
pub(super) struct PublicEntry {
    school: DesignSchool,
    pub postal: bool,
    fitted_head: bool,
}

pub(super) fn for_world(world: &Sandbox, plan: &BuildingPlan) -> Option<PublicEntry> {
    let postal = plan.kind == BuildingKind::Civic && postal::branch(world, plan.id).is_some();
    if !matches!(world.worldgen(), WorldSource::Region(_))
        || world.generation_version() < LIBRARY_PRINT_REGION_GENERATOR_VERSION
        || !(plan.kind == BuildingKind::Shop || postal)
        || plan.storeys != 1
        || !plan.dwellings.is_empty()
        || plan.storefront.is_some()
        || world.attached_bay_at(plan.id).is_some()
        || tract_trade::compound(world, plan.id).is_some()
        || pottery::shop(world, plan).is_some()
    {
        return None;
    }
    let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
    let door = plan.door;
    if floor.cell(door) != Some(FloorCellKind::Door) {
        return None;
    }
    supported_side(floor, door)?;
    Some(PublicEntry {
        school: design::school(world, plan.id),
        postal,
        fitted_head: world.generation_version() >= POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
    })
}

pub(super) fn supported_side(floor: &FloorPlan, point: Point) -> Option<usize> {
    let cells = SIDES.map(|(x, z)| floor.cell(Point::new(point.x + x, point.y + z)));
    let side = cells.iter().position(Option::is_none)?;
    (cells[(side + 1) % 4] == Some(FloorCellKind::Wall)
        && cells[(side + 3) % 4] == Some(FloorCellKind::Wall)
        && matches!(cells[(side + 2) % 4], Some(FloorCellKind::Room(_))))
    .then_some(side)
}

pub(super) fn fits_solid_height(kind: BuildingKind, storeys: u8, version: u32) -> bool {
    match kind {
        BuildingKind::Workshop if version >= CONNECTED_WORKS_REGION_GENERATOR_VERSION => true,
        _ if storeys == 1 => version >= POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
        BuildingKind::House => version >= LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
        _ => false,
    }
}

pub(super) fn apartment_side(world: &Sandbox, plan: &BuildingPlan) -> Option<usize> {
    if !fitted_apartment_facade(world, plan)
        || plan
            .storefront
            .as_ref()
            .is_some_and(|store| store.entrance == plan.door)
        || world.attached_bay_at(plan.id).is_some()
        || tract_trade::compound(world, plan.id).is_some()
        || highstreet_facade::at(world, plan.id).is_some()
    {
        return None;
    }
    let grade = plan.resolved_storeys.as_ref()?.floor(0)?;
    (grade.cell(plan.door) == Some(FloorCellKind::Door))
        .then(|| supported_side(grade, plan.door))
        .flatten()
}

pub(super) fn draw_apartment(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    facade: &RegionalFacade,
    school: DesignSchool,
    lod: Lod,
) {
    let fixed = Joinery::from_entry(entry);
    let face = FacadeFace {
        base: entry.base,
        rotation: fixed.frame,
    };
    let portal = Portal::residential(school);
    let street = entry.facing == facade.street_face;
    let wall = facade.tower.as_ref().map_or_else(
        || color(facade.skin, if street { 1.04 } else { 0.96 }),
        |tower| tower.fitted_podium(street),
    );
    if school == DesignSchool::ArtsAndCrafts
        && facade.storey_height > SegmentalHead::TOP
        && matches!(facade.finish, Surface::Brick | Surface::StripBrick)
    {
        portal.frame_base(mesh, fixed, SegmentalHead::SPRING, true);
        portal.casing_stop(mesh, fixed, SegmentalHead::SPRING);
        SegmentalHead::draw(mesh, fixed, &face, facade, &portal, wall);
    } else {
        const GLAZING_TOP: f32 = 2.341;
        const LINTEL_TOP: f32 = 2.435;
        face.wall_finish(mesh, LINTEL_TOP, facade.storey_height, wall, facade.finish);
        portal.frame(mesh, fixed, GLAZING_TOP, LINTEL_TOP);
        portal.casing_stop(mesh, fixed, LINTEL_TOP);
        if school != DesignSchool::ArtsAndCrafts {
            portal.transom_mullion(mesh, fixed, GLAZING_TOP);
        }
        portal.apartment_lintel(mesh, fixed, LINTEL_TOP);
    }
    portal.leaf(mesh, fixed, entry.open, lod, true);
}

pub(super) fn apartment_slice(mesh: &mut Batch, entry: &Entry<'_>, school: DesignSchool) {
    let portal = Portal::residential(school);
    portal.section(mesh, entry, portal.rail, HINGE_PIN_INSET);
}

pub(super) fn apartment_below_cutaway(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    facade: &RegionalFacade,
    school: DesignSchool,
) {
    draw_apartment(mesh, entry, facade, school, Lod::Mid);
    if entry.open {
        // The lower floor is an opaque support shell with no active room behind this leaf.
        Joinery::from_entry(entry).block(
            mesh,
            [0., (LEAF_TOP + SILL) * 0.5, 0.32],
            [CLEAR_WIDTH, LEAF_TOP - SILL, 0.025],
            color([0.20, 0.22, 0.23], 0.72),
        );
    }
}

pub(super) fn draw_solid(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    facade: &RegionalFacade,
    school: DesignSchool,
    kind: BuildingKind,
    lod: Lod,
) {
    let fixed = Joinery::from_entry(entry);
    let face = FacadeFace {
        base: entry.base,
        rotation: fixed.frame,
    };
    let service = kind == BuildingKind::Workshop;
    let portal = Portal::solid(school, service);
    face.wall_finish(
        mesh,
        SOLID_HEAD,
        facade.storey_height,
        color(
            facade.skin,
            if entry.facing == facade.street_face {
                1.04
            } else {
                0.96
            },
        ),
        facade.finish,
    );
    portal.frame_base(mesh, fixed, SOLID_HEAD, false);
    portal.casing_stop(mesh, fixed, SOLID_HEAD);
    portal.lintel(mesh, fixed, SOLID_HEAD, false);

    let leaf = fixed.swing(entry.open, HINGE_PIN_INSET);
    if service {
        portal.service_leaf(mesh, leaf, lod);
    } else {
        solid_leaf::draw(mesh, leaf, &portal, solid_skin(entry), lod);
    }
}

pub(super) fn solid_slice(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    school: DesignSchool,
    kind: BuildingKind,
) {
    let service = kind == BuildingKind::Workshop;
    let portal = Portal::solid(school, service);
    let skin = if service {
        portal.service_skin()
    } else {
        solid_leaf::finish(solid_skin(entry), school)
    };
    portal.section(mesh, entry, skin, HINGE_PIN_INSET);
}

fn solid_skin(entry: &Entry<'_>) -> Tint {
    mix_color(entry.door.color, [0.39, 0.285, 0.20], 0.76)
}

pub(super) fn draw(
    finish: PublicEntry,
    mesh: &mut Batch,
    entry: &Entry<'_>,
    facade: &RegionalFacade,
    lod: Lod,
) {
    let frame = Quat::from_rotation_y(-FRAC_PI_2 * entry.facing as f32);
    let fixed = Joinery {
        origin: entry.base,
        frame,
    };
    let face = FacadeFace {
        base: entry.base,
        rotation: frame,
    };
    let retail = facade.retail.is_some();
    let glass_top = if retail { 2.30 } else { TRANSOM_TOP };
    let head_top = if retail { 2.35 } else { HEAD_TOP };
    let portal = if finish.fitted_head {
        Portal::fitted(finish.school)
    } else {
        Portal::new(finish.school)
    };
    let wall = color(facade.skin, 1.04);
    if finish.fitted_head
        && !retail
        && finish.school == DesignSchool::ArtsAndCrafts
        && facade.storey_height > SegmentalHead::TOP
        && matches!(facade.finish, Surface::Brick | Surface::StripBrick)
    {
        portal.frame_base(mesh, fixed, SegmentalHead::SPRING, true);
        portal.casing_stop(mesh, fixed, SegmentalHead::SPRING);
        SegmentalHead::draw(mesh, fixed, &face, facade, &portal, wall);
    } else {
        face.wall_finish(mesh, head_top, facade.storey_height, wall, facade.finish);
        portal.frame(mesh, fixed, glass_top, head_top);
        if finish.fitted_head {
            portal.casing_stop(mesh, fixed, head_top);
            portal.lintel(mesh, fixed, head_top, false);
            if finish.school != DesignSchool::ArtsAndCrafts {
                portal.transom_mullion(mesh, fixed, glass_top);
            }
        }
    }
    if !finish.fitted_head && !retail {
        portal.shelter(mesh, fixed, finish.postal, lod);
    }
    portal.leaf(mesh, fixed, entry.open, lod, finish.fitted_head);
}

pub(super) fn draw_slice(finish: PublicEntry, mesh: &mut Batch, entry: &Entry<'_>, lod: Lod) {
    if finish.fitted_head {
        let portal = Portal::fitted(finish.school);
        portal.section(mesh, entry, portal.base_panel, HINGE_PIN_INSET);
    } else {
        entry.draw_with_skin(mesh, 0.25, lod, Portal::new(finish.school).rail);
    }
}

pub(super) fn collection_slice(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    school: DesignSchool,
    _lod: Lod,
) {
    let portal = Portal::new(school);
    portal.section(mesh, entry, portal.service_skin(), 0.);
}

pub(super) fn draw_collection_door(
    mesh: &mut Batch,
    entry: &Entry<'_>,
    facade: &RegionalFacade,
    school: DesignSchool,
    lod: Lod,
) -> Option<ImportedFixture> {
    let frame = Quat::from_rotation_y(-FRAC_PI_2 * entry.facing as f32);
    let fixed = Joinery {
        origin: entry.base,
        frame,
    };
    let face = FacadeFace {
        base: entry.base,
        rotation: frame,
    };
    let finish = Portal::new(school);
    let head = SOLID_HEAD;
    face.wall_finish(
        mesh,
        head,
        facade.storey_height,
        color(facade.skin, 1.02),
        facade.finish,
    );

    for x in [-0.445, 0.445] {
        fixed.block(
            mesh,
            [x, head / 2., -0.417],
            [0.11, head, 0.18],
            finish.trim,
        );
        fixed.block(
            mesh,
            [x, head / 2., -0.507],
            [0.042, head, 0.027],
            finish.rail,
        );
    }
    fixed.block(mesh, [0., 2.112, -0.425], [0.78, 0.096, 0.158], finish.trim);
    threshold(mesh, fixed, SILL);
    finish.lintel(mesh, fixed, head, true);

    // A folded sheet and a drip edge carry water away from the staff landing.
    let edge = |x, y, z| fixed.at(x, y, z);
    for (above, tint) in [(0.026, finish.hood), (0., finish.trim)] {
        let mut corners = [
            edge(-0.56, 2.205 + above, -0.85),
            edge(-0.56, 2.31 + above, -0.495),
            edge(0.56, 2.31 + above, -0.495),
            edge(0.56, 2.205 + above, -0.85),
        ];
        if above == 0. {
            corners.reverse();
        }
        mesh.face(corners, tint);
    }
    fixed.block(mesh, [0., 2.21, -0.851], [1.12, 0.035, 0.018], finish.trim);
    fixed.block(mesh, [0., 2.316, -0.508], [1.12, 0.048, 0.030], finish.hood);
    if lod != Lod::Far {
        for x in [-0.48, 0.48] {
            fixed.block(mesh, [x, 2.158, -0.514], [0.043, 0.17, 0.026], finish.trim);
            fixed.brace(mesh, x, [2.105, -0.52], [2.212, -0.83], finish.trim);
        }
    }

    let leaf = Joinery {
        origin: fixed.origin + fixed.frame * HINGE,
        frame: fixed.frame * Quat::from_rotation_y(if entry.open { -FRAC_PI_2 } else { 0. }),
    };
    leaf.block(
        mesh,
        [0.39, 1.052, 0.],
        [0.772, 2.052, 0.059],
        finish.service_skin(),
    );
    if lod == Lod::Far {
        return None;
    }
    let metal = color([0.51, 0.54, 0.51], 1.);
    for side in [-1., 1.] {
        leaf.block(
            mesh,
            [0.39, 0.147, side * 0.033],
            [0.70, 0.19, 0.009],
            metal,
        );
        leaf.block(
            mesh,
            [0.676, 1.017, side * 0.040],
            [0.052, 0.127, 0.022],
            finish.trim,
        );
        leaf.block(
            mesh,
            [0.632, 1.043, side * 0.063],
            [0.117, 0.020, 0.026],
            metal,
        );
    }
    for y in [0.28, 1.04, 1.85] {
        leaf.block(mesh, [0.011, y, 0.029], [0.028, 0.074, 0.029], metal);
    }
    Some(ImportedFixture {
        path: "kits/models/postal191-staff-delivery.glb",
        pose: Transform::from_translation(leaf.at(0.39, 1.565, -0.032)).with_rotation(leaf.frame),
    })
}

#[derive(Clone, Copy)]
struct Joinery {
    origin: Vec3,
    frame: Quat,
}

impl Joinery {
    fn from_entry(entry: &Entry<'_>) -> Self {
        Self {
            origin: entry.base,
            frame: Quat::from_rotation_y(-FRAC_PI_2 * entry.facing as f32),
        }
    }

    fn swing(self, open: bool, pin_inset: f32) -> Self {
        let angle = Quat::from_rotation_y(if open { -FRAC_PI_2 } else { 0. });
        let pin = Vec3::Z * pin_inset;
        Self {
            origin: self.origin + self.frame * (HINGE + pin - angle * pin),
            frame: self.frame * angle,
        }
    }

    fn at(self, x: f32, y: f32, z: f32) -> Vec3 {
        self.origin + self.frame * Vec3::new(x, y, z)
    }

    fn block(self, mesh: &mut Batch, position: [f32; 3], size: [f32; 3], tint: Tint) {
        mesh.surface_oriented_box(
            self.origin + self.frame * Vec3::from_array(position),
            Vec3::from_array(size),
            self.frame,
            tint,
            Surface::Concrete,
        );
    }

    fn glazing(self, mesh: &mut Batch, left: f32, right: f32, bottom: f32, top: f32, z: f32) {
        self.pane(mesh, [right, left], bottom, [top, top], z);
    }

    fn fitted_light(
        self,
        mesh: &mut Batch,
        [left, right]: [f32; 2],
        [bottom, top]: [f32; 2],
        tint: Tint,
    ) {
        let corners = |inset, z| {
            [
                self.at(right - inset, bottom + inset, z),
                self.at(left + inset, bottom + inset, z),
                self.at(left + inset, top - inset, z),
                self.at(right - inset, top - inset, z),
            ]
        };
        const BEAD: f32 = 0.014;
        for sign in [-1., 1.] {
            let mut outside = corners(0., sign * LEAF_DEPTH * 0.5);
            let mut inside = corners(BEAD, sign * 0.012);
            if sign > 0. {
                outside.reverse();
                inside.reverse();
            }
            for i in 0..4 {
                let next = (i + 1) % 4;
                mesh.face([outside[i], outside[next], inside[next], inside[i]], tint);
            }
        }
        self.glazing(
            mesh,
            left + BEAD,
            right - BEAD,
            bottom + BEAD,
            top - BEAD,
            0.,
        );
    }

    fn pane(self, mesh: &mut Batch, [right, left]: [f32; 2], bottom: f32, top: [f32; 2], z: f32) {
        self.tinted_pane(
            mesh,
            [right, left],
            bottom,
            top,
            z,
            color([0.43, 0.54, 0.55], 0.88),
        );
    }

    fn tinted_pane(
        self,
        mesh: &mut Batch,
        [right, left]: [f32; 2],
        bottom: f32,
        top: [f32; 2],
        z: f32,
        tint: Tint,
    ) {
        let pane = [
            self.at(right, bottom, z),
            self.at(left, bottom, z),
            self.at(left, top[0], z),
            self.at(right, top[1], z),
        ];
        mesh.surface_face(pane, tint, Surface::Glass);
        let mut reverse = pane;
        reverse.reverse();
        mesh.surface_face(reverse, tint, Surface::Glass);
    }

    fn plank(self, mesh: &mut Batch, start: [f32; 2], end: [f32; 2], tint: Tint) {
        let a = Vec2::from_array(start);
        let b = Vec2::from_array(end);
        let center = (a + b) * 0.5;
        let size = b - a;
        self.block(
            mesh,
            [center.x, center.y, 0.],
            [size.x, size.y, LEAF_DEPTH],
            tint,
        );
    }

    fn timber_plank(
        self,
        mesh: &mut Batch,
        [left, bottom]: [f32; 2],
        [right, top]: [f32; 2],
        tint: Tint,
        horizontal: bool,
    ) {
        let face = |z| {
            [
                self.at(right, bottom, z),
                self.at(left, bottom, z),
                self.at(left, top, z),
                self.at(right, top, z),
            ]
        };
        let front = face(-LEAF_DEPTH * 0.5);
        let back = face(LEAF_DEPTH * 0.5);
        let mut inside = back;
        inside.reverse();
        self.timber_face(mesh, front, tint, horizontal);
        self.timber_face(mesh, inside, tint, horizontal);
        for (i, a) in front.into_iter().enumerate() {
            let next = (i + 1) % 4;
            mesh.face([front[next], a, back[i], back[next]], tint);
        }
    }

    fn timber_face(self, mesh: &mut Batch, face: [Vec3; 4], tint: Tint, horizontal: bool) {
        let (u, v) = if horizontal {
            (Vec3::Y, Vec3::X)
        } else {
            (Vec3::X, Vec3::NEG_Y)
        };
        mesh.projected_surface_face(
            face,
            tint,
            Surface::DoorTimber,
            surfaces::SurfaceProjection {
                origin: self.origin,
                u: self.frame * u,
                v: self.frame * v,
            },
        );
    }

    fn stiles(self, mesh: &mut Batch, width: f32, top: f32, tint: Tint) -> [f32; 2] {
        let left = LEAF_LEFT + width;
        let right = LEAF_RIGHT - width;
        self.timber_plank(mesh, [LEAF_LEFT, LEAF_BOTTOM], [left, top], tint, false);
        self.timber_plank(mesh, [right, LEAF_BOTTOM], [LEAF_RIGHT, top], tint, false);
        [left, right]
    }

    fn recessed_panel(
        self,
        mesh: &mut Batch,
        [[left, bottom], [right, top]]: [[f32; 2]; 2],
        [frame, panel]: [Tint; 2],
    ) {
        let outline = |inset, z| {
            [
                self.at(right - inset, bottom + inset, z),
                self.at(left + inset, bottom + inset, z),
                self.at(left + inset, top - inset, z),
                self.at(right - inset, top - inset, z),
            ]
        };
        for sign in [-1., 1.] {
            let mut outer = outline(0., sign * LEAF_DEPTH * 0.5);
            let mut bead = outline(0.012, sign * (LEAF_DEPTH * 0.5 - 0.003));
            let mut inner = outline(0.034, sign * (LEAF_DEPTH * 0.5 - 0.019));
            if sign > 0. {
                outer.reverse();
                bead.reverse();
                inner.reverse();
            }
            self.timber_face(mesh, inner, panel, false);
            for i in 0..4 {
                let next = (i + 1) % 4;
                mesh.face(
                    [outer[i], outer[next], bead[next], bead[i]],
                    shade(frame, 1.09),
                );
                mesh.face(
                    [bead[i], bead[next], inner[next], inner[i]],
                    shade(frame, 0.71),
                );
            }
        }
    }

    fn brace(self, mesh: &mut Batch, x: f32, bottom: [f32; 2], top: [f32; 2], tint: Tint) {
        let from = Vec3::new(x, bottom[0], bottom[1]);
        let to = Vec3::new(x, top[0], top[1]);
        let axis = to - from;
        mesh.surface_oriented_box(
            self.origin + self.frame * (from + to) * 0.5,
            Vec3::new(0.036, axis.length(), 0.029),
            self.frame * Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            tint,
            Surface::Concrete,
        );
    }

    fn tube(self, mesh: &mut Batch, from: Vec3, to: Vec3, radius: f32, tint: Tint) {
        const SIDES: usize = 8;
        let align = Quat::from_rotation_arc(Vec3::Y, (to - from).normalize());
        let ring: [Vec3; SIDES] = std::array::from_fn(|i| {
            let (sin, cos) = (TAU * i as f32 / SIDES as f32).sin_cos();
            align * Vec3::new(cos * radius, 0., sin * radius)
        });
        let at = |p| self.origin + self.frame * p;
        for i in 0..SIDES {
            let a = ring[i];
            let b = ring[(i + 1) % SIDES];
            mesh.face([at(from + a), at(to + a), at(to + b), at(from + b)], tint);
        }
        for i in 1..SIDES - 1 {
            let end = at(to + ring[i]);
            mesh.face([at(to + ring[0]), at(to + ring[i + 1]), end, end], tint);
        }
    }
}

fn threshold(mesh: &mut Batch, fixed: Joinery, height: f32) {
    fixed.block(
        mesh,
        [0., height * 0.5, -0.397],
        [CLEAR_WIDTH, height, 0.238],
        color([0.51, 0.49, 0.43], 1.),
    );
}

fn shade([r, g, b, alpha]: Tint, amount: f32) -> Tint {
    [r * amount, g * amount, b * amount, alpha]
}

struct SegmentalHead;

impl SegmentalHead {
    const SPRING: f32 = 2.238;
    const RISE: f32 = 0.148;
    const CASING: f32 = 0.030;
    const BAND: f32 = 0.124;
    const TOP: f32 = Self::SPRING + Self::RISE + Self::BAND + 0.012;
    const HALF: f32 = CLEAR_WIDTH * 0.5;
    const RADIUS: f32 = (Self::HALF * Self::HALF + Self::RISE * Self::RISE) / (2. * Self::RISE);
    const CENTER: f32 = Self::SPRING + Self::RISE - Self::RADIUS;
    const BLOCKS: usize = 7;
    const STEPS: usize = 4;
    const JOINT: f32 = 0.005;
    const BRICK_FACE: f32 = -0.534;
    const MORTAR_FACE: f32 = -0.509;
    const LINER_FACE: f32 = -0.477;
    const GLAZING: f32 = -0.389;

    fn point(fraction: f32, offset: f32) -> Vec2 {
        let spring = (Self::HALF / Self::RADIUS).asin();
        let (sin, cos) = (spring * (2. * fraction - 1.)).sin_cos();
        Vec2::new(0., Self::CENTER) + Vec2::new(sin, cos) * (Self::RADIUS + offset)
    }

    fn draw(
        mesh: &mut Batch,
        fixed: Joinery,
        face: &FacadeFace,
        facade: &RegionalFacade,
        portal: &Portal,
        wall: Tint,
    ) {
        face.wall_finish(mesh, Self::TOP, facade.storey_height, wall, facade.finish);
        let at = |v: Vec2, z| fixed.at(v.x, v.y, z);
        let band = |inner: [Vec2; 2], outer: [Vec2; 2], z| {
            [
                at(inner[1], z),
                at(inner[0], z),
                at(outer[0], z),
                at(outer[1], z),
            ]
        };
        let return_face = |[left, right]: [Vec2; 2], front, back| {
            [
                at(left, front),
                at(right, front),
                at(right, back),
                at(left, back),
            ]
        };
        for (t, sign) in [(0., -1.), (1., 1.)] {
            let edge = Vec2::new(sign * 0.5, 0.);
            let jamb = Vec2::new(sign * Self::HALF, 0.);
            let sides = if sign < 0. {
                [edge, jamb]
            } else {
                [jamb, edge]
            };
            mesh.surface_face(
                band(sides, sides.map(|v| Vec2::new(v.x, Self::TOP)), WALL_FACE),
                wall,
                facade.finish,
            );
            let inner = Self::point(t, 0.);
            let outer = Self::point(t, Self::BAND);
            let bottom = Self::SPRING - 0.122;
            let mut bearing = [
                Vec2::new(outer.x, bottom),
                Vec2::new(inner.x, bottom),
                inner,
                outer,
            ];
            if sign < 0. {
                bearing.reverse();
            }
            let stone = color([0.61, 0.55, 0.45], 1.);
            mesh.surface_face(
                bearing.map(|p| at(p, Self::BRICK_FACE)),
                stone,
                Surface::TowerDressedStone,
            );
            for i in 0..4 {
                let a = bearing[i];
                let b = bearing[(i + 1) % 4];
                mesh.face(
                    [
                        at(b, Self::BRICK_FACE),
                        at(a, Self::BRICK_FACE),
                        at(a, Self::LINER_FACE),
                        at(b, Self::LINER_FACE),
                    ],
                    shade(stone, 0.83),
                );
            }
        }

        let fired = color([0.60, 0.36, 0.245], 1.);
        let clay = std::array::from_fn(|i| wall[i] * 0.45 + fired[i] * 0.55);
        let mortar = color([0.435, 0.37, 0.30], 1.);
        let dark_glass = color([0.39, 0.46, 0.45], 0.84);
        let segments = Self::BLOCKS * Self::STEPS;
        for (piece, tone) in [0.96, 1.02, 0.93, 1.05, 0.98, 1.01, 0.96]
            .into_iter()
            .enumerate()
        {
            let brick = shade(clay, tone);
            for step in 0..Self::STEPS {
                let i = piece * Self::STEPS + step;
                let span = [i, i + 1].map(|n| n as f32 / segments as f32);
                let aperture = span.map(|t| Self::point(t, 0.));
                let liner = span.map(|t| Self::point(t, Self::CASING));
                let soffit = span.map(|t| Self::point(t, Self::CASING + 0.004));
                let crown = span.map(|t| Self::point(t, Self::BAND));
                mesh.surface_face(
                    band(
                        aperture,
                        aperture.map(|v| Vec2::new(v.x, Self::TOP)),
                        WALL_FACE,
                    ),
                    wall,
                    facade.finish,
                );
                mesh.face(band(liner, crown, Self::MORTAR_FACE), mortar);
                mesh.face(
                    return_face(soffit, Self::BRICK_FACE, Self::LINER_FACE),
                    shade(brick, 0.78),
                );
                let mut joint = span;
                if step == 0 && piece != 0 {
                    joint[0] += Self::JOINT;
                }
                if step == Self::STEPS - 1 && piece + 1 != Self::BLOCKS {
                    joint[1] -= Self::JOINT;
                }
                let inner = joint.map(|t| Self::point(t, Self::CASING));
                let outer = joint.map(|t| Self::point(t, Self::BAND));
                let bevel_inner = joint.map(|t| Self::point(t, Self::CASING + 0.004));
                let bevel_outer = joint.map(|t| Self::point(t, Self::BAND - 0.005));
                mesh.surface_face(
                    band(bevel_inner, bevel_outer, Self::BRICK_FACE),
                    brick,
                    Surface::Concrete,
                );
                let profile = |[left, right]: [Vec2; 2], [back_left, back_right]: [Vec2; 2]| {
                    [
                        at(back_left, Self::MORTAR_FACE),
                        at(back_right, Self::MORTAR_FACE),
                        at(right, Self::BRICK_FACE),
                        at(left, Self::BRICK_FACE),
                    ]
                };
                mesh.face(profile(bevel_outer, outer), shade(brick, 1.09));
                mesh.face(
                    profile([bevel_inner[1], bevel_inner[0]], [inner[1], inner[0]]),
                    shade(brick, 0.78),
                );
                if step == 0 {
                    mesh.face(
                        profile([bevel_inner[0], bevel_outer[0]], [inner[0], outer[0]]),
                        shade(brick, 0.88),
                    );
                }
                if step + 1 == Self::STEPS {
                    mesh.face(
                        profile([bevel_outer[1], bevel_inner[1]], [outer[1], inner[1]]),
                        shade(brick, 0.88),
                    );
                }

                mesh.face(band(aperture, soffit, Self::LINER_FACE), portal.rail);
                mesh.face(
                    return_face(aperture, Self::LINER_FACE, Self::GLAZING),
                    portal.trim,
                );
                fixed.tinted_pane(
                    mesh,
                    [aperture[1].x, aperture[0].x],
                    TRANSOM_BOTTOM,
                    [aperture[0].y, aperture[1].y],
                    Self::GLAZING,
                    dark_glass,
                );
            }
        }
        let crown = Self::point(0.5, 0.).y;
        fixed.block(
            mesh,
            [0., (crown + TRANSOM_BOTTOM) * 0.5, Self::GLAZING - 0.008],
            [0.028, crown - TRANSOM_BOTTOM, 0.032],
            portal.rail,
        );
    }
}
struct Portal {
    school: DesignSchool,
    trim: Tint,
    rail: Tint,
    base_panel: Tint,
    hood: Tint,
    hardware: Tint,
}

impl Portal {
    fn new(school: DesignSchool) -> Self {
        let [trim, rail, base_panel, hood, hardware] = match school {
            DesignSchool::ArtsAndCrafts => [
                [0.29, 0.22, 0.17],
                [0.38, 0.28, 0.20],
                [0.31, 0.21, 0.15],
                [0.29, 0.36, 0.32],
                [0.73, 0.59, 0.35],
            ],
            DesignSchool::ArtDeco => [
                [0.20, 0.29, 0.28],
                [0.19, 0.29, 0.27],
                [0.23, 0.36, 0.32],
                [0.27, 0.34, 0.32],
                [0.76, 0.64, 0.39],
            ],
            DesignSchool::Bauhaus => [
                [0.26, 0.32, 0.35],
                [0.24, 0.33, 0.37],
                [0.33, 0.41, 0.42],
                [0.63, 0.65, 0.62],
                [0.69, 0.73, 0.73],
            ],
        }
        .map(|rgb| color(rgb, 1.0));
        Self {
            school,
            trim,
            rail,
            base_panel,
            hood,
            hardware,
        }
    }

    fn fitted(school: DesignSchool) -> Self {
        let mut portal = Self::new(school);
        let [trim, rail, panel] = match school {
            DesignSchool::ArtsAndCrafts => {
                [[0.18, 0.26, 0.227], [0.33, 0.44, 0.36], [0.39, 0.49, 0.40]]
            }
            DesignSchool::ArtDeco => [[0.14, 0.22, 0.22], [0.28, 0.42, 0.40], [0.38, 0.48, 0.44]],
            DesignSchool::Bauhaus => [[0.18, 0.23, 0.26], [0.32, 0.39, 0.42], [0.40, 0.47, 0.50]],
        };
        portal.trim = color(trim, 1.);
        portal.rail = color(rail, 1.);
        portal.base_panel = color(panel, 1.);
        portal
    }

    fn residential(school: DesignSchool) -> Self {
        let mut portal = Self::fitted(school);
        let [trim, rail, panel] = match school {
            DesignSchool::ArtsAndCrafts => [
                [0.24, 0.17, 0.12],
                [0.39, 0.275, 0.185],
                [0.43, 0.315, 0.22],
            ],
            DesignSchool::ArtDeco => [[0.21, 0.22, 0.21], [0.32, 0.32, 0.29], [0.40, 0.39, 0.34]],
            DesignSchool::Bauhaus => [[0.25, 0.30, 0.33], [0.40, 0.46, 0.48], [0.47, 0.51, 0.52]],
        };
        portal.trim = color(trim, 1.);
        portal.rail = color(rail, 1.);
        portal.base_panel = color(panel, 1.);
        portal
    }

    fn solid(school: DesignSchool, service: bool) -> Self {
        let mut portal = Self::residential(school);
        if service {
            portal.trim = color([0.24, 0.28, 0.27], 1.);
            portal.rail = color([0.38, 0.43, 0.40], 1.);
            portal.hardware = color([0.68, 0.69, 0.65], 1.);
        }
        portal
    }

    fn frame(&self, mesh: &mut Batch, fixed: Joinery, glass_top: f32, head_top: f32) {
        self.frame_base(mesh, fixed, head_top, false);
        fixed.block(
            mesh,
            [0., (head_top + glass_top) * 0.5, -0.432],
            [CLEAR_WIDTH, head_top - glass_top, 0.137],
            self.trim,
        );
        fixed.glazing(mesh, -0.39, 0.39, TRANSOM_BOTTOM, glass_top, -0.421);
        if self.school == DesignSchool::ArtsAndCrafts {
            self.transom_mullion(mesh, fixed, glass_top);
        }
    }

    fn transom_mullion(&self, mesh: &mut Batch, fixed: Joinery, glass_top: f32) {
        fixed.block(
            mesh,
            [0., (TRANSOM_BOTTOM + glass_top) * 0.5, -0.423],
            [0.031, glass_top - TRANSOM_BOTTOM, 0.041],
            self.rail,
        );
    }

    fn casing_stop(&self, mesh: &mut Batch, fixed: Joinery, head: f32) {
        for x in [-0.406, 0.406] {
            fixed.block(
                mesh,
                [x, (head + SILL) * 0.5, -0.489],
                [0.023, head - SILL, 0.047],
                shade(self.rail, 1.20),
            );
        }
        fixed.block(
            mesh,
            [0., (TRANSOM_BOTTOM + LEAF_TOP) * 0.5, -0.501],
            [CLEAR_WIDTH, 0.034, 0.034],
            shade(self.rail, 1.20),
        );
    }

    fn frame_base(&self, mesh: &mut Batch, fixed: Joinery, head: f32, arched: bool) {
        let setback = if arched { 0.020 } else { 0. };
        for x in [-0.445, 0.445] {
            fixed.block(
                mesh,
                [x, head / 2., -0.405 + setback],
                [0.11, head, 0.19],
                self.trim,
            );
            fixed.block(
                mesh,
                [x, head / 2., -0.505 + setback],
                [0.046, head, 0.034],
                self.rail,
            );
        }
        fixed.block(
            mesh,
            [0., (TRANSOM_BOTTOM + LEAF_TOP) * 0.5, -0.431],
            [CLEAR_WIDTH, TRANSOM_BOTTOM - LEAF_TOP, 0.138],
            self.rail,
        );
        threshold(mesh, fixed, SILL);
    }

    fn lintel(&self, mesh: &mut Batch, fixed: Joinery, top: f32, service: bool) {
        let tint = if service {
            color([0.52, 0.51, 0.46], 1.)
        } else {
            self.rail
        };
        fixed.block(mesh, [0., top - 0.019, -0.505], [1., 0.038, 0.045], tint);
    }

    fn apartment_lintel(&self, mesh: &mut Batch, fixed: Joinery, top: f32) {
        let stone = color([0.65, 0.61, 0.54], 1.);
        mesh.surface_face(
            [
                fixed.at(0.5, top - 0.097, -0.521),
                fixed.at(-0.5, top - 0.097, -0.521),
                fixed.at(-0.5, top + 0.012, -0.521),
                fixed.at(0.5, top + 0.012, -0.521),
            ],
            stone,
            Surface::TowerDressedStone,
        );
        match self.school {
            DesignSchool::ArtDeco => {
                for (w, y, z) in [(1., top - 0.021, -0.526), (0.86, top + 0.010, -0.533)] {
                    fixed.block(mesh, [0., y, z], [w, 0.031, 0.043], shade(stone, 0.90));
                }
            }
            _ => fixed.block(
                mesh,
                [0., top + 0.012, -0.535],
                [1., 0.028, 0.068],
                self.trim,
            ),
        }
    }

    fn lever(&self, mesh: &mut Batch, leaf: Joinery) {
        const LATCH: f32 = 0.681;
        const LOCK: f32 = 1.014;
        let brass = shade(self.hardware, 0.80);
        for sign in [-1., 1.] {
            let neck = Vec3::new(LATCH, LOCK, sign * 0.067);
            let tip = neck + Vec3::new(-0.090, -0.010, 0.);
            leaf.tube(
                mesh,
                Vec3::new(LATCH, LOCK, sign * 0.027),
                Vec3::new(LATCH, LOCK, sign * 0.038),
                0.025,
                shade(brass, 0.76),
            );
            leaf.tube(
                mesh,
                Vec3::new(LATCH, LOCK, sign * 0.034),
                neck,
                0.012,
                brass,
            );
            leaf.tube(mesh, neck, tip, 0.010, brass);
            leaf.block(
                mesh,
                [LATCH, LOCK - 0.070, sign * 0.032],
                [0.026, 0.036, 0.008],
                shade(brass, 0.72),
            );
        }
        self.hinges(mesh, leaf);
    }

    fn hinges(&self, mesh: &mut Batch, leaf: Joinery) {
        for y in [0.29, 1.06, 1.84] {
            leaf.tube(
                mesh,
                Vec3::new(0.010, y - 0.031, 0.028),
                Vec3::new(0.010, y + 0.031, 0.028),
                0.009,
                shade(self.hardware, 0.70),
            );
        }
    }

    fn service_skin(&self) -> Tint {
        let mid = color([0.30, 0.35, 0.32], 1.);
        std::array::from_fn(|i| self.rail[i] * 0.43 + mid[i] * 0.57)
    }

    fn service_leaf(&self, mesh: &mut Batch, leaf: Joinery, lod: Lod) {
        leaf.plank(
            mesh,
            [LEAF_LEFT, LEAF_BOTTOM],
            [LEAF_RIGHT, LEAF_TOP - 0.006],
            self.service_skin(),
        );
        for sign in [-1., 1.] {
            leaf.block(
                mesh,
                [0.39, 0.117, sign * 0.032],
                [0.68, 0.148, 0.006],
                self.rail,
            );
        }
        if lod != Lod::Far {
            self.lever(mesh, leaf);
        }
    }

    fn section(&self, mesh: &mut Batch, entry: &Entry<'_>, skin: Tint, pin_inset: f32) {
        let fixed = Joinery::from_entry(entry);
        threshold(mesh, fixed, SILL);
        for x in [-0.445, 0.445] {
            fixed.block(mesh, [x, 0.11, -0.414], [0.11, 0.22, 0.177], self.trim);
        }
        let leaf = fixed.swing(entry.open, pin_inset);
        leaf.block(mesh, [0.39, SILL + 0.072, 0.], [0.772, 0.134, 0.060], skin);
    }

    fn shelter(&self, mesh: &mut Batch, fixed: Joinery, postal: bool, lod: Lod) {
        // Place the head treatment above the fixed glass. The folded edge and
        // its brackets share the wall line, so the hood reads as one assembly.
        let (width, projection, top) = match self.school {
            DesignSchool::ArtsAndCrafts => (1.14, 0.35, 2.58),
            DesignSchool::ArtDeco => (1.16, 0.27, 2.55),
            DesignSchool::Bauhaus => (1.12, 0.32, 2.54),
        };
        let (width, projection, bracket) = if postal {
            (2.26, 0.61, 0.87)
        } else {
            (width, projection, 0.448)
        };
        let front = WALL_FACE - projection;
        fixed.block(
            mesh,
            [0., top, (WALL_FACE + front) * 0.5],
            [width, 0.038, projection + 0.012],
            self.hood,
        );
        fixed.block(
            mesh,
            [0., top - 0.029, front + 0.008],
            [width, 0.030, 0.026],
            self.trim,
        );
        if self.school == DesignSchool::ArtDeco {
            fixed.block(
                mesh,
                [0., top - 0.049, WALL_FACE - 0.033],
                [width - 0.11, 0.032, 0.073],
                self.rail,
            );
            fixed.block(
                mesh,
                [0., top + 0.015, front - 0.006],
                [width, 0.012, 0.010],
                self.hardware,
            );
        }
        if lod != Lod::Far {
            for x in [-bracket, bracket] {
                fixed.brace(
                    mesh,
                    x,
                    [HEAD_TOP - 0.095, WALL_FACE - 0.021],
                    [top - 0.021, front + 0.028],
                    self.trim,
                );
            }
        }
    }

    fn leaf(&self, mesh: &mut Batch, fixed: Joinery, open: bool, lod: Lod, fitted: bool) {
        let leaf = fixed.swing(open, if fitted { HINGE_PIN_INSET } else { 0. });
        if fitted {
            self.fitted_leaf(mesh, leaf);
            if lod != Lod::Far {
                self.leaf_hardware(mesh, leaf, LEAF_RIGHT - 0.044, true);
            }
            return;
        }
        let height = LEAF_TOP - SILL - 0.012;
        let bottom = SILL + 0.006;
        let top = bottom + height;
        let stile = if self.school == DesignSchool::ArtsAndCrafts {
            0.074
        } else {
            0.056
        };
        let width = CLEAR_WIDTH - 0.008;
        let left = 0.004 + stile;
        let right = 0.004 + width - stile;
        let center = CLEAR_WIDTH * 0.5;
        let belt = 0.895;
        let top_rail = 0.082;
        for x in [0.004 + stile * 0.5, 0.004 + width - stile * 0.5] {
            leaf.block(
                mesh,
                [x, bottom + height * 0.5, 0.],
                [stile, height, 0.060],
                self.rail,
            );
        }
        leaf.block(
            mesh,
            [center, (bottom + belt) * 0.5, 0.],
            [right - left, belt - bottom, 0.042],
            self.base_panel,
        );
        leaf.block(
            mesh,
            [center, belt - 0.026, 0.],
            [right - left, 0.052, 0.060],
            self.rail,
        );
        leaf.block(
            mesh,
            [center, top - top_rail * 0.5, 0.],
            [right - left, top_rail, 0.060],
            self.rail,
        );
        leaf.glazing(mesh, left, right, belt, top - top_rail, 0.);
        if lod == Lod::Far {
            return;
        }
        self.leaf_hardware(mesh, leaf, right + 0.020, false);
    }

    fn fitted_leaf(&self, mesh: &mut Batch, leaf: Joinery) {
        let crafted = self.school == DesignSchool::ArtsAndCrafts;
        let top = LEAF_TOP - 0.006;
        let top_rail = if crafted { 0.117 } else { 0.085 };
        let belt = if crafted { 1.015 } else { 0.866 };
        let kick_top = if crafted { 0.211 } else { 0.173 };
        let [left, right] = leaf.stiles(mesh, if crafted { 0.104 } else { 0.078 }, top, self.rail);
        for (bottom, top) in [
            (LEAF_BOTTOM, kick_top),
            (belt - 0.134, belt),
            (top - top_rail, top),
        ] {
            leaf.timber_plank(mesh, [left, bottom], [right, top], self.rail, true);
        }
        leaf.recessed_panel(
            mesh,
            [[left, kick_top], [right, belt - 0.134]],
            [self.rail, self.base_panel],
        );

        let glass_top = top - top_rail;
        if crafted {
            let mullion = CLEAR_WIDTH * 0.5;
            let [a, b] = [mullion - 0.019, mullion + 0.019];
            leaf.timber_plank(mesh, [a, belt], [b, glass_top], self.rail, false);
            for (from, to) in [(left, a), (b, right)] {
                leaf.fitted_light(mesh, [from, to], [belt, glass_top], self.trim);
            }
        } else {
            let pushrail = belt + 0.141;
            leaf.plank(
                mesh,
                [left, pushrail - 0.023],
                [right, pushrail + 0.023],
                self.rail,
            );
            leaf.fitted_light(mesh, [left, right], [belt, pushrail - 0.023], self.trim);
            leaf.fitted_light(
                mesh,
                [left, right],
                [pushrail + 0.023, glass_top],
                self.trim,
            );
        }
    }

    fn leaf_hardware(&self, mesh: &mut Batch, leaf: Joinery, handle: f32, fitted: bool) {
        let center = CLEAR_WIDTH * 0.5;
        let kick_width = if self.school == DesignSchool::ArtsAndCrafts {
            0.592
        } else {
            0.628
        };
        let (kick_height, kick_center, kick_depth) = if fitted {
            (0.102, 0.079, 0.006)
        } else {
            (0.120, 0.091, 0.009)
        };
        let pull = shade(self.hardware, 0.84);
        for z in [-1., 1.] {
            if !fitted || self.school != DesignSchool::ArtsAndCrafts {
                leaf.block(
                    mesh,
                    [
                        center,
                        LEAF_BOTTOM + kick_center,
                        z * if fitted { 0.032 } else { 0.024 },
                    ],
                    [kick_width, kick_height, kick_depth],
                    color(
                        if fitted && self.school == DesignSchool::ArtsAndCrafts {
                            [0.54, 0.44, 0.28]
                        } else {
                            [0.43, 0.44, 0.42]
                        },
                        1.,
                    ),
                );
            }
            if fitted {
                leaf.block(
                    mesh,
                    [handle, 1.024, z * 0.032],
                    [0.048, 0.258, 0.011],
                    shade(pull, 0.69),
                );
                let on_leaf = |y| Vec3::new(handle, y, z * 0.035);
                let grip = |y| Vec3::new(handle, y, z * 0.061);
                leaf.tube(mesh, on_leaf(0.935), grip(0.951), 0.012, pull);
                leaf.tube(mesh, grip(0.950), grip(1.098), 0.013, pull);
                leaf.tube(mesh, on_leaf(1.114), grip(1.096), 0.012, pull);
                continue;
            }
            leaf.block(
                mesh,
                [handle, 1.024, z * 0.057],
                [0.022, 0.187, 0.028],
                self.hardware,
            );
            for y in [0.945, 1.102] {
                leaf.block(
                    mesh,
                    [handle, y, z * 0.029],
                    [0.022, 0.021, 0.052],
                    self.hardware,
                );
            }
        }
        if fitted {
            self.hinges(mesh, leaf);
        } else {
            for y in [0.29, 1.06, 1.84] {
                leaf.block(mesh, [0.01, y, 0.022], [0.031, 0.070, 0.034], self.hardware);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    #[test]
    fn a_fitted_head_requires_two_wall_jambs_and_a_landing() {
        let door = Point::new(12, -5);
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let wall = Point::new(door.x + dy, door.y - dx);
            let mut cells = vec![
                FloorCell {
                    point: door,
                    kind: FloorCellKind::Door,
                },
                FloorCell {
                    point: wall,
                    kind: FloorCellKind::Wall,
                },
                FloorCell {
                    point: Point::new(door.x - dy, door.y + dx),
                    kind: FloorCellKind::Wall,
                },
                FloorCell {
                    point: Point::new(door.x - dx, door.y - dy),
                    kind: FloorCellKind::Room(RoomKind::Circulation),
                },
            ];
            cells.sort_by_key(|cell| cell.point);
            let mut floor = FloorPlan {
                level: 0,
                cells,
                props: Vec::new(),
                edges: Vec::new(),
            };
            assert_eq!(supported_side(&floor, door), Some(side));
            floor
                .cells
                .iter_mut()
                .find(|cell| cell.point == wall)
                .unwrap()
                .kind = FloorCellKind::Door;
            assert_eq!(supported_side(&floor, door), None);
        }
    }

    #[test]
    fn arch_springs_from_the_jambs_and_preserves_the_transom_opening() {
        use SegmentalHead as Head;
        let spring = Head::point(0., 0.);
        assert!(spring.abs_diff_eq(Vec2::new(-Head::HALF, Head::SPRING), 0.00001));
        assert!((Head::point(0.5, 0.).y - Head::SPRING - Head::RISE).abs() < 0.00001);
        let steps = Head::BLOCKS * Head::STEPS;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let inside = Head::point(t, 0.);
            let outside = Head::point(t, Head::BAND);
            let opposite = Head::point(1. - t, 0.);
            assert!(inside.abs_diff_eq(Vec2::new(-opposite.x, opposite.y), 0.00001));
            assert!(inside.y > TRANSOM_BOTTOM);
            assert!(outside.y < Head::TOP && outside.x.abs() < 0.5);
            assert!(((outside - inside).length() - Head::BAND).abs() < 0.00001);
            let radius = inside - Vec2::new(0., Head::CENTER);
            assert!(radius.perp_dot(outside - inside).abs() < 0.00001);
        }
    }

    #[test]
    fn fitted_arch_keeps_upper_wall_and_transom_fixed_as_the_opening_clears() {
        let door = Point::new(0, 0);
        let tiles = vec![door, Point::new(-1, 0), Point::new(1, 0), Point::new(0, 1)];
        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Civic,
            storeys: 1,
            door,
            supply: Point::new(0, 1),
            tiles: tiles.clone(),
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let kit = Kit::default();
        let wall = kit.style(Role::Wall);
        let style = kit.style(Role::Door);
        let facade =
            RegionalFacade::new(&plan, &tiles.into_iter().collect(), wall, style, 42).unwrap();
        let finish = PublicEntry {
            school: DesignSchool::ArtsAndCrafts,
            postal: true,
            fitted_head: true,
        };
        assert!(facade.storey_height > SegmentalHead::TOP);
        for facing in 0..4 {
            let frame = Quat::from_rotation_y(-FRAC_PI_2 * facing as f32);
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for open in [false, true] {
                    let mut batch = Batch::default();
                    draw(
                        finish,
                        &mut batch,
                        &Entry {
                            base: Vec3::ZERO,
                            facing,
                            exterior: true,
                            wall,
                            door: style,
                            open,
                        },
                        &facade,
                        lod,
                    );
                    let mesh = batch.into_mesh();
                    let hit = |x, y| {
                        exterior_blocks_actor(
                            &mesh,
                            &Affine3A::IDENTITY,
                            Ray3d::new(
                                frame * Vec3::new(x, y, -2.),
                                Dir3::new(frame * Vec3::Z).unwrap(),
                            ),
                            3.,
                        )
                    };
                    assert_eq!(hit(0.15, 1.42), !open);
                    assert!(hit(0.15, 2.24), "fixed transom");
                    assert!(hit(0., SegmentalHead::TOP + 0.025), "wall above the head");
                    assert!(hit(0.46, 2.20), "masonry bearing at the spring");
                }
            }
        }
    }

    #[test]
    fn apartment_leaf_ends_below_the_fixed_head_in_all_three_schools() {
        let door = Point::new(0, 0);
        let tiles = vec![door, Point::new(-1, 0), Point::new(1, 0), Point::new(0, 1)];
        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Apartment,
            storeys: 8,
            door,
            supply: Point::new(0, 1),
            tiles: tiles.clone(),
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let kit = Kit::default();
        let wall = kit.style(Role::Wall);
        let style = kit.style(Role::Door);
        let facade =
            RegionalFacade::new(&plan, &tiles.into_iter().collect(), wall, style, 42).unwrap();
        for school in DesignSchool::ALL {
            for open in [false, true] {
                let mut batch = Batch::default();
                let entry = Entry {
                    base: Vec3::ZERO,
                    facing: 0,
                    exterior: true,
                    wall,
                    door: style,
                    open,
                };
                draw_apartment(&mut batch, &entry, &facade, school, Lod::Near);
                let mesh = batch.into_mesh();
                let hit = |y| {
                    exterior_blocks_actor(
                        &mesh,
                        &Affine3A::IDENTITY,
                        Ray3d::new(Vec3::new(0.16, y, -2.), Dir3::Z),
                        3.,
                    )
                };
                assert_eq!(hit(1.42), !open, "{school:?}");
                assert!(hit(2.25), "fixed glazing for {school:?}");
                assert!(hit(2.55), "masonry above the head for {school:?}");
            }
        }
    }

    #[test]
    fn leaf_clears_the_signed_opening_about_the_same_hinge_in_four_facing_directions() {
        let origin = Vec3::new(3., 0.18, 7.);
        for school in DesignSchool::ALL {
            for facing in 0..4 {
                let frame = Quat::from_rotation_y(-FRAC_PI_2 * facing as f32);
                let fixed = Joinery { origin, frame };
                let portal = Portal::new(school);
                let mut closed = Batch::default();
                let mut open = Batch::default();
                portal.leaf(&mut closed, fixed, false, Lod::Near, true);
                portal.leaf(&mut open, fixed, true, Lod::Near, true);
                let swing = Quat::from_rotation_y(-FRAC_PI_2);
                let pin = HINGE + Vec3::Z * HINGE_PIN_INSET;
                let local = |p| frame.inverse() * (Vec3::from_array(p) - origin);
                assert_eq!(closed.indices, open.indices);
                let mut reaches_latch = false;
                for (shut, swung) in closed
                    .positions
                    .into_iter()
                    .zip(open.positions)
                    .map(|(a, b)| (local(a), local(b)))
                {
                    assert!(shut.abs_diff_eq(pin + swing.inverse() * (swung - pin), 0.00001));
                    if shut.z <= pin.z + 0.00001 {
                        assert!(swung.x >= pin.x - 0.00001);
                    }
                    assert!(shut.y >= SILL && shut.y < LEAF_TOP);
                    // The pull is the furthest projection from the open leaf.
                    assert!(swung.x <= pin.x + 0.105);
                    reaches_latch |= shut.x > 0.38;
                }
                assert!(reaches_latch);
            }
        }
    }
}
