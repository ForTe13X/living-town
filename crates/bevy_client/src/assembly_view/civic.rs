//! Street frontage, grounds, and exposed rooms of a branch library.

#[path = "civic/park_entry.rs"]
pub(super) mod park_entry;
#[path = "civic/recreation.rs"]
mod recreation;
pub(super) use recreation::HIGH_BAY as RECREATION_HIGH_BAY;

use bevy::prelude::*;
use std::collections::HashSet;
use worldgen::{
    CivicSite, CivicTile,
    regional::{
        CIVIC_PLANTING_REGION_GENERATOR_VERSION, ParkPlant, ParkPlantKind,
        SOIL_MATERIAL_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCell, FloorPlan},
};

use super::{
    Batch, BuildingGeometry, BuildingPlan, ChunkCoord, Entry, ExteriorLevels, FLOOR, FRAC_PI_2,
    FacadeFace, FloorCellKind, ImportedFixture, Kit, Lod, ModelPlacement, PAVEMENT_HEIGHT, Point,
    RegionalFacade, Role, RoomKind, SIDES, Sandbox, Surface, Tint, WorldSource, color,
    cutaway_partition, exterior_faces, fixture, fixture_role, ground, mix_color,
    partition_door_face, tile_foundation, unit, visual_sample,
};

pub(super) const WALL_HEIGHT: f32 = 3.36;
const ROOF_TOP: f32 = WALL_HEIGHT + 0.09;
pub(super) const PORTICO_TOP: f32 = 3.04;
const TERRACE_SALT: u64 = 0x3626_f4ac_b91d_0ab3;

/// Grounds live in the same tile batches as terrain. The full site record is
/// used for edge classification while only the owning chunk emits a tile.
pub(super) struct ChunkCivic<'a> {
    origin: Point,
    sites: Vec<CivicSite>,
    planting: &'a [ParkPlant],
    managed: bool,
    fitted_soils: bool,
    fitted_turf: bool,
    palette: Palette,
}

impl<'a> ChunkCivic<'a> {
    pub(super) fn new(coord: ChunkCoord, world: &'a Sandbox, kit: &Kit) -> Self {
        Self {
            origin: coord.origin(),
            sites: world.civic_sites_in_chunk(coord),
            planting: match world.worldgen() {
                WorldSource::Region(region) => region.civic_plants_in_chunk(coord),
                WorldSource::Expedition(_) => &[],
            },
            managed: world.generation_version() >= CIVIC_PLANTING_REGION_GENERATOR_VERSION,
            fitted_soils: world.generation_version() >= SOIL_MATERIAL_REGION_GENERATOR_VERSION,
            fitted_turf: super::substrate::uses_fitted_turf(world.generation_version()),
            palette: Palette::new(kit),
        }
    }

    pub(super) fn site_for_building(&self, id: Point) -> Option<&CivicSite> {
        self.sites.iter().find(|site| site.id == id)
    }

    pub(super) fn draw_tile(
        &self,
        surface: &mut Batch,
        decor: &mut Batch,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        let Some((site, tile)) = self
            .sites
            .iter()
            .find_map(|site| site.tile(point).map(|tile| (site, tile)))
        else {
            return false;
        };
        let base = ground(point) - ground(self.origin);
        let key = visual_sample(seed ^ TERRACE_SALT, point);
        let scheme = &self.palette;
        match tile {
            CivicTile::Path => {
                let paving = base + Vec3::Y * PAVEMENT_HEIGHT;
                surface.horizontal(paving, Vec2::ONE, scheme.grout);
                let (across, depth) = relative(point, site.id, site.forward);
                if lod == Lod::Far {
                    surface.horizontal(
                        paving + Vec3::Y * 0.003,
                        Vec2::splat(0.98),
                        shade(scheme.pavers, 0.97 + unit(key) * 0.06),
                    );
                } else {
                    let turn = turn_for([-site.forward[0], -site.forward[1]]);
                    path_pavers(
                        surface,
                        paving,
                        turn,
                        shade(scheme.pavers, 0.96 + unit(key >> 3) * 0.08),
                    );
                }
                if (-4..0).contains(&depth) && across.abs() == 1 {
                    surface.horizontal(
                        paving + Vec3::Y * 0.005,
                        Vec2::splat(0.865),
                        shade(scheme.pavers, 1.05),
                    );
                }
                let outer = SIDES.map(|(x, y)| {
                    !matches!(
                        site.tile(Point::new(point.x + x, point.y + y)),
                        Some(
                            CivicTile::Path
                                | CivicTile::Room(_)
                                | CivicTile::Wall
                                | CivicTile::Door
                        )
                    )
                });
                tile_foundation(surface, paving, outer, scheme.grout);
            }
            CivicTile::Lawn => {
                let (across, _) = relative(point, site.id, site.forward);
                let stripe = if across.div_euclid(3).rem_euclid(2) == 0 {
                    1.02
                } else {
                    0.97
                };
                if self.fitted_turf {
                    surface.cut_turf(base, stripe);
                } else {
                    surface.horizontal(base, Vec2::ONE, shade(scheme.lawn, stripe));
                }
            }
            CivicTile::Planting => {
                surface.horizontal(base, Vec2::ONE, scheme.lawn);
                if self.managed {
                    let soil = base + Vec3::Y * 0.016;
                    let tint = shade(scheme.mulch, 0.94 + 0.12 * unit(key));
                    if self.fitted_soils {
                        surface.surface_top(soil, Vec2::ONE, tint, Surface::GardenMulch);
                    } else {
                        decor.horizontal(soil, Vec2::ONE, tint);
                    }
                    planting_border(decor, *site, point, base, scheme);
                    if let Ok(index) = self.planting.binary_search_by_key(&point, |plant| plant.at)
                        && self.planting[index].kind == ParkPlantKind::Shrub
                    {
                        shrub(decor, base, &self.planting[index], scheme.hedge, lod, key);
                    }
                } else {
                    planting(decor, base, scheme, lod, key);
                }
            }
            CivicTile::Wall | CivicTile::Door | CivicTile::Room(_) => {
                surface.horizontal(base + Vec3::Y * FLOOR, Vec2::ONE, scheme.lobby);
            }
        }
        true
    }
}

