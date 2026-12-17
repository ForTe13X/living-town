//! An original commercial base for occupied apartment buildings.

use std::collections::HashSet;
use worldgen::{
    RoomKind,
    regional::{ShopAccess, ShopAccessKind},
    storeys::{FloorCellKind, FloorPlan},
};

use super::{
    Batch, BuildingPlan, FRAC_PI_2, FacadeFace, Lod, Point, Quat, SIDES, Style, Surface, Tint,
    Vec2, Vec3, color, exterior_faces, mix_color, visual_sample,
};

/// Dress the walls behind the occupied room; keep the foreground cutaway low.
pub(super) fn flat_room(
    mesh: &mut Batch,
    building: &BuildingPlan,
    floor: &FloorPlan,
    translation: Vec3,
    room: RoomKind,
    eye: Point,
    kit: &super::Kit,
) {
    let plaster = mix_color(
        kit.style(super::Role::Wall).accent,
        [0.83, 0.79, 0.68],
        0.76,
    );
    let timber = mix_color(kit.style(super::Role::Door).color, [0.45, 0.30, 0.22], 0.58);
    let cloth = mix_color(
        kit.style(super::Role::Floor).accent,
        [0.23, 0.47, 0.43],
        0.64,
    );
    let glass = color([0.54, 0.68, 0.71], 1.0);
    let finished = building
        .resolved_storeys
        .as_ref()
        .and_then(|s| s.upper_home.get(&floor.level));
    for c in floor.cells.iter().filter(|c| c.kind == FloorCellKind::Wall) {
        for (dx, dy) in SIDES {
            let near = Point::new(c.point.x + dx, c.point.y + dy);
            if dx * eye.x + dy * eye.y <= 0 || floor.cell(near) != Some(FloorCellKind::Room(room)) {
                continue;
            }
            if finished.is_some_and(|rooms| {
                rooms
                    .iter()
                    .any(|r| r.frontage.is_some() && r.cells.binary_search(&near).is_ok())
            }) {
                continue;
            }
            let n = Vec3::new(dx as f32, 0., dy as f32);
            let turn = Quat::from_rotation_y(n.x.atan2(n.z));
            let center = super::ground(c.point) + translation + n * 0.46;
            let mut panel = |x, y, z, w, h, d, t| {
                mesh.surface_oriented_box(
                    center + turn * Vec3::new(x, y, z),
                    Vec3::new(w, h, d),
                    turn,
                    t,
                    Surface::Concrete,
                );
            };
            panel(0., 0.98, 0., 1.005, 1.96, 0.10, plaster);
            panel(0., 0.10, 0.063, 1.003, 0.2, 0.054, timber);
            panel(0., 1.96, 0.01, 1.007, 0.055, 0.15, timber);
            let window = floor
                .cell(Point::new(c.point.x - dx, c.point.y - dy))
                .is_none()
                && (c.point.x + c.point.y).rem_euclid(3) == 1;
            if window {
                panel(0., 1.22, 0.061, 0.79, 0.83, 0.08, timber);
                panel(0., 1.22, 0.104, 0.66, 0.70, 0.018, glass);
                panel(0., 1.22, 0.122, 0.035, 0.71, 0.03, timber);
                panel(0., 0.80, 0.10, 0.87, 0.05, 0.20, timber);
                for x in [-0.39, 0.39] {
                    panel(x, 1.24, 0.13, 0.14, 0.83, 0.041, cloth);
                }
            }
        }
    }
    for s in floor.props.iter().filter(|s| {
        s.role == worldgen::PropRole::Cot && floor.cell(s.point) == Some(FloorCellKind::Room(room))
    }) {
        let c = super::ground(s.point) + translation;
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(s.facing));
        let mut part = |x, y, z, w, h, d, t| {
            mesh.surface_oriented_box(
                c + turn * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                turn,
                t,
                Surface::Concrete,
            )
        };
        part(0., 0.018, 0.29, 1.40, 0.025, 1.85, cloth);
        for z in [0.92, 1.03] {
            part(0., 0.033, z, 1.32, 0.006, 0.026, plaster);
        }
        part(0., 0.55, -0.455, 0.95, 0.77, 0.085, timber);
        part(0., 0.71, 0.16, 0.86, 0.105, 0.63, cloth);
        part(0., 0.72, -0.27, 0.65, 0.14, 0.24, plaster);
        for z in [0.27, 0.34] {
            part(0., 0.766, z, 0.83, 0.008, 0.018, plaster);
        }
    }
}

