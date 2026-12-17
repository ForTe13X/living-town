//! Loading courts and shed envelopes for authored industrial site roles.

#[path = "industry/machinery.rs"]
mod machinery;
#[path = "industry/stockist.rs"]
pub(super) mod stockist;
#[path = "industry/workcells.rs"]
pub(super) mod workcells;
#[path = "industry/yard.rs"]
pub(super) mod yard;
pub(in crate::assembly_view) use machinery::machine_fallback;

use std::collections::HashMap;

use super::Surface;
use bevy::prelude::*;
use worldgen::{IndustrialSite, IndustryKind, IndustryTile};

use super::{
    Batch, BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Entry, FRAC_PI_2, Kit, Lod,
    PAVEMENT_HEIGHT, Point, Role, SIDES, Tint, color, ground, mix_color, storey_elevation,
    visual_sample,
};

/// Geometry shared by the outer sheet cladding and the inner brick reveal.
pub(super) fn shed_window(level: u8, column: i32) -> Option<super::Opening> {
    (level > 0 && column.rem_euclid(5) < 3)
        .then(|| super::Opening::new(super::Sash::Steel, 0.91, 0.73, 2.24))
}

pub(super) struct ChunkIndustry {
    origin: Point,
    sites: Vec<(IndustrialSite, YardSkin)>,
    tiles: HashMap<Point, (usize, IndustryTile)>,
}

impl ChunkIndustry {
    pub(super) fn new(coord: ChunkCoord, sites: Vec<IndustrialSite>, kit: &Kit) -> Self {
        let origin = coord.origin();
        let mut tiles = HashMap::new();
        let sites: Vec<_> = sites
            .into_iter()
            .map(|site| (site, YardSkin::new(site.kind, kit)))
            .collect();
        for (index, (site, _)) in sites.iter().enumerate() {
            let min = Point::new(site.min.x.max(origin.x), site.min.y.max(origin.y));
            let max = Point::new(
                site.max.x.min(origin.x + CHUNK_SIZE),
                site.max.y.min(origin.y + CHUNK_SIZE),
            );
            for z in min.y..max.y {
                for x in min.x..max.x {
                    let point = Point::new(x, z);
                    if let Some(
                        role @ (IndustryTile::Drive | IndustryTile::Yard | IndustryTile::Pallets),
                    ) = site.tile(point)
                    {
                        tiles.entry(point).or_insert((index, role));
                    }
                }
            }
        }
        Self {
            origin,
            sites,
            tiles,
        }
    }

    pub(super) fn site_for_building(&self, id: Point) -> Option<IndustrialSite> {
        self.sites
            .iter()
            .map(|(site, _)| *site)
            .find(|site| site.id == id)
    }