fn path_pavers(batch: &mut Batch, paving: Vec3, turn: usize, tint: Tint) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * turn as f32);
    let slab = if turn.is_multiple_of(2) {
        Vec2::new(0.983, 0.484)
    } else {
        Vec2::new(0.484, 0.983)
    };
    for row in [-0.25, 0.25] {
        batch.horizontal(paving + rotation * Vec3::new(0.0, 0.003, row), slab, tint);
    }
}

pub(super) fn assemble(
    plan: &BuildingPlan,
    site: &CivicSite,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    furnishings: super::Furnishings,
) -> BuildingGeometry {
    let kit = furnishings.kit;
    let footprint: HashSet<_> = plan.tiles.iter().copied().collect();
    let mut out = BuildingGeometry {
        exterior: ExteriorLevels::new(plan.storeys),
        ..Default::default()
    };
    let Some(floor) = plan
        .resolved_storeys
        .as_ref()
        .and_then(|plan| plan.floor(0))
    else {
        return out;
    };
    let palette = &Palette::new(kit);
    let wall = kit.style(Role::Wall);
    let door = kit.style(Role::Door);
    let origin = ground(coord.origin());
    let Some(mut section) = RegionalFacade::new(plan, &footprint, wall, door, world.seed()) else {
        return out;
    };
    section.skin = palette.masonry;
    let shell = LibraryShell {
        site,
        kit,
        palette,
        lod,
        imported_porch: site.is_park_fieldhouse() && furnishings.live,
    };
    if shell.imported_porch && site.id.chunk() == coord {
        out.exterior_imports.push(park_entry::porch(*site, origin));
    }
    let upper = plan
        .resolved_storeys
        .as_ref()
        .and_then(|storeys| storeys.floor(1));
    let upper_footprint = upper.map_or_else(HashSet::new, floor_mask);

    for cell in floor
        .cells
        .iter()
        .filter(|cell| cell.point.chunk() == coord)
    {
        let point = cell.point;
        let base = ground(point) - origin + Vec3::Y * FLOOR;
        let outer = exterior_faces(&footprint, point);
        if !upper_footprint.contains(&point) {
            if site.recreation_high_bay(point) {
                let edges = SIDES.map(|(dx, dy)| {
                    !site.recreation_high_bay(Point::new(point.x + dx, point.y + dy))
                });
                recreation::roof_step(out.exterior.at(1), base, point, edges, outer, palette, lod);
                shell.roof(
                    out.exterior.at(1),
                    base + Vec3::Y * recreation::HIGH_BAY,
                    edges,
                    point,
                );
            } else {
                shell.roof(out.exterior.at(1), base, outer, point);
            }
        }
        shell.grade_wall(
            &mut out.exterior.ground,
            floor,
            cell,
            base,
            outer,
            cell.kind == FloorCellKind::Door && world.door_open(point),
        );
        tile_foundation(&mut out.cutaway, base, outer, palette.plinth);

        match cell.kind {
            FloorCellKind::Wall => {
                cutaway_partition(&mut out.cutaway, floor, point, base, outer, &section);
            }
            FloorCellKind::Door => {
                let side = outer
                    .iter()
                    .position(|&edge| edge)
                    .unwrap_or_else(|| partition_door_face(floor, point));
                let entry = Entry {
                    base,
                    facing: side,
                    exterior: outer.contains(&true),
                    wall,
                    door,
                    open: world.door_open(point),
                };
                let skin = shell.door_skin(point);
                entry.draw_with_skin(&mut out.cutaway, 0.78, lod, skin);
            }
            FloorCellKind::Room(room) => match site.recreation_zone_at(point) {
                Some(zone) if furnishings.live => recreation::floor(&mut out, *site, zone, base),
                _ => room_finish(&mut out.interior, room, base, point, palette, lod),
            },
            FloorCellKind::Opening => {
                // On grade the treads occupy the floor. The upper slab has the open well.
                room_finish(
                    &mut out.interior,
                    RoomKind::Circulation,
                    base,
                    point,
                    palette,
                    lod,
                );
            }
        }
    }

    if let Some(upper) = upper {
        for cell in upper.cells.iter().filter(|c| c.point.chunk() == coord) {
            let base = ground(cell.point) - origin + Vec3::Y * (FLOOR + WALL_HEIGHT);
            let outer = exterior_faces(&upper_footprint, cell.point);
            shell.upper_wall(out.exterior.at(1), upper, cell, base, outer);
            shell.roof(out.exterior.at(2), base, outer, cell.point);
        }
    }

    if let Some(facility) = site.recreation().filter(|_| furnishings.live) {
        recreation::court(&mut out, facility, coord, lod);
    }

    // Solid props keep a matching silhouette even at wide zoom. When a kit
    // defines a model for a role, it uses the existing model/fallback contract.
    for prop in floor
        .props
        .iter()
        .filter(|prop| prop.point.chunk() == coord)
    {
        let role = fixture_role(prop.role);
        let placement = ModelPlacement {
            role,
            origin: ground(prop.point) - origin + Vec3::Y * FLOOR,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing)),
            scale: 1.0,
        };
        if furnishings.live
            && let Some(fitting) = site.recreation_fixture_at(prop.point)
        {
            recreation::fixture(&mut out, fitting, placement);
            continue;
        }
        let style = kit.style(role);
        let room = floor.cell(prop.point);
        if furnishings.place(
            &mut out.interior,
            &mut out.models,
            room,
            prop,
            placement.origin,
        ) {
            continue;
        }
        if room == Some(FloorCellKind::Room(RoomKind::Bath))
            && matches!(role, Role::Counter | Role::Chair)
        {
            washroom_fixture(
                &mut out.interior,
                placement,
                [palette.porcelain, palette.bath, palette.glass],
            );
        } else if style.model.is_some() && lod == Lod::Near {
            out.models.push(placement);
        } else if role == Role::Shelf && room == Some(FloorCellKind::Room(RoomKind::Reading)) {
            book_stack(&mut out.interior, placement, style, palette, lod);
        } else {
            fixture(&mut out.interior, placement, style);
            if role == Role::Table
                && lod != Lod::Far
                && room == Some(FloorCellKind::Room(RoomKind::Reading))
            {
                open_book(&mut out.interior, placement, style.size, palette);
            }
        }
        // `v37` Civic Library Reading Table Accents (verified <=0.30 m min_y=0 GLBs)
        if furnishings.live
            && lod == Lod::Near
            && site.recreation().is_none()
            && role == Role::Table
            && matches!(
                room,
                Some(FloorCellKind::Room(RoomKind::Reading | RoomKind::Reception))
            )
        {
            let h = (prop.point.x.wrapping_mul(73) ^ prop.point.y.wrapping_mul(137)) as u32;
            let (accent, accent_scale) = match h % 3 {
                0 => ("kits/models/parlor-reading-lamp.glb", 0.58_f32),
                1 => ("kits/models/living128-top-reading.glb", 1.05),
                _ => ("kits/models/living128-top-greenery.glb", 0.90),
            };
            let ay = crate::scene_kit::fixture_catalog::grounded_prop_y(style.size[1], accent);
            out.interior_imports.push(ImportedFixture {
                path: accent,
                pose: Transform::from_translation(
                    placement.origin + placement.rotation * Vec3::new(-0.18, ay, 0.04),
                )
                .with_rotation(placement.rotation * Quat::from_rotation_y(0.24))
                .with_scale(Vec3::splat(accent_scale)),
            });
            if h.is_multiple_of(2) {
                out.interior_imports.push(ImportedFixture {
                    path: "kits/models/pottery-mug-indigo.glb",
                    pose: Transform::from_translation(
                        placement.origin
                            + placement.rotation * Vec3::new(0.20, style.size[1], -0.08),
                    )
                    .with_rotation(placement.rotation)
                    .with_scale(Vec3::splat(0.60)),
                });
            }
        }
    }

    // `v37` Civic Library Reading Hall Rugs & Botanical Corner Greenery (zero-collision floor
    // rugs along open Reading aisles + potted ficus & citrus in opposite open corners!)
    if furnishings.live && lod == Lod::Near && site.recreation().is_none() {
        let mut open_reading: Vec<Point> = floor
            .cells
            .iter()
            .filter(|c| {
                c.point.chunk() == coord
                    && matches!(c.kind, FloorCellKind::Room(RoomKind::Reading))
                    && c.point != plan.door
                    && !floor.props.iter().any(|p| p.point == c.point)
            })
            .map(|c| c.point)
            .collect();
        open_reading.sort_by_key(|p| (p.x, p.y));
        if open_reading.len() >= 4 {
            let p = open_reading[open_reading.len() / 2];
            let rbase = ground(p) - origin + Vec3::Y * (FLOOR + 0.004);
            out.interior_imports.push(ImportedFixture {
                path: "kits/models/parlor-hearth-rug.glb",
                pose: Transform::from_translation(rbase).with_scale(Vec3::splat(2.35)),
            });
        }
        if let Some(&c_min) = open_reading.iter().min_by_key(|p| (p.x + p.y, p.x)) {
            let cbase = ground(c_min) - origin + Vec3::Y * FLOOR;
            out.interior_imports.push(ImportedFixture {
                path: "kits/models/houseplant-ficus.glb",
                pose: Transform::from_translation(cbase + Vec3::new(-0.14, 0.0, -0.14))
                    .with_scale(Vec3::splat(0.95)),
            });
        }
        if let Some(&c_max) = open_reading.iter().max_by_key(|p| (p.x + p.y, p.x)) {
            let cbase = ground(c_max) - origin + Vec3::Y * FLOOR;
            out.interior_imports.push(ImportedFixture {
                path: "kits/models/houseplant-orange.glb",
                pose: Transform::from_translation(cbase + Vec3::new(0.14, 0.0, 0.14))
                    .with_scale(Vec3::splat(1.80)),
            });
        }
    }
    out
}