pub(super) fn gallery_entry(
    levels: &mut super::ExteriorLevels,
    base: Vec3,
    side: usize,
    h: f32,
    kit: &super::Kit,
    open: bool,
) {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let facing = FacadeFace {
        base,
        rotation: turn,
    };
    let siding = mix_color(kit.style(super::Role::Wall).color, [0.61, 0.58, 0.44], 0.46);
    facing.wall(levels.at(0), 0., h, siding);
    gallery_leaf(levels.at(1), base, side, h, kit, open);
}

pub(super) fn gallery_leaf(
    mesh: &mut Batch,
    base: Vec3,
    side: usize,
    h: f32,
    kit: &super::Kit,
    open: bool,
) {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let facing = FacadeFace {
        base,
        rotation: turn,
    };
    let siding = mix_color(kit.style(super::Role::Wall).color, [0.61, 0.58, 0.44], 0.46);
    let paint = mix_color(kit.style(super::Role::Door).color, [0.22, 0.35, 0.32], 0.58);
    let metal = color([0.78, 0.69, 0.49], 1.0);
    let door_height = (h - 0.22).min(2.04);
    facing.wall(mesh, h + door_height, 2. * h, siding);
    let plank =
        |mesh: &mut Batch, x: f32, y: f32, z: f32, w: f32, height: f32, depth: f32, tint| {
            mesh.surface_oriented_box(
                base + turn * Vec3::new(x, h + y, z),
                Vec3::new(w, height, depth),
                turn,
                tint,
                Surface::Concrete,
            )
        };
    for x in [-0.464, 0.464] {
        plank(
            mesh,
            x,
            door_height * 0.5,
            -0.49,
            0.072,
            door_height,
            0.13,
            paint,
        );
    }
    plank(mesh, 0., door_height, -0.50, 1., 0.11, 0.18, paint);
    let hinge = base + turn * Vec3::new(-0.43, h, -0.51);
    let swing = turn * Quat::from_rotation_y(if open { -FRAC_PI_2 } else { 0. });
    let leaf = |mesh: &mut Batch, c: Vec3, s: Vec3, tint| {
        mesh.surface_oriented_box(hinge + swing * c, s, swing, tint, Surface::Concrete)
    };
    leaf(
        mesh,
        Vec3::new(0.42, door_height * 0.5, 0.),
        Vec3::new(0.84, door_height - 0.06, 0.065),
        paint,
    );
    leaf(
        mesh,
        Vec3::new(0.42, door_height * 0.70, -0.037),
        Vec3::new(0.43, 0.44, 0.018),
        color([0.44, 0.59, 0.59], 1.),
    );
    leaf(
        mesh,
        Vec3::new(0.73, 0.85, -0.055),
        Vec3::new(0.11, 0.04, 0.035),
        metal,
    );
}

/// One or two engraved bars identify these flats at the actual addressed thresholds.
pub(super) fn gallery_plaque(mesh: &mut Batch, base: Vec3, side: usize, h: f32, second: bool) {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let face = |x, y, z| base + turn * Vec3::new(x, h + y, z);
    mesh.surface_oriented_box(
        face(0., 2.21, -0.505),
        Vec3::new(0.34, 0.19, 0.035),
        turn,
        color([0.78, 0.64, 0.38], 1.1),
        Surface::Concrete,
    );
    for i in 0..=usize::from(second) {
        let x = if second { (i as f32 - 0.5) * 0.092 } else { 0. };
        mesh.surface_oriented_box(
            face(x, 2.21, -0.528),
            Vec3::new(0.032, 0.12, 0.014),
            turn,
            color([0.17, 0.21, 0.19], 0.9),
            Surface::Concrete,
        );
    }
}

const PALETTE_SALT: u64 = 0x6a77_269e_5486_c4f1;

#[derive(Clone, Copy)]
pub(super) struct StorefrontFacade {
    entrance: Point,
    lobby: Point,
    min_x: i32,
    max_x: i32,
    side: usize,
    style: u8,
    base: Tint,
    frame: Tint,
    glazing: Tint,
    canopy: Tint,
    trim: Tint,
}