    pub(super) fn draw_tile(
        &self,
        terrain: &mut Batch,
        details: &mut Batch,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        let Some(&(index, role)) = self.tiles.get(&point) else {
            return false;
        };
        let (site, skin) = self.sites[index];
        let base = ground(point) - ground(self.origin);
        let (across, depth) = parcel_coords(point, site.access, site.forward);
        let sample = visual_sample(seed, point);
        let driving = role == IndustryTile::Drive;
        let surface = base + Vec3::Y * if driving { 0.0 } else { PAVEMENT_HEIGHT };
        let film = if driving { skin.asphalt } else { skin.concrete };
        let panel_tone = 0.96 + ((sample >> 9) & 7) as f32 * 0.01;
        terrain.horizontal(surface, Vec2::ONE, shade(film, panel_tone));

        let rotation = parcel_rotation(site.forward);
        if driving {
            for edge in [-1, 1] {
                let neighbor = Point::new(
                    point.x + edge * site.forward[1],
                    point.y - edge * site.forward[0],
                );
                if site.tile(neighbor) != Some(IndustryTile::Drive) {
                    paint(
                        details,
                        surface,
                        rotation,
                        edge as f32 * 0.37,
                        0.08,
                        skin.edge,
                    );
                }
            }
            if across == 0 && depth.rem_euclid(6) < 2 {
                paint(details, surface, rotation, 0.0, 0.082, skin.warning);
            }
        } else {
            if lod != Lod::Far && across.rem_euclid(4) == 0 {
                paint(details, surface, rotation, -0.49, 0.018, skin.joint);
            }
            let (bay, approach) = parcel_coords(point, site.loading_door, site.forward);
            if (-5..=-1).contains(&approach) && bay.abs() == 1 {
                paint(
                    details,
                    surface,
                    rotation,
                    bay as f32 * 0.24,
                    0.10,
                    skin.warning,
                );
            }
            if role == IndustryTile::Pallets {
                pallet_stack(
                    details,
                    surface,
                    rotation,
                    skin.timber,
                    lod,
                    sample & 1 == 0,
                );
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
struct YardSkin {
    asphalt: Tint,
    concrete: Tint,
    joint: Tint,
    edge: Tint,
    warning: Tint,
    timber: Tint,
}

impl YardSkin {
    fn new(kind: IndustryKind, kit: &Kit) -> Self {
        let road = kit.style(Role::Road);
        let floor = kit.style(Role::Floor);
        let concrete = match kind {
            IndustryKind::Warehouse => [0.58, 0.59, 0.57],
            IndustryKind::Fabrication => [0.65, 0.59, 0.49],
        };
        Self {
            asphalt: mix_color(road.color, [0.35, 0.37, 0.38], 0.62),
            concrete: mix_color(floor.color, concrete, 0.90),
            joint: color([0.38, 0.36, 0.32], 1.0),
            edge: mix_color(road.accent, [0.85, 0.83, 0.72], 0.80),
            warning: color([0.77, 0.58, 0.24], 1.0),
            timber: mix_color(kit.style(Role::Shelf).color, [0.52, 0.38, 0.24], 0.74),
        }
    }
}

fn paint(batch: &mut Batch, surface: Vec3, rotation: Quat, offset: f32, width: f32, tint: Tint) {
    let at = |x, z| surface + rotation * Vec3::new(offset + x, 0.005, z);
    let half = width * 0.5;
    batch.face(
        [
            at(-half, -0.5),
            at(-half, 0.5),
            at(half, 0.5),
            at(half, -0.5),
        ],
        tint,
    );
}

fn pallet_stack(
    batch: &mut Batch,
    surface: Vec3,
    rotation: Quat,
    timber: Tint,
    lod: Lod,
    high: bool,
) {
    let layers = if high { 4 } else { 3 };
    for layer in 0..layers {
        let y = 0.09 + layer as f32 * 0.13;
        batch.surface_oriented_box(
            surface + Vec3::Y * y,
            Vec3::new(0.91, 0.063, 0.77),
            rotation,
            shade(timber, 1.0 + layer as f32 * 0.06),
            Surface::Oak,
        );
        for runner in [-0.31, 0.31] {
            batch.surface_oriented_box(
                surface + rotation * Vec3::new(runner, y - 0.060, 0.0),
                Vec3::new(0.12, 0.060, 0.71),
                rotation,
                shade(timber, 0.78),
                Surface::Oak,
            );
        }
    }
    if lod == Lod::Near {
        let y = 0.091 + (layers - 1) as f32 * 0.13 + 0.034;
        for z in [-0.23, -0.076, 0.076, 0.23] {
            batch.surface_oriented_box(
                surface + rotation * Vec3::new(0.0, y, z),
                Vec3::new(0.88, 0.007, 0.018),
                rotation,
                shade(timber, 0.66),
                Surface::Oak,
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct IndustrialShell {
    site: IndustrialSite,
    skin: ShedSkin,
    height: f32,
    storeys: u8,
    front: usize,
}

#[derive(Clone, Copy)]
pub(super) struct ShellTile {
    pub(super) point: Point,
    pub(super) base: Vec3,
    pub(super) outer: [bool; 4],
    pub(super) door: bool,
}

impl IndustrialShell {
    pub(super) fn new(site: IndustrialSite, plan: &BuildingPlan, kit: &Kit) -> Self {
        let [dx, dz] = site.forward;
        let front = SIDES
            .iter()
            .position(|&side| side == (-dx, -dz))
            .expect("cardinal frontage");
        Self {
            site,
            skin: ShedSkin::new(site.kind, kit),
            height: storey_elevation(BuildingKind::Workshop, 1),
            storeys: plan.storeys,
            front,
        }
    }

    pub(super) fn door_side(self, point: Point) -> Option<usize> {
        (point == self.site.id || self.site.is_loading_door(point)).then_some(self.front)
    }

    pub(super) fn door(self, batch: &mut Batch, entry: &Entry<'_>, point: Point, lod: Lod) {
        if self.site.is_loading_door(point) {
            let segment = self
                .site
                .wide_loading_dock
                .then(|| parcel_coords(point, self.site.loading_door, self.site.forward).0);
            self.skin.loading_door_segment(
                batch,
                entry.base,
                entry.facing,
                self.height,
                entry.open,
                lod,
                segment,
            );
        } else if point == self.site.id {
            entry.draw_with_skin(batch, self.height, lod, self.skin.personnel);
        } else {
            entry.draw(batch, self.height, lod);
        }
    }

    pub(super) fn wall(self, batch: &mut Batch, tile: ShellTile, level: u8, lod: Lod) {
        for (side, _) in tile.outer.into_iter().enumerate().filter(|(_, edge)| *edge) {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let base = tile.base + Vec3::Y * self.height * f32::from(level);
            let draw = |batch: &mut Batch, y, z, x_width, y_height, z_depth, tint| {
                batch.surface_oriented_box(
                    base + rotation * Vec3::new(0.0, y, z),
                    Vec3::new(x_width, y_height, z_depth),
                    rotation,
                    tint,
                    Surface::Concrete,
                );
            };
            let (dock_x, _) = parcel_coords(tile.point, self.site.loading_door, self.site.forward);
            let dock_frame = level == 0 && side == self.front && dock_x.abs() <= 1;
            let column = if side % 2 == 0 {
                tile.point.x
            } else {
                tile.point.y
            };
            if level != 0 || !tile.door {
                let panel = shade(
                    self.skin.panel,
                    if column.rem_euclid(4) == 1 { 1.07 } else { 1.0 },
                );
                let face = super::FacadeFace { base, rotation };
                if let Some(opening) = shed_window(level, column) {
                    opening.wall(batch, &face, 0., self.height, panel, super::Surface::Sheet);
                    opening.fit(
                        batch,
                        &face,
                        tile.point,
                        lod,
                        self.skin.rib,
                        self.skin.glass,
                    );
                } else {
                    face.wall_finish(batch, 0., self.height, panel, super::Surface::Sheet);
                }
                if level == 0 {
                    draw(batch, 0.33, -0.51, 1.0, 0.66, 0.072, self.skin.plinth);
                    if lod != Lod::Far && !dock_frame {
                        for y in self.skin.rib_bands {
                            draw(batch, y, -0.507, 1.0, 0.032, 0.038, self.skin.rib);
                        }
                    }
                } else {
                    draw(batch, 0.18, -0.52, 1.0, 0.34, 0.09, self.skin.rib);
                }
            }
            if dock_frame {
                // The apparent truck bay spans adjacent wall panels. Its central panel
                // contains the actual doorway and shutter.
                draw(
                    batch,
                    self.height - 0.28,
                    -0.50,
                    1.0,
                    0.55,
                    0.20,
                    self.skin.dock,
                );
                if dock_x != 0 && !tile.door {
                    draw(batch, 1.63, -0.52, 0.55, 2.22, 0.092, self.skin.dock);
                }
            }
        }
    }

    pub(super) fn roof(self, batch: &mut Batch, tile: ShellTile, lod: Lod) {
        let (across, depth) = parcel_coords(tile.point, self.site.id, self.site.forward);
        self.skin.roof_tile(
            batch,
            tile,
            (across, depth),
            parcel_rotation(self.site.forward),
            self.height * f32::from(self.storeys),
            lod,
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct ShedSkin {
    panel: Tint,
    plinth: Tint,
    rib: Tint,
    rib_bands: [f32; 2],
    personnel: Tint,
    dock: Tint,
    shutter: Tint,
    roof: Tint,
    glass: Tint,
}

impl ShedSkin {
    pub(super) fn new(kind: IndustryKind, kit: &Kit) -> Self {
        let wall = kit.style(Role::Wall);
        let roof = kit.style(Role::Roof);
        let door = kit.style(Role::Door);
        let (panel, rib, bands, personnel) = match kind {
            IndustryKind::Warehouse => (
                [0.68, 0.71, 0.68],
                [0.58, 0.63, 0.57],
                [1.07, 2.60],
                [0.26, 0.43, 0.40],
            ),
            IndustryKind::Fabrication => (
                [0.43, 0.58, 0.63],
                [0.28, 0.43, 0.49],
                [0.88, 1.00],
                [0.69, 0.39, 0.22],
            ),
        };
        Self {
            panel: mix_color(wall.color, panel, 0.85),
            plinth: mix_color(wall.accent, [0.41, 0.42, 0.39], 0.79),
            rib: mix_color(wall.accent, rib, 0.85),
            rib_bands: bands,
            personnel: mix_color(door.color, personnel, 0.89),
            dock: color([0.30, 0.33, 0.33], 1.0),
            shutter: color([0.65, 0.66, 0.58], 1.0),
            roof: mix_color(roof.color, [0.50, 0.53, 0.52], 0.87),
            glass: color([0.37, 0.58, 0.65], 1.0),
        }
    }

    pub(super) fn loading_door(
        &self,
        batch: &mut Batch,
        base: Vec3,
        side: usize,
        height: f32,
        open: bool,
        lod: Lod,
    ) {
        self.loading_door_segment(batch, base, side, height, open, lod, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn loading_door_segment(
        &self,
        batch: &mut Batch,
        base: Vec3,
        side: usize,
        height: f32,
        open: bool,
        lod: Lod,
        dock_x: Option<i32>,
    ) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let panel = |batch: &mut Batch, at: Vec3, size, tint| {
            batch.surface_oriented_box(
                base + rotation * at,
                size,
                rotation,
                tint,
                Surface::Concrete,
            );
        };
        let (jambs, leaf_x, leaf_w, slat_w): (&[f32], f32, f32, f32) = match dock_x {
            None => (&[-0.44, 0.44], 0.0, 0.77, 0.74),
            Some(d) if d < 0 => (&[-0.44], 0.06, 0.882, 0.882),
            Some(d) if d > 0 => (&[0.44], -0.06, 0.882, 0.882),
            Some(_) => (&[], 0.0, 1.004, 1.004),
        };
        for &x in jambs {
            panel(
                batch,
                Vec3::new(x, height * 0.5, -0.40),
                Vec3::new(0.12, height, 0.25),
                self.dock,
            );
        }
        if open {
            panel(
                batch,
                Vec3::new(leaf_x, height - 0.65, -0.40),
                Vec3::new(leaf_w, 0.21, 0.24),
                self.shutter,
            );
        } else {
            let leaf = height - 0.52;
            panel(
                batch,
                Vec3::new(leaf_x, leaf * 0.5, -0.398),
                Vec3::new(leaf_w, leaf, 0.11),
                self.shutter,
            );
            if lod != Lod::Far {
                for row in 1..=7 {
                    panel(
                        batch,
                        Vec3::new(leaf_x, 0.31 * row as f32, -0.462),
                        Vec3::new(slat_w, 0.036, 0.026),
                        self.dock,
                    );
                }
            }
        }
    }

    fn roof_tile(
        &self,
        batch: &mut Batch,
        tile: ShellTile,
        (across, depth): (i32, i32),
        rotation: Quat,
        height: f32,
        lod: Lod,
    ) {
        let top = tile.base + Vec3::Y * (height + 0.14);
        let seam = across.rem_euclid(5) == 0;
        batch.surface_top(
            top,
            Vec2::ONE,
            shade(self.roof, if seam { 0.84 } else { 1.0 }),
            super::Surface::Sheet,
        );
        for ((x, z), _) in SIDES.into_iter().zip(tile.outer).filter(|(_, edge)| *edge) {
            let edge = Vec3::new(x as f32, 0.0, z as f32);
            let cross = Vec3::new(-edge.z, 0.0, edge.x) * 0.5;
            let lip = top + edge * 0.5;
            let bottom = Vec3::Y * 0.14;
            batch.face(
                [
                    lip + cross - bottom,
                    lip - cross - bottom,
                    lip - cross,
                    lip + cross,
                ],
                self.rib,
            );
            // Cover the top of the wall without extending into the next parcel.
            let inset = edge * 0.09;
            let upper = lip + Vec3::Y * 0.018;
            batch.face(
                [
                    upper + cross,
                    upper - cross,
                    upper - cross - inset,
                    upper + cross - inset,
                ],
                self.rib,
            );
        }
        if !tile.outer.contains(&true) && across.rem_euclid(8) == 4 && depth.rem_euclid(6) < 4 {
            let raised = if height > 4.0 { 0.34 } else { 0.16 };
            batch.surface_oriented_box(
                top + Vec3::Y * raised * 0.5,
                Vec3::new(0.82, raised, 1.0),
                rotation,
                self.rib,
                Surface::Concrete,
            );
            batch.surface_oriented_box(
                top + Vec3::Y * (raised + 0.05),
                Vec3::new(0.68, 0.11, 0.98),
                rotation,
                self.glass,
                Surface::FacadeGlass,
            );
            if lod == Lod::Near {
                batch.surface_oriented_box(
                    top + Vec3::Y * (raised + 0.11),
                    Vec3::new(0.055, 0.045, 1.0),
                    rotation,
                    self.rib,
                    Surface::Concrete,
                );
            }
        }
    }
}

fn shade(tint: Tint, amount: f32) -> Tint {
    [
        tint[0] * amount,
        tint[1] * amount,
        tint[2] * amount,
        tint[3],
    ]
}

fn parcel_coords(point: Point, origin: Point, [x, z]: [i32; 2]) -> (i32, i32) {
    let (dx, dz) = (point.x - origin.x, point.y - origin.y);
    (dx * z - dz * x, dx * x + dz * z)
}

fn parcel_rotation([x, z]: [i32; 2]) -> Quat {
    Quat::from_rotation_y((x as f32).atan2(z as f32))
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use worldgen::regional::RegionalWorld;

    use super::*;

    fn site(kind: IndustryKind) -> IndustrialSite {
        static SITES: OnceLock<Vec<IndustrialSite>> = OnceLock::new();
        *SITES
            .get_or_init(|| {
                RegionalWorld::with_version(731, 14)
                    .unwrap()
                    .industrial_sites()
                    .to_vec()
            })
            .iter()
            .find(|site| site.kind == kind)
            .expect("both industrial programs exist for the survey seed")
    }

    #[test]
    fn signed_chunk_ownership_matches_authoritative_yard_roles() {
        let kit = Kit::default();
        let site = site(IndustryKind::Fabrication);
        let first = site.min.chunk();
        let last = Point::new(site.max.x - 1, site.max.y - 1).chunk();
        let mut assigned = HashMap::new();
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let coord = ChunkCoord { x, y };
                let yard = ChunkIndustry::new(coord, vec![site], &kit);
                for (&point, &(_, role)) in &yard.tiles {
                    assert_eq!(point.chunk(), coord);
                    assert_eq!(site.tile(point), Some(role));
                    assert!(assigned.insert(point, role).is_none());
                }
            }
        }
        let authority: HashMap<_, _> = site
            .tiles()
            .filter(|(_, role)| {
                matches!(
                    role,
                    IndustryTile::Drive | IndustryTile::Yard | IndustryTile::Pallets
                )
            })
            .collect();
        assert_eq!(assigned, authority);
        assert!(assigned.values().any(|&role| role == IndustryTile::Pallets));
        assert!(assigned.values().any(|&role| role == IndustryTile::Drive));
    }

    #[test]
    fn dock_shutter_clears_its_central_aperture_and_pallets_stay_inside_solid_tile() {
        let kit = Kit::default();
        let skin = ShedSkin::new(IndustryKind::Warehouse, &kit);
        let timber = YardSkin::new(IndustryKind::Warehouse, &kit).timber;
        for (side, (x, z)) in SIDES.into_iter().enumerate() {
            let rotation = parcel_rotation([-x, -z]);
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                let mut closed = Batch::default();
                let mut open = Batch::default();
                skin.loading_door(&mut closed, Vec3::ZERO, side, 3.25, false, lod);
                skin.loading_door(&mut open, Vec3::ZERO, side, 3.25, true, lod);
                let leaf_in_opening = |batch: &Batch| {
                    batch.positions.chunks_exact(4).any(|face| {
                        let corners: Vec<_> = face
                            .iter()
                            .map(|p| rotation.inverse() * Vec3::from_array(*p))
                            .collect();
                        corners.iter().any(|p| p.x < -0.35)
                            && corners.iter().any(|p| p.x > 0.35)
                            && corners.iter().any(|p| p.y < 1.2)
                            && corners.iter().any(|p| p.y > 1.2)
                    })
                };
                assert!(leaf_in_opening(&closed));
                assert!(!leaf_in_opening(&open));

                let mut pallets = Batch::default();
                pallet_stack(&mut pallets, Vec3::ZERO, rotation, timber, lod, true);
                assert!(
                    pallets
                        .positions
                        .iter()
                        .all(|p| { p[0].abs() < 0.5 && p[2].abs() < 0.5 && p[1] >= -0.0001 })
                );
            }
        }
    }

    #[test]
    fn industrial_caps_join_across_lod_at_each_program_height() {
        let kit = Kit::default();
        for kind in [IndustryKind::Warehouse, IndustryKind::Fabrication] {
            let site = site(kind);
            let plan = site.plan();
            let shed = IndustrialShell::new(site, &plan, &kit);
            let wall_shell = plan.tiles.iter().copied().collect();
            let (a, b) = plan
                .tiles
                .iter()
                .find_map(|&a| {
                    [Point::new(a.x + 1, a.y), Point::new(a.x, a.y + 1)]
                        .into_iter()
                        .find(|&b| b.chunk() != a.chunk() && plan.tiles.contains(&b))
                        .map(|b| (a, b))
                })
                .unwrap();
            let mut near = Batch::default();
            let mut far = Batch::default();
            let tile = |point: Point| ShellTile {
                point,
                base: ground(point) - ground(point.chunk().origin()),
                outer: super::super::exterior_faces(&wall_shell, point),
                door: false,
            };
            shed.roof(&mut near, tile(a), Lod::Near);
            shed.roof(&mut far, tile(b), Lod::Far);
            let height = 3.25 * f32::from(plan.storeys) + 0.14;
            let adjacent = ground(b) - ground(a);
            for (point, roof, direction) in [(a, near, adjacent), (b, far, -adjacent)] {
                let along = Vec3::new(-direction.z, 0.0, direction.x);
                for end in [-0.5, 0.5] {
                    let expected =
                        tile(point).base + direction * 0.5 + along * end + Vec3::Y * height;
                    assert!(roof.positions.contains(&expected.to_array()));
                }
            }
        }
    }
}