fn floor_mask(floor: &FloorPlan) -> HashSet<Point> {
    floor.cells.iter().map(|cell| cell.point).collect()
}

struct LibraryShell<'a> {
    site: &'a CivicSite,
    kit: &'a Kit,
    palette: &'a Palette,
    lod: Lod,
    imported_porch: bool,
}

impl LibraryShell<'_> {
    fn roof(&self, batch: &mut Batch, base: Vec3, outer: [bool; 4], point: Point) {
        let (axis, _) = relative(point, self.site.id, self.site.forward);
        roof_tile(batch, base, outer, self.palette, self.lod, axis);
    }

    fn door_skin(&self, point: Point) -> Tint {
        if point == self.site.id || self.site.meeting_entrance == Some(point) {
            self.palette.public_door
        } else if point == self.site.staff_entrance {
            self.palette.staff_door
        } else if self.site.meeting_door == Some(point) {
            shade(self.palette.public_door, 0.80)
        } else {
            color(self.kit.style(Role::Door).color, 0.88)
        }
    }

    fn grade_wall(
        &self,
        batch: &mut Batch,
        floor: &FloorPlan,
        cell: &FloorCell,
        base: Vec3,
        outer: [bool; 4],
        open: bool,
    ) {
        let point = cell.point;
        let palette = self.palette;
        let front = turn_for(self.site.forward.map(|axis| -axis));
        let (axis, _) = relative(point, self.site.id, self.site.forward);
        let corner = outer.iter().filter(|&&edge| edge).count() > 1;
        tile_foundation(batch, base, outer, palette.plinth);
        for (side, edge) in outer.into_iter().enumerate() {
            if !edge {
                continue;
            }
            let face = facade_face(base, side);
            let front_face = side == front;
            let (dx, dy) = SIDES[side];
            let inside = floor.cell(Point::new(point.x - dx, point.y - dy));
            let display = !corner
                && (front_face
                    || matches!(
                        inside,
                        Some(FloorCellKind::Room(RoomKind::Reading | RoomKind::Meeting))
                    ));
            match cell.kind {
                FloorCellKind::Door => {
                    face.wall(batch, 2.33, ROOF_TOP, color(palette.masonry, 1.0))
                }
                FloorCellKind::Wall => facade_wall(batch, &face, palette, display, point, self.lod),
                _ => {}
            }
            if front_face && (-2..=2).contains(&axis) && !self.imported_porch {
                portico(batch, &face, palette, point == self.site.id, self.lod);
            } else if self.site.meeting_entrance == Some(point) {
                meeting_awning(batch, &face, palette, self.lod);
            } else if point == self.site.staff_entrance {
                staff_awning(batch, &face, palette);
            }
        }
        if cell.kind == FloorCellKind::Door
            && let Some(facing) = outer.into_iter().position(|edge| edge)
        {
            Entry {
                base,
                facing,
                exterior: true,
                wall: self.kit.style(Role::Wall),
                door: self.kit.style(Role::Door),
                open,
            }
            .draw_with_skin(batch, 2.33, self.lod, self.door_skin(point));
        }
    }

    fn upper_wall(
        &self,
        batch: &mut Batch,
        floor: &FloorPlan,
        cell: &FloorCell,
        base: Vec3,
        outer: [bool; 4],
    ) {
        let palette = self.palette;
        let (across, depth) = relative(cell.point, self.site.id, self.site.forward);
        let shoulder_height = ROOF_TOP - WALL_HEIGHT;
        for (side, _) in outer.into_iter().enumerate().filter(|(_, edge)| *edge) {
            let (dx, dy) = SIDES[side];
            let inside = Point::new(cell.point.x - dx, cell.point.y - dy);
            let face = facade_face(base, side);
            let masonry = mix_color(palette.masonry, [0.74, 0.69, 0.56], 0.36);
            let opening = floor.cell(inside) == Some(FloorCellKind::Room(RoomKind::Reading))
                && !floor
                    .props
                    .iter()
                    .any(|slot| slot.point == inside && slot.role == worldgen::PropRole::Shelf)
                && (across + depth).rem_euclid(3) != 0;
            if opening {
                let sash = super::Opening::new(super::Sash::Steel, 0.82, 1.74, 1.91);
                sash.wall(
                    batch,
                    &face,
                    shoulder_height,
                    ROOF_TOP,
                    masonry,
                    Surface::StripBrick,
                );
                sash.fit(
                    batch,
                    &face,
                    cell.point,
                    self.lod,
                    palette.frame,
                    palette.glass,
                );
                architecture_box(
                    batch,
                    &face,
                    Vec3::new(0., 1.025, -0.52),
                    Vec3::new(0.94, 0.078, 0.13),
                    palette.coping,
                );
            } else {
                face.wall_finish(
                    batch,
                    shoulder_height,
                    ROOF_TOP,
                    masonry,
                    Surface::StripBrick,
                );
            }
            face.panel(
                batch,
                Vec3::new(0., shoulder_height + 0.15, -0.512),
                Vec2::new(1., 0.30),
                palette.plinth,
            );
        }
    }
}