impl StorefrontFacade {
    pub(super) fn new(
        plan: &BuildingPlan,
        footprint: &HashSet<Point>,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) -> Option<Self> {
        let shop = plan.storefront.as_ref()?;
        let frontage = shop.frontage_min_x..=shop.frontage_max_x;
        if shop.entrance == plan.door
            || !frontage.contains(&shop.entrance.x)
            || !footprint.contains(&shop.entrance)
        {
            return None;
        }
        let outside = exterior_faces(footprint, shop.entrance);
        let side = [0, 2].into_iter().find(|&side| outside[side])?;
        Some(Self::finish(
            shop.entrance,
            plan.door,
            [shop.frontage_min_x, shop.frontage_max_x],
            side,
            wall,
            door,
            seed,
        ))
    }

    pub(super) fn fitted(
        access: &ShopAccess,
        grade: &FloorPlan,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) -> Option<Self> {
        let entrance = access.shop_entrance;
        let outward = |side: usize| Point::new(entrance.x, entrance.y + SIDES[side].1);
        let side = [0, 2]
            .into_iter()
            .find(|&side| grade.cell(outward(side)).is_none())?;
        let (_, dy) = SIDES[side];
        let bay = |x| {
            let outside = Point::new(x, entrance.y + dy);
            let point = Point::new(x, entrance.y);
            grade.cell(outside).is_none()
                && grade.cell(point) == Some(FloorCellKind::Wall)
                && grade.cell(Point::new(x, entrance.y - dy))
                    == Some(FloorCellKind::Room(RoomKind::Retail))
        };
        let width = |sign| {
            (1..)
                .take_while(|&step| bay(entrance.x + sign * step))
                .count() as i32
        };
        let frontage = [entrance.x - width(-1), entrance.x + width(1)];
        Some(Self::finish(
            entrance,
            access.resident_entrance,
            frontage,
            side,
            wall,
            door,
            seed,
        ))
    }

    pub(super) fn side(self) -> usize {
        self.side
    }

    fn finish(
        entrance: Point,
        lobby: Point,
        [min_x, max_x]: [i32; 2],
        side: usize,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) -> Self {
        let key = visual_sample(seed ^ PALETTE_SALT, entrance);
        let style = (key % 3) as u8;
        let (wall_finish, frame_finish, glass_finish, canopy_finish, trim_finish) = match style {
            0 => (
                [0.24, 0.37, 0.34],
                [0.69, 0.70, 0.59],
                [0.24, 0.40, 0.43],
                [0.19, 0.33, 0.31],
                [0.83, 0.74, 0.55],
            ),
            1 => (
                [0.38, 0.25, 0.19],
                [0.83, 0.64, 0.35],
                [0.28, 0.35, 0.35],
                [0.56, 0.28, 0.18],
                [0.78, 0.58, 0.33],
            ),
            _ => (
                [0.26, 0.32, 0.36],
                [0.67, 0.69, 0.67],
                [0.25, 0.36, 0.43],
                [0.24, 0.35, 0.47],
                [0.60, 0.72, 0.72],
            ),
        };
        Self {
            entrance,
            lobby,
            min_x,
            max_x,
            side,
            style,
            base: mix_color(wall.color, wall_finish, 0.79),
            frame: mix_color(wall.accent, frame_finish, 0.76),
            glazing: mix_color(door.color, glass_finish, 0.86),
            canopy: mix_color(door.color, canopy_finish, 0.83),
            trim: mix_color(wall.accent, trim_finish, 0.81),
        }
    }

    pub(super) fn covers(self, point: Point, side: usize) -> bool {
        side == self.side
            && point != self.lobby
            && point.y == self.entrance.y
            && (self.min_x..=self.max_x).contains(&point.x)
    }

    pub(super) fn door_skin(self, point: Point, side: usize) -> Option<Tint> {
        (point == self.entrance && self.covers(point, side)).then_some(self.glazing)
    }

    pub(super) fn window_colors(self) -> [Tint; 2] {
        [self.frame, self.glazing]
    }

    pub(super) fn facing(self) -> Tint {
        self.base
    }

    pub(super) fn plinth(self, batch: &mut Batch, face: &FacadeFace, height: f32) {
        face.panel(
            batch,
            Vec3::new(0.0, 0.20, -0.509),
            Vec2::new(1.0, 0.25),
            self.frame,
        );
        face.panel(
            batch,
            Vec3::new(0.0, height - 0.31, -0.510),
            Vec2::new(1.0, 0.17),
            self.trim,
        );
    }