pub(super) fn support(
    batch: &mut Batch,
    site: &CivicSite,
    view: &super::StoreyView<'_>,
    kit: &Kit,
    world: &Sandbox,
) {
    let (Some(grade), Some(upper)) = (view.storeys.floor(0), view.storeys.floor(1)) else {
        return;
    };
    let ground_mask = floor_mask(grade);
    let upper_mask = floor_mask(upper);
    let origin = ground(view.building.id);
    let palette = Palette::new(kit);
    let shell = LibraryShell {
        site,
        kit,
        palette: &palette,
        lod: Lod::Mid,
        imported_porch: false,
    };
    for cell in &grade.cells {
        let base = ground(cell.point) - origin + Vec3::Y * FLOOR;
        let outer = exterior_faces(&ground_mask, cell.point);
        shell.grade_wall(
            batch,
            grade,
            cell,
            base,
            outer,
            cell.kind == FloorCellKind::Door && world.door_open(cell.point),
        );
        if !upper_mask.contains(&cell.point) {
            shell.roof(batch, base, outer, cell.point);
        }
    }
}

pub(super) fn reading_floor(
    out: &mut super::surfaces::SurfaceBatches,
    floor: &FloorPlan,
    origin: Point,
    elevation: f32,
) {
    for cell in floor.cells.iter().filter(|cell| cell.kind.walkable()) {
        let (material, tint) = match cell.kind {
            FloorCellKind::Room(RoomKind::Reading) => {
                (Surface::LibraryReadingOak, [0.97, 0.95, 0.9])
            }
            _ => (Surface::LibraryStairLinoleum, [0.92, 0.94, 0.91]),
        };
        let at = ground(cell.point) - ground(origin)
            + Vec3::Y * (elevation + super::room_floors::FINISH_HEIGHT);
        out.with(material)
            .horizontal(at, Vec2::ONE, color(tint, 1.0));
    }
}

struct Palette {
    masonry: [f32; 3],
    plinth: Tint,
    frame: Tint,
    glass: Tint,
    roof: Tint,
    coping: Tint,
    canopy: Tint,
    letters: Tint,
    public_door: Tint,
    staff_door: Tint,
    lobby: Tint,
    reading: Tint,
    meeting: Tint,
    staff: Tint,
    service: Tint,
    bath: Tint,
    porcelain: Tint,
    pavers: Tint,
    grout: Tint,
    lawn: Tint,
    mulch: Tint,
    hedge: Tint,
    timber: Tint,
    books: [Tint; 3],
}

impl Palette {
    fn new(kit: &Kit) -> Self {
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        let floor = kit.style(Role::Floor);
        let grass = kit.style(Role::Grass);
        let roof = kit.style(Role::Roof);
        Self {
            masonry: std::array::from_fn(|i| wall.color[i] * 0.56 + [0.68, 0.49, 0.38][i] * 0.44),
            plinth: mix_color(wall.accent, [0.61, 0.59, 0.53], 0.76),
            frame: mix_color(wall.accent, [0.26, 0.36, 0.37], 0.71),
            glass: mix_color(door.color, [0.27, 0.48, 0.53], 0.83),
            roof: mix_color(roof.color, [0.30, 0.34, 0.34], 0.61),
            coping: mix_color(wall.accent, [0.69, 0.67, 0.59], 0.78),
            canopy: mix_color(door.color, [0.24, 0.34, 0.38], 0.65),
            letters: color([0.92, 0.87, 0.73], 1.16),
            public_door: mix_color(door.color, [0.40, 0.61, 0.61], 0.70),
            staff_door: mix_color(door.color, [0.45, 0.36, 0.29], 0.52),
            lobby: mix_color(floor.color, [0.47, 0.52, 0.49], 0.77),
            reading: mix_color(floor.color, [0.58, 0.48, 0.37], 0.61),
            meeting: mix_color(floor.color, [0.64, 0.53, 0.37], 0.78),
            staff: mix_color(floor.color, [0.56, 0.59, 0.54], 0.70),
            service: mix_color(floor.color, [0.53, 0.51, 0.47], 0.72),
            bath: mix_color(floor.color, [0.65, 0.71, 0.68], 0.85),
            porcelain: mix_color(floor.accent, [0.86, 0.88, 0.82], 0.90),
            pavers: mix_color(kit.style(Role::Road).accent, [0.66, 0.64, 0.57], 0.82),
            grout: color([0.48, 0.47, 0.42], 0.85),
            lawn: mix_color(grass.color, [0.34, 0.50, 0.31], 0.57),
            mulch: color([0.31, 0.25, 0.18], 0.85),
            hedge: mix_color(kit.style(Role::Tree).color, [0.31, 0.46, 0.27], 0.55),
            timber: mix_color(kit.style(Role::Shelf).color, [0.51, 0.38, 0.26], 0.62),
            books: [
                mix_color(door.color, [0.38, 0.52, 0.52], 0.73),
                color([0.59, 0.31, 0.24], 0.94),
                color([0.71, 0.61, 0.40], 0.94),
            ],
        }
    }
}

fn relative(point: Point, center: Point, [dx, dy]: [i32; 2]) -> (i32, i32) {
    let x = point.x - center.x;
    let y = point.y - center.y;
    (x * dy - y * dx, x * dx + y * dy)
}

fn turn_for(direction: [i32; 2]) -> usize {
    SIDES
        .iter()
        .position(|&(x, y)| [x, y] == direction)
        .expect("cardinal civic frontage")
}

fn facade_face(base: Vec3, side: usize) -> FacadeFace {
    FacadeFace {
        base,
        rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
    }
}

fn architecture_box(batch: &mut Batch, face: &FacadeFace, at: Vec3, size: Vec3, tint: Tint) {
    batch.surface_oriented_box(
        face.base + face.rotation * at,
        size,
        face.rotation,
        tint,
        Surface::ResidentialLimestone,
    );
}

fn facade_wall(
    batch: &mut Batch,
    face: &FacadeFace,
    palette: &Palette,
    display: bool,
    point: Point,
    lod: Lod,
) {
    let tone = 0.96 + 0.09 * unit(visual_sample(0x3eed, point));
    let wall = color(palette.masonry, tone);
    if display {
        let opening = super::Opening::new(super::Sash::Shopfront, 0.89, 1.66, 1.60);
        opening.wall(batch, face, 0., ROOF_TOP, wall, super::Surface::StripBrick);
        opening.fit(batch, face, point, lod, palette.frame, palette.glass);
    } else {
        face.wall_finish(batch, 0., ROOF_TOP, wall, super::Surface::StripBrick);
    }
    face.panel(
        batch,
        Vec3::new(0., 0.20, -0.514),
        Vec2::new(1., 0.40),
        palette.plinth,
    );
}