    pub(super) fn canopy(self, batch: &mut Batch, face: &FacadeFace, height: f32) {
        let back_height = height - 0.09;
        let front_height = back_height - if self.style == 0 { 0.21 } else { 0.08 };
        let front = if self.style == 1 { -1.01 } else { -0.92 };
        let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
        let bands: u8 = if self.style == 0 { 4 } else { 1 };
        for band in 0..bands {
            let left = f32::from(band) / f32::from(bands) - 0.5;
            let right = f32::from(band + 1) / f32::from(bands) - 0.5;
            let tint = if band % 2 == 0 {
                self.canopy
            } else {
                self.trim
            };
            batch.face(
                [
                    at(left, front_height, front),
                    at(left, back_height, -0.50),
                    at(right, back_height, -0.50),
                    at(right, front_height, front),
                ],
                tint,
            );
        }
        face.panel(
            batch,
            Vec3::new(0.0, front_height - 0.036, front),
            Vec2::new(1.0, 0.072),
            self.trim,
        );
        let edge = [
            at(-0.5, front_height - 0.052, front),
            at(0.5, front_height - 0.052, front),
            at(0.5, back_height - 0.043, -0.50),
            at(-0.5, back_height - 0.043, -0.50),
        ];
        batch.face(
            edge,
            color([self.base[0], self.base[1], self.base[2]], 0.90),
        );
    }

    pub(super) fn entrance_frame(self, batch: &mut Batch, face: &FacadeFace, height: f32) {
        for x in [-0.46, 0.46] {
            face.panel(
                batch,
                Vec3::new(x, height * 0.47, -0.514),
                Vec2::new(0.078, height * 0.91),
                self.trim,
            );
        }
        face.panel(
            batch,
            Vec3::new(0.0, height - 0.085, -0.515),
            Vec2::new(0.89, 0.10),
            self.trim,
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct ResidentPortal {
    point: Point,
    side: usize,
    canopy: Tint,
    trim: Tint,
    lamp: Tint,
    skin: Tint,
}

pub(super) fn shop_floor(
    batch: &mut Batch,
    at: Vec3,
    point: Point,
    kind: RoomKind,
    style: &Style,
    lod: Lod,
) {
    let base = match kind {
        RoomKind::Retail => [0.70, 0.63, 0.51],
        RoomKind::Storage => [0.47, 0.48, 0.44],
        _ => [0.47, 0.54, 0.52],
    };
    let tile = std::array::from_fn(|i| base[i] * 0.71 + style.color[i] * 0.29);
    batch.horizontal(at, Vec2::ONE, color(tile, 0.90));
    if kind != RoomKind::Retail || lod == Lod::Far {
        return;
    }
    let tint = color(
        tile,
        if (point.x + point.y).rem_euclid(2) == 0 {
            1.08
        } else {
            1.025
        },
    );
    for (x, z) in [(-0.25, -0.25), (-0.25, 0.25), (0.25, -0.25), (0.25, 0.25)] {
        batch.horizontal(at + Vec3::new(x, 0.004, z), Vec2::splat(0.485), tint);
    }
}

impl ResidentPortal {
    pub(super) fn new(access: &ShopAccess, wall: &Style, door: &Style) -> Option<Self> {
        if matches!(
            access.kind,
            ShopAccessKind::ThroughSales | ShopAccessKind::ExteriorStair
        ) {
            return None;
        }
        let point = access.resident_entrance;
        let outside = access.resident_approach.last()?;
        let side = SIDES
            .iter()
            .position(|&(dx, dy)| Point::new(point.x + dx, point.y + dy) == *outside)?;
        let siding = match access.kind {
            ShopAccessKind::FrontLobby => [0.38, 0.31, 0.24],
            ShopAccessKind::SidePassage => [0.28, 0.35, 0.35],
            ShopAccessKind::ThroughSales | ShopAccessKind::ExteriorStair => return None,
        };
        Some(Self {
            point,
            side,
            canopy: mix_color(wall.color, siding, 0.67),
            trim: mix_color(wall.accent, [0.67, 0.61, 0.43], 0.75),
            lamp: color([0.90, 0.71, 0.39], 1.21),
            skin: mix_color(door.color, siding, 0.64),
        })
    }

    pub(super) fn entry(self, point: Point) -> Option<(usize, Tint)> {
        (self.point == point).then_some((self.side, self.skin))
    }

    pub(super) fn shelter(self, batch: &mut Batch, at: Vec3, height: f32, lod: Lod) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * self.side as f32);
        let center = |x, y, z| at + rotation * Vec3::new(x, y, z);
        let y = height - 0.17;
        batch.surface_oriented_box(
            center(0.0, y, -0.73),
            Vec3::new(0.98, 0.10, 0.48),
            rotation,
            self.canopy,
            Surface::Sheet,
        );
        batch.surface_oriented_box(
            center(0.0, y - 0.045, -0.968),
            Vec3::new(1.0, 0.073, 0.04),
            rotation,
            self.trim,
            Surface::Concrete,
        );
        if lod != Lod::Far {
            batch.surface_oriented_box(
                center(0.0, y - 0.151, -0.66),
                Vec3::new(0.13, 0.15, 0.13),
                rotation,
                self.lamp,
                Surface::Concrete,
            );
        }
    }

    pub(super) fn threshold(self, batch: &mut Batch, at: Vec3) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * self.side as f32);
        batch.surface_oriented_box(
            at + rotation * Vec3::new(0.0, 0.018, -0.85),
            Vec3::new(0.93, 0.036, 0.70),
            rotation,
            self.trim,
            Surface::Concrete,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ExteriorLevels, FLOOR, Kit, Lod, RegionalFacade, Role, ground};
    use super::*;
    use std::collections::BTreeSet;
    use worldgen::{BuildingKind, StorefrontPlan};