fn roof_tile(
    batch: &mut Batch,
    base: Vec3,
    outer: [bool; 4],
    palette: &Palette,
    lod: Lod,
    axis: i32,
) {
    let deck = base + Vec3::Y * ROOF_TOP;
    batch.surface_top(deck, Vec2::ONE, palette.roof, super::Surface::Felt);
    if lod == Lod::Near && axis.rem_euclid(3) == 0 {
        batch.horizontal(
            deck + Vec3::Y * 0.005,
            Vec2::new(0.992, 0.021),
            shade(palette.roof, 0.84),
        );
    }
    for (side, _) in outer.into_iter().enumerate().filter(|(_, edge)| *edge) {
        let face = facade_face(base, side);
        architecture_box(
            batch,
            &face,
            Vec3::new(0.0, ROOF_TOP + 0.08, -0.447),
            Vec3::new(1.0, 0.27, 0.106),
            color(palette.masonry, 0.92),
        );
        architecture_box(
            batch,
            &face,
            Vec3::new(0.0, ROOF_TOP + 0.25, -0.443),
            Vec3::new(1.0, 0.08, 0.15),
            palette.coping,
        );
    }
}

fn portico(batch: &mut Batch, face: &FacadeFace, palette: &Palette, sign_owner: bool, lod: Lod) {
    architecture_box(
        batch,
        face,
        Vec3::new(0.0, PORTICO_TOP - 0.24, -1.10),
        Vec3::new(1.0, 0.48, 1.30),
        palette.canopy,
    );
    architecture_box(
        batch,
        face,
        Vec3::new(0.0, PORTICO_TOP, -1.105),
        Vec3::new(1.0, 0.06, 1.34),
        palette.coping,
    );
    if sign_owner && lod != Lod::Far {
        fascia_label(
            batch,
            face,
            &LIBRARY_LABEL,
            Vec3::new(0.0, PORTICO_TOP - 0.24, -1.754),
            0.057,
            palette.letters,
        );
    }
}

fn staff_awning(batch: &mut Batch, face: &FacadeFace, palette: &Palette) {
    architecture_box(
        batch,
        face,
        Vec3::new(0.0, 2.54, -0.70),
        Vec3::new(1.25, 0.12, 0.70),
        palette.canopy,
    );
}

fn meeting_awning(batch: &mut Batch, face: &FacadeFace, palette: &Palette, lod: Lod) {
    architecture_box(
        batch,
        face,
        Vec3::new(0.0, 2.60, -0.87),
        Vec3::new(1.74, 0.32, 0.90),
        palette.canopy,
    );
    architecture_box(
        batch,
        face,
        Vec3::new(0.0, 2.78, -0.88),
        Vec3::new(1.79, 0.05, 0.94),
        palette.coping,
    );
    if lod != Lod::Far {
        fascia_label(
            batch,
            face,
            &MEETING_LABEL,
            Vec3::new(0.0, 2.60, -1.324),
            0.036,
            palette.letters,
        );
    }
}

// Hand-drawn five-column glyphs for both public entrances.
const LIBRARY_LABEL: [[u8; 7]; 7] = [
    [16, 16, 16, 16, 16, 16, 31],
    [31, 4, 4, 4, 4, 4, 31],
    [30, 17, 17, 30, 17, 17, 30],
    [30, 17, 17, 30, 20, 18, 17],
    [14, 17, 17, 31, 17, 17, 17],
    [30, 17, 17, 30, 20, 18, 17],
    [17, 17, 10, 4, 4, 4, 4],
];

const MEETING_LABEL: [[u8; 7]; 7] = [
    [17, 27, 21, 21, 17, 17, 17],
    [31, 16, 16, 30, 16, 16, 31],
    [31, 16, 16, 30, 16, 16, 31],
    [31, 4, 4, 4, 4, 4, 4],
    [31, 4, 4, 4, 4, 4, 31],
    [17, 25, 21, 19, 17, 17, 17],
    [14, 17, 16, 23, 17, 17, 15],
];

fn fascia_label(
    batch: &mut Batch,
    face: &FacadeFace,
    text: &[[u8; 7]],
    center: Vec3,
    dot: f32,
    tint: Tint,
) {
    let half_columns = (text.len() * 6 - 2) as f32 * 0.5;
    for (letter, glyph) in text.iter().enumerate() {
        for (row, &bits) in glyph.iter().enumerate() {
            for column in 0..5 {
                if bits & (16 >> column) == 0 {
                    continue;
                }
                let x = (half_columns - (letter * 6 + column) as f32) * dot;
                let y = (3.0 - row as f32) * dot;
                face.panel(
                    batch,
                    center + Vec3::new(x, y, 0.0),
                    Vec2::splat(dot + 0.0003),
                    tint,
                );
            }
        }
    }
}

fn room_finish(
    batch: &mut Batch,
    room: RoomKind,
    base: Vec3,
    point: Point,
    palette: &Palette,
    lod: Lod,
) {
    let tint = match room {
        RoomKind::Circulation => palette.lobby,
        RoomKind::Reading => palette.reading,
        RoomKind::Meeting => palette.meeting,
        RoomKind::Staff => palette.staff,
        RoomKind::Service => palette.service,
        RoomKind::Bath => palette.bath,
        _ => palette.lobby,
    };
    let top = base + Vec3::Y * 0.002;
    batch.horizontal(top, Vec2::ONE, tint);
    if room == RoomKind::Bath && lod != Lod::Far {
        for x in [-0.25, 0.25] {
            for z in [-0.25, 0.25] {
                batch.horizontal(
                    top + Vec3::new(x, 0.003, z),
                    Vec2::splat(0.478),
                    shade(tint, 1.12),
                );
            }
        }
    } else if lod == Lod::Near && matches!(room, RoomKind::Meeting | RoomKind::Service) {
        let sample = visual_sample(0x5e71, point);
        for offset in [-0.25, 0.25] {
            let panel = top + Vec3::new(0.0, 0.003, offset);
            batch.horizontal(
                panel,
                Vec2::new(0.985, 0.483),
                shade(tint, 0.97 + unit(sample) * 0.06),
            );
        }
    }
}

/// Bathroom slots use the same solid tile ownership as the other furniture.
/// The room role supplies the sanitary fixtures for its counter and seat.
pub(super) fn washroom_fixture(
    batch: &mut Batch,
    placement: ModelPlacement,
    [enamel, basin, fitting]: [Tint; 3],
) {
    let rotation = placement.rotation;
    let at = |offset| placement.origin + rotation * offset;
    let mut piece = |x, y, z, width, height, depth, tint| {
        batch.surface_oriented_box(
            at(Vec3::new(x, y, z)),
            Vec3::new(width, height, depth),
            rotation,
            tint,
            Surface::ResidentialLimestone,
        );
    };
    if placement.role == Role::Counter {
        piece(0.0, 0.33, 0.0, 0.18, 0.66, 0.22, enamel);
        piece(0.0, 0.70, 0.0, 0.54, 0.095, 0.43, enamel);
        for end in [-0.247, 0.247] {
            piece(end, 0.765, 0.0, 0.043, 0.07, 0.43, enamel);
        }
        for end in [-0.192, 0.192] {
            piece(0.0, 0.765, end, 0.50, 0.07, 0.048, enamel);
        }
        piece(0.0, 0.755, 0.0, 0.40, 0.008, 0.29, basin);
        piece(0.0, 0.838, 0.166, 0.044, 0.11, 0.037, fitting);
        piece(0.0, 0.877, 0.118, 0.044, 0.032, 0.12, fitting);
        return;
    }
    piece(0.0, 0.19, 0.03, 0.26, 0.38, 0.37, enamel);
    piece(0.0, 0.52, 0.23, 0.37, 0.53, 0.19, enamel);
    piece(0.0, 0.80, 0.23, 0.40, 0.044, 0.21, enamel);
    let oval = |index: u8, radii: Vec2, y| {
        let theta = f32::from(index) * FRAC_PI_2 * 0.5;
        let (z, x) = theta.sin_cos();
        at(Vec3::new(radii.x * x, y, -0.11 + radii.y * z))
    };
    for i in 0..8 {
        let next = (i + 1) % 8;
        let lower = |corner| oval(corner, Vec2::new(0.14, 0.20), 0.35);
        let lip = |corner| oval(corner, Vec2::new(0.214, 0.27), 0.47);
        let opening = |corner| oval(corner, Vec2::new(0.15, 0.20), 0.467);
        batch.face([lower(i), lip(i), lip(next), lower(next)], enamel);
        batch.face([lip(i), opening(i), opening(next), lip(next)], enamel);
        batch.face([opening(i), lower(i), lower(next), opening(next)], basin);
    }
}

fn planting(batch: &mut Batch, base: Vec3, palette: &Palette, lod: Lod, seed: u64) {
    batch.surface_box(
        base + Vec3::Y * 0.06,
        Vec3::new(0.89, 0.12, 0.89),
        palette.coping,
        Surface::ResidentialLimestone,
    );
    batch.horizontal(base + Vec3::Y * 0.123, Vec2::splat(0.77), palette.mulch);
    batch.tapered(
        base + Vec3::Y * 0.12,
        Vec3::new(0.68, 0.54, 0.68),
        0.66,
        shade(palette.hedge, 0.93 + 0.14 * unit(seed)),
    );
    if lod == Lod::Near {
        batch.tapered(
            base + Vec3::new(0.06, 0.58, -0.02),
            Vec3::new(0.50, 0.23, 0.51),
            0.68,
            shade(palette.hedge, 1.10),
        );
    }
}

fn planting_border(
    batch: &mut Batch,
    site: CivicSite,
    point: Point,
    base: Vec3,
    palette: &Palette,
) {
    for (x, y) in SIDES {
        if site.tile(Point::new(point.x + x, point.y + y)) == Some(CivicTile::Planting) {
            continue;
        }
        let normal = Vec3::new(x as f32, 0.0, y as f32);
        batch.surface_box(
            base + normal * 0.46 + Vec3::Y * 0.036,
            Vec3::new(
                1.0 - 0.915 * normal.x.abs(),
                0.072,
                1.0 - 0.915 * normal.z.abs(),
            ),
            shade(palette.coping, 0.82),
            Surface::ResidentialLimestone,
        );
    }
}

pub(super) fn shrub(
    batch: &mut Batch,
    base: Vec3,
    plant: &ParkPlant,
    hedge: Tint,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let yaw = f32::from(plant.yaw) * TAU / 256.0;
    let form = plant.variant % 3;
    let tint = shade(hedge, [1.02, 1.14, 0.88][form as usize]);
    let count: u32 = match lod {
        Lod::Near => 66,
        Lod::Mid => 38,
        Lod::Far => 20,
    };
    for i in 0..count {
        let random = key.wrapping_add(u64::from(i).wrapping_mul(0x6a09_e667_f3bc_c909));
        let angle = yaw + i as f32 * 2.399_963;
        let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
        let tier = i % 5;
        let rise = 0.13 + tier as f32 * 0.166 + 0.085 * unit(random >> 12);
        let silhouette = [0.82, 0.76, 0.66, 0.52, 0.31][tier as usize];
        let reach = (0.45 + 0.55 * unit(random >> 27)) * silhouette;
        let root = base + radial * (radius * reach) + Vec3::Y * (height * rise);
        let tip = root + radial * (radius * 0.17) + Vec3::Y * (height * 0.09);
        let ridge = root.lerp(tip, 0.52) + Vec3::Y * 0.012;
        let side = Vec3::Y.cross(radial) * radius * [0.125, 0.085, 0.146][form as usize];
        let middle = root.lerp(tip, 0.52);
        let light = 0.79 + 0.19 * tier as f32 / 4.0 + 0.25 * unit(random >> 48);
        batch.face([root, middle - side, tip, ridge], shade(tint, light));
        batch.face([root, ridge, tip, middle + side], shade(tint, light * 1.12));
    }
}