    fn stack(y: i32, side: usize) -> BuildingPlan {
        let body = if side == 0 { y..=y + 4 } else { y - 4..=y };
        let lobby = Point::new(-4, y);
        BuildingPlan {
            id: lobby,
            kind: BuildingKind::Apartment,
            storeys: 4,
            door: lobby,
            supply: Point::new(-3, y + 1),
            tiles: (-5..=4)
                .flat_map(|x| body.clone().map(move |row| Point::new(x, row)))
                .collect(),
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: Some(StorefrontPlan {
                entrance: Point::new(0, y),
                stockroom_door: Point::new(2, y + if side == 0 { 3 } else { -3 }),
                frontage_min_x: -2,
                frontage_max_x: 3,
            }),
        }
    }

    #[test]
    fn fitted_glazing_and_resident_canopy_claim_only_their_own_exterior() {
        use worldgen::storeys::{FloorCell, StoreyPosition};

        let kit = Kit::builtin("survey").unwrap();
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        let shop = Point::new(-20, -31);
        let resident = Point::new(-17, -29);
        let mut cells = Vec::new();
        for x in -22..=-17 {
            for y in -31..=-27 {
                let point = Point::new(x, y);
                let kind = if point == shop || point == resident {
                    FloorCellKind::Door
                } else if x == -19 || x == -22 || x == -17 || y == -31 || y == -27 {
                    FloorCellKind::Wall
                } else if x < -19 {
                    FloorCellKind::Room(RoomKind::Retail)
                } else {
                    FloorCellKind::Room(RoomKind::Circulation)
                };
                cells.push(FloorCell { point, kind });
            }
        }
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props: Vec::new(),
        };
        let access = ShopAccess {
            kind: ShopAccessKind::SidePassage,
            second_dwelling_door: None,
            third_dwelling_door: None,
            gallery_hall_door: None,
            shop_entrance: shop,
            stockroom_door: Point::new(-21, -28),
            resident_entrance: resident,
            resident_approach: (-32..=-29).map(|y| Point::new(-16, y)).collect(),
            dwelling_door: StoreyPosition {
                point: Point::new(-19, -28),
                level: 1,
            },
        };
        let front = StorefrontFacade::fitted(&access, &floor, wall, door, 731).unwrap();
        let private = ResidentPortal::new(&access, wall, door).unwrap();
        assert_eq!(front.side(), 0);
        assert!(front.covers(Point::new(-21, -31), 0));
        assert!(!front.covers(Point::new(-18, -31), 0));
        assert!(front.door_skin(resident, 1).is_none());
        assert!(private.entry(shop).is_none());
        assert_eq!(private.entry(resident).map(|(side, _)| side), Some(1));
    }

    #[test]
    fn only_commercial_ground_bays_change_when_metadata_is_present() {
        let kit = Kit::builtin("survey").unwrap();
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        for side in [0, 2] {
            let plan = stack(-25, side);
            let footprint = plan.tiles.iter().copied().collect::<HashSet<_>>();
            let with = RegionalFacade::new(&plan, &footprint, wall, door, 731).unwrap();
            let shop = with.storefront.unwrap();
            let mut unprogrammed = plan.clone();
            unprogrammed.storefront = None;
            let archived = RegionalFacade::new(&unprogrammed, &footprint, wall, door, 731).unwrap();
            let shop_door = plan.storefront.as_ref().unwrap().entrance;
            assert!(shop.door_skin(shop_door, side).is_some());
            assert!(shop.door_skin(plan.door, side).is_none());
            assert!(shop.door_skin(shop_door, (side + 2) % 4).is_none());
            for point in [plan.door, Point::new(4, -25), shop_door, Point::new(1, -25)] {
                let exterior = exterior_faces(&footprint, point);
                let draw = |facade: &RegionalFacade, lod| {
                    let mut levels = ExteriorLevels::new(plan.storeys);
                    let base = ground(point) + Vec3::Y * FLOOR;
                    facade.exterior_tile(
                        &mut levels,
                        point,
                        base,
                        exterior,
                        lod,
                        point == plan.door || point == shop_door,
                    );
                    levels
                };
                let current = draw(&with, Lod::Near);
                let repeated = draw(&with, Lod::Near);
                let previous = draw(&archived, Lod::Near);
                assert_eq!(current.ground.positions, repeated.ground.positions);
                assert_eq!(current.ground.colors, repeated.ground.colors);
                let retail = shop.covers(point, side);
                assert_eq!(
                    retail,
                    current.ground.positions != previous.ground.positions
                );
                for (after, before) in current.raised.iter().zip(previous.raised) {
                    assert_eq!(after.positions, before.positions);
                    assert_eq!(after.colors, before.colors);
                }
            }
        }
    }

    #[test]
    fn cantilever_clears_sidewalk_and_meets_at_the_signed_chunk_seam() {
        let kit = Kit::builtin("survey").unwrap();
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        for side in [0, 2] {
            let plan = stack(-25, side);
            let footprint = plan.tiles.iter().copied().collect::<HashSet<_>>();
            let palettes = (0..12)
                .map(|seed| {
                    StorefrontFacade::new(&plan, &footprint, wall, door, seed)
                        .unwrap()
                        .style
                })
                .collect::<BTreeSet<_>>();
            assert_eq!(palettes, BTreeSet::from([0, 1, 2]));
            let facade = RegionalFacade::new(&plan, &footprint, wall, door, 731).unwrap();
            let height = facade.storey_height;
            let shop = facade.storefront.unwrap();
            let draw = |x| {
                let point = Point::new(x, -25);
                let origin = ground(point.chunk().origin());
                let face = FacadeFace {
                    base: ground(point) - origin,
                    rotation: bevy::prelude::Quat::from_rotation_y(
                        -std::f32::consts::FRAC_PI_2 * side as f32,
                    ),
                };
                let mut batch = Batch::default();
                shop.canopy(&mut batch, &face, height);
                batch
                    .positions
                    .into_iter()
                    .map(|p| origin + Vec3::from_array(p))
                    .collect::<Vec<_>>()
            };
            let quantize = |list: Vec<Vec3>| {
                assert!(list.iter().all(|point| point.y >= 2.2));
                list.into_iter()
                    .filter(|p| (p.x + 0.5).abs() < 0.0001)
                    .map(|p| ((p.y * 1000.0).round() as i32, (p.z * 1000.0).round() as i32))
                    .collect::<BTreeSet<_>>()
            };
            assert_ne!(Point::new(-1, -25).chunk(), Point::new(0, -25).chunk());
            let west = quantize(draw(-1));
            let east = quantize(draw(0));
            assert!(west.len() >= 3);
            assert_eq!(west, east);
            for (x, edge) in [(-2, -2.5), (3, 3.5)] {
                assert!(draw(x).iter().all(|position| {
                    if edge < 0.0 {
                        position.x >= edge - 0.0001
                    } else {
                        position.x <= edge + 0.0001
                    }
                }));
            }
        }
    }
}