pub(super) fn emit_botanical_shrub(
    batch: &mut Batch,
    base: Vec3,
    radius: f32,
    height: f32,
    hedge: Tint,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    let yaw = ((key & 0xff) as f32) * TAU / 256.0;
    let form = ((key >> 8) % 3) as usize;
    let tint = shade(hedge, [1.02, 1.12, 0.90][form]);
    let count: u32 = match lod {
        Lod::Near => 66,
        Lod::Mid => 38,
        Lod::Far => 20,
    };
    for i in 0..count {
        let random = key.wrapping_add(u64::from(i).wrapping_mul(0x6a09_e667_f3bc_c909));
        let angle = yaw + i as f32 * 2.399_963;
        let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
        let tier = i % 5;
        let rise = 0.13 + tier as f32 * 0.166 + 0.085 * unit(random >> 12);
        let silhouette = [0.82, 0.76, 0.66, 0.52, 0.31][tier as usize];
        let reach = (0.45 + 0.55 * unit(random >> 27)) * silhouette;
        let root = base + radial * (radius * reach) + Vec3::Y * (height * rise);
        let tip = root + radial * (radius * 0.18) + Vec3::Y * (height * 0.10);
        let ridge = root.lerp(tip, 0.52) + Vec3::Y * 0.014;
        let side = Vec3::Y.cross(radial) * radius * [0.130, 0.090, 0.150][form];
        let middle = root.lerp(tip, 0.52);
        let light = 0.79 + 0.19 * tier as f32 / 4.0 + 0.25 * unit(random >> 48);
        batch.face([root, middle - side, tip, ridge], shade(tint, light));
        batch.face([root, ridge, tip, middle + side], shade(tint, light * 1.12));
    }
}

fn book_stack(
    batch: &mut Batch,
    placement: ModelPlacement,
    style: &super::Style,
    palette: &Palette,
    lod: Lod,
) {
    let size = Vec3::from_array(style.size);
    let trim = color(style.accent, 0.83);
    let rot = placement.rotation;
    let base = placement.origin;
    let mut piece = |offset: Vec3, dim: Vec3, tint| {
        batch.surface_oriented_box(
            base + rot * (offset * size),
            dim * size,
            rot,
            tint,
            Surface::ResidentialLimestone,
        );
    };
    for end in [-0.46, 0.46] {
        piece(Vec3::new(end, 0.44, 0.0), Vec3::new(0.08, 0.88, 1.0), trim);
    }
    piece(
        Vec3::new(0.0, 0.44, 0.0),
        Vec3::new(0.91, 0.87, 0.14),
        palette.timber,
    );
    for height in [0.11, 0.39, 0.67, 0.88] {
        piece(
            Vec3::new(0.0, height, 0.0),
            Vec3::new(1.0, 0.064, 1.0),
            palette.timber,
        );
    }
    if lod != Lod::Far {
        for (tier, level) in [0.11, 0.39, 0.67].into_iter().enumerate() {
            for end in [-0.26, 0.26] {
                for book in 0_u8..6 {
                    let x = -0.37 + f32::from(book) * 0.128;
                    let h = if book % 2 == 0 { 0.14 } else { 0.17 };
                    let tint = palette.books[(tier + usize::from(book)) % 3];
                    piece(
                        Vec3::new(x, level + 0.032 + h * 0.5, end),
                        Vec3::new(0.100, h, 0.34),
                        tint,
                    );
                }
            }
        }
    }
}

fn open_book(batch: &mut Batch, placement: ModelPlacement, size: [f32; 3], palette: &Palette) {
    let x = size[0] * 0.17;
    let top = size[1] + 0.016;
    let rotation = placement.rotation;
    for half in [-1.0, 1.0] {
        batch.surface_oriented_box(
            placement.origin + rotation * Vec3::new(x + half * 0.062, top, 0.10),
            Vec3::new(0.116, 0.030, 0.17),
            rotation * Quat::from_rotation_z(-half * 0.14),
            palette.letters,
            Surface::ResidentialLimestone,
        );
    }
}

fn shade(tint: Tint, strength: f32) -> Tint {
    [
        tint[0] * strength,
        tint[1] * strength,
        tint[2] * strength,
        tint[3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_courses_preserve_thin_joints_on_every_frontage() {
        for turn in 0..4 {
            let mut mesh = Batch::default();
            path_pavers(&mut mesh, Vec3::ZERO, turn, [1.0; 4]);
            let across = if turn.is_multiple_of(2) { 0 } else { 2 };
            let depth = 2 - across;
            let intervals: Vec<_> = mesh
                .positions
                .chunks_exact(4)
                .map(|course| {
                    let (lo, hi) = course.iter().map(|vertex| vertex[across]).fold(
                        (f32::INFINITY, f32::NEG_INFINITY),
                        |(lo, hi), coordinate| (lo.min(coordinate), hi.max(coordinate)),
                    );
                    assert!((hi - lo - 0.983).abs() < 0.0001);
                    course.iter().map(|vertex| vertex[depth]).fold(
                        (f32::INFINITY, f32::NEG_INFINITY),
                        |(lo, hi), coordinate| (lo.min(coordinate), hi.max(coordinate)),
                    )
                })
                .collect();
            let near = intervals[0].0.min(intervals[1].0);
            let far = intervals[0].1.max(intervals[1].1);
            let joint = intervals[0].0.max(intervals[1].0) - intervals[0].1.min(intervals[1].1);
            assert!((near + 0.492).abs() < 0.0001);
            assert!((far - 0.492).abs() < 0.0001);
            assert!((joint - 0.016).abs() < 0.0001);
        }
    }
}
