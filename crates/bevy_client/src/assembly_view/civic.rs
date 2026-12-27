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
                if lod != Lod::Far {
                    path_edge_kerbs(decor, paving, outer, scheme, key);
                }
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
                    } else if lod != Lod::Far && key.is_multiple_of(2) {
                        let palette = match (key >> 5) % 3 {
                            0 => BloomPalette::HydrangeaBlue,
                            1 => BloomPalette::HydrangeaViolet,
                            _ => BloomPalette::Lavender,
                        };
                        emit_hydrangea_cluster(
                            decor,
                            base + Vec3::Y * 0.018,
                            0.38,
                            0.48,
                            palette,
                            lod,
                            key ^ 0x4859_4452,
                        );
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

/// Crisp flush warm-limestone & terracotta-clay kerb edging stones framing civic path-to-lawn edges.
fn path_edge_kerbs(batch: &mut Batch, paving: Vec3, outer: [bool; 4], palette: &Palette, key: u64) {
    let kerb_stone = shade(palette.coping, 1.06);
    let accent_brick = color([0.66, 0.44, 0.34], 0.94 + 0.10 * unit(key >> 7));
    for (side, &is_edge) in outer.iter().enumerate() {
        if !is_edge {
            continue;
        }
        let (dx, dz) = SIDES[side];
        let along_x = dx == 0;
        let edge_center = paving + Vec3::new(dx as f32 * 0.445, 0.006, dz as f32 * 0.445);
        for seg in [-0.25_f32, 0.25_f32] {
            let offset = if along_x {
                Vec3::new(seg, 0.0, 0.0)
            } else {
                Vec3::new(0.0, 0.0, seg)
            };
            let size = if along_x {
                Vec3::new(0.475, 0.014, 0.095)
            } else {
                Vec3::new(0.095, 0.014, 0.475)
            };
            let tint = if (seg > 0.0) ^ ((key >> 4) & 1 == 0) {
                kerb_stone
            } else {
                accent_brick
            };
            let surf = if (seg > 0.0) ^ ((key >> 4) & 1 == 0) {
                Surface::ParkSetts
            } else {
                Surface::CornerClaySetts
            };
            batch.surface_box(edge_center + offset, size, tint, surf);
        }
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

/// Flowering perennial bloom palette for Green Microdistrict / LINDEN courtyard borders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BloomPalette {
    /// Vibrant periwinkle-cobalt hydrangea globes (signature Ziyakaev courtyard motif).
    HydrangeaBlue,
    /// Deep lavender-violet hydrangea domes with pale lilac highlights.
    HydrangeaViolet,
    /// Slender aromatic violet-purple lavender spikes above silvery-sage foliage.
    Lavender,
    /// Soft blush-rose & ivory perennial spirea / ornamental border blooms.
    BlushBlossom,
}

/// Ornamental accent courtyard canopy tree species mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlossomTreeMode {
    /// Layered sunlit emerald-olive courtyard linden / hornbeam canopy over dark forked trunks.
    LindenCanopy,
    /// Soft pink-blush sakura / ornamental magnolia canopy mixed with spring shoots.
    PinkCherry,
}

#[inline]
fn emit_folded_leaf(
    batch: &mut Batch,
    root: Vec3,
    tip: Vec3,
    side_vec: Vec3,
    ridge_lift: f32,
    tint_left: Tint,
    tint_right: Tint,
    surface: Surface,
) {
    let middle = root.lerp(tip, 0.52);
    let ridge = middle + Vec3::Y * ridge_lift;
    batch.surface_face([root, middle - side_vec, tip, ridge], tint_left, surface);
    batch.surface_face([root, ridge, tip, middle + side_vec], tint_right, surface);
}

#[inline]
fn emit_ovate_foliage_sprig(
    batch: &mut Batch,
    root: Vec3,
    tip: Vec3,
    side_vec: Vec3,
    camber_lift: f32,
    tint_left: Tint,
    tint_right: Tint,
    surface: Surface,
) {
    // Broad rounded-ovate foliage/blossom cluster blade (blunt rounded shoulder & tip instead of
    // spiky origami diamond points) so canopies billow organically at 3-15 m playable distance.
    let axis = tip - root;
    let base_l = root - side_vec * 0.24;
    let base_r = root + side_vec * 0.24;
    let shoulder = root + axis * 0.48 + Vec3::Y * camber_lift;
    let tip_mid = tip + Vec3::Y * (camber_lift * 0.42);
    let sh_l = shoulder - side_vec * 1.04 - Vec3::Y * (camber_lift * 0.35);
    let sh_r = shoulder + side_vec * 1.04 - Vec3::Y * (camber_lift * 0.35);
    let tip_l = root + axis * 0.88 - side_vec * 0.56 + Vec3::Y * (camber_lift * 0.12);
    let tip_r = root + axis * 0.88 + side_vec * 0.56 + Vec3::Y * (camber_lift * 0.12);
    // Left half-blade (base->outer shoulder->outer rounded tip->center ridge)
    batch.surface_face([base_l, sh_l, tip_l, shoulder], tint_left, surface);
    // Right half-blade
    batch.surface_face([base_r, shoulder, tip_r, sh_r], tint_right, surface);
    // Crown rounded cap closing the broad ovate tip cleanly
    batch.surface_face(
        [shoulder, tip_l, tip_mid, tip_r],
        shade(tint_right, 1.04),
        surface,
    );
}

#[inline]
fn eval_cubic_bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// Emit a ruffled, organically-lobed multi-floret hydrangea umbel on neutral matte
/// `Surface::ClinicalPlaster` (keeping strictly outward normals on every quad).
#[inline]
fn emit_floret_dome(
    batch: &mut Batch,
    center: Vec3,
    radius: f32,
    height: f32,
    core_tint: Tint,
    mid_tint: Tint,
    tip_tint: Tint,
    petals: u32,
    phase: f32,
) {
    use std::f32::consts::TAU;
    // Render petals on neutral bright matte `Surface::ClinicalPlaster` (linear ~0.76, roughness 0.90)
    // so periwinkle-blue, violet-lilac, and cream-blush hydrangea globes keep crisp botanical hue
    // instead of multiplying against dark-green turf albedo.
    let surf = Surface::ClinicalPlaster;
    let r_lo = radius * 0.70;
    let y_lo = -height * 0.08;
    let r0 = radius * 0.96;
    let y0 = height * 0.18;
    let r1 = radius * 0.82;
    let y1 = height * 0.58;
    let r2 = radius * 0.44;
    let y2 = height * 0.88;
    let r3 = radius * 0.10;
    let y3 = height * 1.00;

    let emit_cruciform_floret = |batch: &mut Batch,
                                 floret_center: Vec3,
                                 n_out: Vec3,
                                 size: f32,
                                 twist: f32,
                                 tint_a: Tint,
                                 tint_b: Tint| {
        let up_ref = if n_out.y.abs() > 0.92 {
            Vec3::X
        } else {
            Vec3::Y
        };
        let t_u0 = up_ref.cross(n_out).normalize_or(Vec3::X);
        let t_v0 = n_out.cross(t_u0).normalize_or(Vec3::Z);
        let (st, ct) = twist.sin_cos();
        let u = t_u0 * ct + t_v0 * st;
        let v = -t_u0 * st + t_v0 * ct;
        // Verify `(q1 - q0) x (q2 - q0)` points strictly along `+n_out` (`v x u = -n_out`, so `u x v = +n_out`).
        // With `q0 = c - u*hw - v*hl`, `q1 = c + u*hw - v*hl`, `q2 = c + u*hw + v*hl`, `q3 = c - u*hw + v*hl`:
        // `(q1 - q0) x (q2 - q0) = (+u) x (+v) = +n_out`!
        let hw = size * 0.42;
        let hl = size * 0.96;
        // First petal pair (along `v`)
        batch.surface_face(
            [
                floret_center - u * hw - v * hl,
                floret_center + u * hw - v * hl,
                floret_center + u * hw + v * hl,
                floret_center - u * hw + v * hl,
            ],
            tint_a,
            surf,
        );
        // Orthogonal second petal pair (along `u`, stepped 2 mm proud so zero coplanar Z-fighting!)
        let c2 = floret_center + n_out * (size * 0.08).max(0.002);
        batch.surface_face(
            [
                c2 - u * hl - v * hw,
                c2 + u * hl - v * hw,
                c2 + u * hl + v * hw,
                c2 - u * hl + v * hw,
            ],
            tint_b,
            surf,
        );
    };

    for p in 0..petals {
        let a0 = phase + (p as f32) * TAU / petals as f32;
        let a1 = phase + (p as f32 + 1.0) * TAU / petals as f32;
        let am = 0.5 * (a0 + a1);
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let (sm, cm) = am.sin_cos();

        // Dual-harmonic organic lobing breaks smooth sphere regularity into ruffled mophead buds.
        let r_j0 = 0.90
            + 0.14 * (0.5 + 0.5 * (a0 * 3.0 + phase).sin())
            + 0.08 * (0.5 + 0.5 * (a0 * 5.0 - phase * 1.7).cos());
        let r_j1 = 0.90
            + 0.14 * (0.5 + 0.5 * (a1 * 3.0 + phase).sin())
            + 0.08 * (0.5 + 0.5 * (a1 * 5.0 - phase * 1.7).cos());

        let lo0 = center + Vec3::new(c0 * r_lo * r_j0, y_lo, s0 * r_lo * r_j0);
        let lo1 = center + Vec3::new(c1 * r_lo * r_j1, y_lo, s1 * r_lo * r_j1);
        let p0 = center + Vec3::new(c0 * r0 * r_j0, y0, s0 * r0 * r_j0);
        let p1 = center + Vec3::new(c1 * r0 * r_j1, y0, s1 * r0 * r_j1);
        let m0 = center + Vec3::new(c0 * r1 * r_j0, y1, s0 * r1 * r_j0);
        let m1 = center + Vec3::new(c1 * r1 * r_j1, y1, s1 * r1 * r_j1);
        let u0 = center + Vec3::new(c0 * r2, y2, s0 * r2);
        let u1 = center + Vec3::new(c1 * r2, y2, s1 * r2);
        let a_pt0 = center + Vec3::new(c0 * r3, y3, s0 * r3);
        let a_pt1 = center + Vec3::new(c1 * r3, y3, s1 * r3);

        let sun_bias = 0.84 + 0.26 * (0.5 + 0.5 * (am - 0.65).cos());
        let floret_var = 0.88 + 0.22 * (0.5 + 0.5 * (p as f32 * 2.37 + phase).cos());

        // Shaded inner sepal core catching deep foliage bounce.
        batch.surface_face(
            [p0, p1, lo1, lo0],
            shade(core_tint, 0.78 * floret_var),
            surf,
        );
        batch.surface_face(
            [p0, m0, m1, p1],
            shade(mid_tint, sun_bias * 0.88 * floret_var),
            surf,
        );
        batch.surface_face(
            [m0, u0, u1, m1],
            shade(mid_tint, sun_bias * 0.96 * floret_var),
            surf,
        );
        batch.surface_face(
            [u0, a_pt0, a_pt1, u1],
            shade(tip_tint, (sun_bias * 1.02).min(1.14)),
            surf,
        );

        // Multi-floret 4-sepal botanical rosettes protruding organically across shoulder & crown.
        let rad = Vec3::new(cm, 0.0, sm);
        let shoulder_dir = (rad * 0.86 + Vec3::Y * 0.51).normalize();
        let shoulder_pos = center
            + Vec3::new(
                cm * radius * (0.94 + 0.08 * (p as f32 * 1.9).sin()),
                height * (0.44 + 0.10 * (p as f32 * 2.7 + phase).cos()),
                sm * radius * (0.94 + 0.08 * (p as f32 * 1.9).sin()),
            );
        let chroma_shift = 0.90 + 0.22 * (0.5 + 0.5 * (p as f32 * 3.1 + phase).sin());
        let fl_tint_a = if p % 3 == 0 {
            shade(tip_tint, (sun_bias * chroma_shift).min(1.18))
        } else {
            shade(mid_tint, sun_bias * chroma_shift)
        };
        let fl_tint_b = if p % 2 == 0 {
            shade(tip_tint, (sun_bias * 1.04).min(1.18))
        } else {
            shade(core_tint, sun_bias * 1.12)
        };
        emit_cruciform_floret(
            batch,
            shoulder_pos,
            shoulder_dir,
            (radius * 0.34).clamp(0.020, 0.056),
            phase + p as f32 * 0.72,
            fl_tint_a,
            fl_tint_b,
        );

        // Upper-crown staggered floret rosettes breaking the dome silhouette into true umbel clusters.
        if p % 2 == 0 {
            let crown_a = am + 0.32;
            let (cs, cc) = crown_a.sin_cos();
            let crown_dir = (Vec3::new(cc, 0.0, cs) * 0.44 + Vec3::Y * 0.90).normalize();
            let crown_pos = center
                + Vec3::new(
                    cc * radius * 0.48,
                    height * (0.92 + 0.08 * (p as f32 * 1.7).cos()),
                    cs * radius * 0.48,
                );
            emit_cruciform_floret(
                batch,
                crown_pos,
                crown_dir,
                (radius * 0.31).clamp(0.018, 0.050),
                phase + p as f32 * 1.15 + 0.4,
                shade(tip_tint, (sun_bias * 1.06).min(1.20)),
                shade(mid_tint, (sun_bias * 1.02).min(1.14)),
            );
        }
    }
}

/// Emit a smooth `sides`-sided tapered curved cylindrical branch chain with parallel-transported
/// orthonormal rings and subtle bark-furrow shading modulation (zero square elbows or chopped ends).
#[allow(clippy::too_many_arguments)]
fn emit_tapered_branch_chain(
    batch: &mut Batch,
    points: &[Vec3],
    radii: &[f32],
    sides: usize,
    tint_start: Tint,
    tint_end: Tint,
    surface: Surface,
    close_tip: bool,
) {
    use std::f32::consts::TAU;
    if points.len() < 2 || points.len() != radii.len() || sides < 3 {
        return;
    }
    let n = points.len();
    let mut dirs = Vec::with_capacity(n);
    for i in 0..n {
        let d = if i == 0 {
            (points[1] - points[0]).normalize_or(Vec3::Y)
        } else if i + 1 == n {
            (points[n - 1] - points[n - 2]).normalize_or(Vec3::Y)
        } else {
            let d0 = (points[i] - points[i - 1]).normalize_or(Vec3::Y);
            let d1 = (points[i + 1] - points[i]).normalize_or(Vec3::Y);
            (d0 + d1).normalize_or(d1)
        };
        dirs.push(d);
    }

    let mut u = dirs[0].any_orthonormal_vector();
    let mut v = dirs[0].cross(u).normalize_or(Vec3::X);
    let build_ring = |center: Vec3, r: f32, u: Vec3, v: Vec3| -> Vec<Vec3> {
        (0..sides)
            .map(|k| {
                let a = (k as f32) * TAU / sides as f32;
                center + (u * a.cos() + v * a.sin()) * r
            })
            .collect()
    };

    let mut prev_ring = build_ring(points[0], radii[0], u, v);
    let mut prev_u = u;
    let mut prev_v = v;

    for seg in 0..(n - 1) {
        let rot = Quat::from_rotation_arc(dirs[seg], dirs[seg + 1]);
        let next_u_raw = rot * prev_u;
        u = (next_u_raw - dirs[seg + 1] * next_u_raw.dot(dirs[seg + 1]))
            .normalize_or(dirs[seg + 1].any_orthonormal_vector());
        v = dirs[seg + 1].cross(u).normalize_or(Vec3::X);
        let next_ring = build_ring(points[seg + 1], radii[seg + 1], u, v);

        let t = (seg as f32 + 0.5) / (n - 1) as f32;
        let seg_tint = [
            tint_start[0] + (tint_end[0] - tint_start[0]) * t,
            tint_start[1] + (tint_end[1] - tint_start[1]) * t,
            tint_start[2] + (tint_end[2] - tint_start[2]) * t,
            1.0,
        ];
        for k in 0..sides {
            let next = (k + 1) % sides;
            let am = (k as f32 + 0.5) * TAU / sides as f32;
            let rad = prev_u * am.cos() + prev_v * am.sin();
            let sun = 0.78 + 0.34 * (0.5 + 0.5 * (rad.x * 0.62 + rad.y * 0.42 + rad.z * 0.66));
            // Subtle longitudinal bark furrow tonal variation strongest near the lower trunk.
            let furrow =
                1.0 - (1.0 - t * 0.65) * 0.12 * (0.5 + 0.5 * (am * 3.0 + seg as f32 * 0.55).sin());
            // Outward CCW winding: (bot[next]-bot[k]) x (top[next]-bot[k]) = (+tangent) x (+axis) = +radial.
            batch.surface_face(
                [prev_ring[k], prev_ring[next], next_ring[next], next_ring[k]],
                shade(seg_tint, sun * furrow),
                surface,
            );
        }

        prev_ring = next_ring;
        prev_u = u;
        prev_v = v;
    }

    if close_tip {
        let tip_c = points[n - 1] + dirs[n - 1] * (radii[n - 1] * 1.15);
        let cap_ring = build_ring(tip_c, (radii[n - 1] * 0.16).max(0.002), prev_u, prev_v);
        for k in 0..sides {
            let next = (k + 1) % sides;
            batch.surface_face(
                [prev_ring[k], prev_ring[next], cap_ring[next], cap_ring[k]],
                shade(tint_end, 1.05),
                surface,
            );
        }
    }
}

/// Emit a lush, airy volumetric inner canopy rosette composed strictly of overlapping shaded
/// ovate botanical leaf/blossom sprays (zero chunky faceted polyhedral spheres at close distance).
#[allow(clippy::too_many_arguments)]
fn emit_billowing_canopy_cloud(
    batch: &mut Batch,
    center: Vec3,
    radius_xz: f32,
    radius_y: f32,
    tint_under: Tint,
    tint_mid: Tint,
    tint_top: Tint,
    sectors: u32,
    surface: Surface,
    key: u64,
) {
    use std::f32::consts::TAU;
    let sprig_count = (sectors.saturating_mul(2)).clamp(10, 22);
    let phase = unit(key) * TAU;
    for i in 0..sprig_count {
        let h = key.wrapping_add(u64::from(i).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let az = phase + (i as f32) * 2.399_963 + (unit(h) - 0.5) * 0.42;
        let elev = -0.44 + 1.18 * unit(h >> 8);
        let (se, ce) = elev.sin_cos();
        let (sa, ca) = az.sin_cos();
        let dir = Vec3::new(ca * ce, se, sa * ce).normalize_or(Vec3::Y);
        let core_r = 0.14 + 0.36 * unit(h >> 16);
        let root = center
            + Vec3::new(
                ca * ce * radius_xz * core_r,
                se * radius_y * core_r,
                sa * ce * radius_xz * core_r,
            );
        let leaf_len = (radius_xz * (0.68 + 0.40 * unit(h >> 24))).clamp(0.14, 0.38);
        let tip = root + dir * leaf_len;
        let roll = (unit(h >> 32) - 0.5) * 1.15;
        let up_ref = if dir.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let base_side = dir.cross(up_ref).normalize_or(Vec3::X);
        let side = (Quat::from_axis_angle(dir, roll) * base_side)
            * (leaf_len * (0.48 + 0.16 * unit(h >> 40)));
        let sun = 0.5 + 0.5 * (dir.x * 0.55 + dir.y * 0.65 + dir.z * 0.52);
        let (c_left, c_right) = if elev < -0.05 {
            (
                shade(tint_under, 0.80 + 0.18 * sun),
                shade(tint_mid, 0.86 + 0.16 * sun),
            )
        } else if elev > 0.32 && sun > 0.52 {
            (
                shade(tint_mid, 0.94 + 0.14 * sun),
                shade(tint_top, 0.98 + 0.14 * unit(h >> 48)),
            )
        } else {
            (
                shade(tint_under, 0.88 + 0.16 * sun),
                shade(tint_mid, 0.96 + 0.14 * sun),
            )
        };
        emit_ovate_foliage_sprig(
            batch,
            root,
            tip,
            side,
            (leaf_len * 0.14).clamp(0.012, 0.028),
            c_left,
            c_right,
            surface,
        );
    }
}

/// Emit a lush billowing 3D-tilted rounded botanical foliage/blossom cluster anchored around
/// a bough or twig tip using broad rounded-ovate leaf fans (zero spiky origami diamond shards).
#[allow(clippy::too_many_arguments)]
fn emit_canopy_tuft_cluster(
    batch: &mut Batch,
    center: Vec3,
    outward: Vec3,
    tuft_r: f32,
    sprigs: u32,
    tint_shadow: Tint,
    tint_mid: Tint,
    tint_lit: Tint,
    surface: Surface,
    key: u64,
) {
    use std::f32::consts::TAU;
    let out_dir = outward.normalize_or(Vec3::Y);
    for i in 0..sprigs {
        let h = key.wrapping_add(u64::from(i).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let az = (i as f32) * 2.399_963 + unit(h) * TAU;
        let elev = -0.36 + 1.06 * unit(h >> 8);
        let (se, ce) = elev.sin_cos();
        let (sa, ca) = az.sin_cos();
        let dir = (Vec3::new(ca * ce, se, sa * ce) * 0.80 + out_dir * 0.20).normalize_or(Vec3::Y);
        let root_off = dir * (tuft_r * (0.04 + 0.34 * unit(h >> 16)));
        let leaf_len = tuft_r * (0.78 + 0.44 * unit(h >> 24));
        let root = center + root_off;
        let tip = root + dir * leaf_len;
        let roll = (unit(h >> 32) - 0.5) * 1.05;
        let up_ref = if dir.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let base_side = dir.cross(up_ref).normalize_or(Vec3::X);
        let side = (Quat::from_axis_angle(dir, roll) * base_side)
            * (leaf_len * (0.52 + 0.18 * unit(h >> 40)));
        let sun = 0.5 + 0.5 * (dir.x * 0.55 + dir.y * 0.65 + dir.z * 0.52);
        let (c_left, c_right) = if elev < 0.04 {
            (
                shade(tint_shadow, 0.86 + 0.18 * sun),
                shade(tint_mid, 0.92 + 0.14 * sun),
            )
        } else if sun > 0.54 {
            (
                shade(tint_mid, 0.96 + 0.14 * sun),
                shade(tint_lit, 0.98 + 0.14 * unit(h >> 48)),
            )
        } else {
            (
                shade(tint_mid, 0.88 + 0.18 * sun),
                shade(tint_mid, 1.04 + 0.14 * sun),
            )
        };
        emit_ovate_foliage_sprig(
            batch,
            root,
            tip,
            side,
            (leaf_len * 0.14).clamp(0.012, 0.028),
            c_left,
            c_right,
            surface,
        );
    }
}

fn planting(batch: &mut Batch, base: Vec3, palette: &Palette, lod: Lod, seed: u64) {
    batch.surface_box(
        base + Vec3::Y * 0.06,
        Vec3::new(0.89, 0.12, 0.89),
        palette.coping,
        Surface::ResidentialLimestone,
    );
    batch.surface_top(
        base + Vec3::Y * 0.123,
        Vec2::splat(0.77),
        palette.mulch,
        Surface::GardenMulch,
    );
    emit_botanical_shrub(
        batch,
        base + Vec3::Y * 0.12,
        0.38,
        0.56,
        palette.hedge,
        lod,
        seed ^ 0x504C_4E54,
    );
}

fn planting_border(
    batch: &mut Batch,
    site: CivicSite,
    point: Point,
    base: Vec3,
    palette: &Palette,
) {
    let dark_reveal = color([0.19, 0.21, 0.24], 1.0);
    for (x, y) in SIDES {
        if site.tile(Point::new(point.x + x, point.y + y)) == Some(CivicTile::Planting) {
            continue;
        }
        let normal = Vec3::new(x as f32, 0.0, y as f32);
        let sx = 1.0 - 0.915 * normal.x.abs();
        let sz = 1.0 - 0.915 * normal.z.abs();
        batch.surface_box(
            base + normal * 0.46 + Vec3::Y * 0.036,
            Vec3::new(sx, 0.072, sz),
            shade(palette.coping, 0.92),
            Surface::ParkSetts,
        );
        batch.surface_box(
            base + normal * 0.455 + Vec3::Y * 0.079,
            Vec3::new(sx * 0.98, 0.016, sz * 0.98),
            dark_reveal,
            Surface::TowerDressedStone,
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
    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let form_key = key ^ (u64::from(plant.yaw) & 0xff) ^ (u64::from(plant.variant % 3) << 8);
    emit_botanical_shrub(batch, base, radius, height, hedge, lod, form_key);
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
    let tint = shade(hedge, [1.06, 1.18, 0.94][form]);
    let bark = color([0.28, 0.21, 0.15], 1.0);

    // 1. Woody branching skeleton tucked inside the lower-to-mid canopy so peering between leaves
    //    reveals crisp architectural bark structure and deep interior contrast.
    let branches: u32 = match lod {
        Lod::Near => 5,
        Lod::Mid => 3,
        Lod::Far => 0,
    };
    for b in 0..branches {
        let br = key.wrapping_add(u64::from(b).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let ang = yaw + b as f32 * (TAU / branches as f32) + (unit(br >> 5) - 0.5) * 0.45;
        let out = Vec3::new(ang.cos(), 0.0, ang.sin());
        let thick = (radius * 0.055)
            .clamp(0.012, 0.038)
            .min(radius * 0.12)
            .min(height * 0.12);
        let foot = base + Vec3::Y * (thick * 0.72);
        let tip_pos = base
            + out * (radius * (0.30 + 0.16 * unit(br >> 13)))
            + Vec3::Y * (height * (0.44 + 0.18 * unit(br >> 21)));
        let stalk = tip_pos - foot;
        let len = stalk.length().max(0.02);
        let dir = stalk / len;
        batch.surface_oriented_box(
            foot.lerp(tip_pos, 0.5),
            Vec3::new(thick, len, thick),
            Quat::from_rotation_arc(Vec3::Y, dir),
            bark,
            Surface::GroundedBark,
        );
    }

    // 2. Layered 5-tier high-frequency botanical leaf rosettes on PBR `Surface::CutTurf`,
    //    strictly bounded inside the signed `(radius, height)` envelope at every LOD.
    let count: u32 = match lod {
        Lod::Near => 84,
        Lod::Mid => 46,
        Lod::Far => 22,
    };
    let sun_crown_accent = color([0.46, 0.68, 0.30], 1.0);
    let leaf_ridge_lift = (height * 0.025).min(0.016);
    for i in 0..count {
        let random = key.wrapping_add(u64::from(i).wrapping_mul(0x6a09_e667_f3bc_c909));
        let angle = yaw + i as f32 * 2.399_963;
        let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
        let tier = i % 5;
        let tier_f = tier as f32 / 4.0;
        let rise = 0.08 + tier as f32 * 0.155 + 0.065 * unit(random >> 12);
        let silhouette = [0.68, 0.62, 0.54, 0.42, 0.28][tier as usize];
        let reach = (0.28 + 0.68 * unit(random >> 27)) * silhouette;
        let root = base + radial * (radius * reach) + Vec3::Y * (height * rise);
        let out_span = radius * (0.16 + 0.08 * unit(random >> 35));
        let pitch_lift = height * (0.04 + 0.08 * tier_f + 0.04 * unit(random >> 41));
        let tip = root + radial * out_span + Vec3::Y * pitch_lift;
        let side = Vec3::Y.cross(radial) * radius * [0.135, 0.098, 0.156][form];
        let sun_dir = 0.5 + 0.5 * (angle - 0.65).cos();
        let light = 0.68 + 0.36 * tier_f + 0.24 * sun_dir + 0.14 * unit(random >> 48);
        let base_leaf = if tier >= 3 && unit(random >> 52) > 0.55 {
            [
                tint[0] * 0.65 + sun_crown_accent[0] * 0.35,
                tint[1] * 0.65 + sun_crown_accent[1] * 0.35,
                tint[2] * 0.65 + sun_crown_accent[2] * 0.35,
                1.0,
            ]
        } else {
            tint
        };
        emit_folded_leaf(
            batch,
            root,
            tip,
            side,
            leaf_ridge_lift,
            shade(base_leaf, light * 0.92),
            shade(base_leaf, light * 1.16),
            Surface::CutTurf,
        );
    }

    // 3. Deterministic subtle perennial blossom buds on ~35% of shrubs (`Near`/`Mid` LOD).
    if lod != Lod::Far && key.is_multiple_of(3) {
        let buds: u32 = if lod == Lod::Near { 5 } else { 3 };
        let (core, mid, tip_c) = match (key >> 11) % 3 {
            0 => (
                color([0.28, 0.36, 0.72], 1.0),
                color([0.46, 0.54, 0.94], 1.0),
                color([0.74, 0.78, 0.98], 1.0),
            ),
            1 => (
                color([0.62, 0.42, 0.54], 1.0),
                color([0.88, 0.68, 0.78], 1.0),
                color([0.97, 0.88, 0.92], 1.0),
            ),
            _ => (
                color([0.74, 0.72, 0.60], 1.0),
                color([0.92, 0.90, 0.80], 1.0),
                color([0.98, 0.96, 0.90], 1.0),
            ),
        };
        for b in 0..buds {
            let bh = key.wrapping_add(u64::from(b).wrapping_mul(0x517c_c1b7_2722_0a95));
            let a = yaw + b as f32 * 2.399_963 + 0.4;
            let br = (radius * (0.12 + 0.04 * unit(bh >> 22)))
                .min(height * 0.14)
                .min(0.14);
            let rr = (radius - br * 1.55).max(0.0) * (0.30 + 0.55 * unit(bh >> 6));
            let ry = (height - br * 1.40).max(height * 0.45) * (0.68 + 0.25 * unit(bh >> 14));
            let c = base + Vec3::new(a.cos() * rr, ry, a.sin() * rr);
            emit_floret_dome(batch, c, br, br * 0.78, core, mid, tip_c, 5, a);
        }
    }
}

/// Emit a lush Danis Ziyakaev-style massed blue-violet hydrangea, lavender, or cream-blush
/// perennial flowering cluster pairing deep glossy emerald `Surface::CutTurf` foliage understory
/// with crisp multi-height `Surface::ClinicalPlaster` floral mopheads (`0` untextured materials).
pub(super) fn emit_hydrangea_cluster(
    batch: &mut Batch,
    base: Vec3,
    radius: f32,
    height: f32,
    palette: BloomPalette,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    let yaw = ((key & 0xff) as f32) * TAU / 256.0;
    // Calibrated for `Surface::CutTurf`'s dark-green texture albedo (~linear 0.13, 0.17, 0.06) so
    // foliage reads as lush glossy emerald understory rather than crushed black shadows.
    let foliage_base = match palette {
        BloomPalette::Lavender => color([0.56, 0.74, 0.62], 1.0),
        BloomPalette::BlushBlossom => color([0.46, 0.70, 0.42], 1.0),
        BloomPalette::HydrangeaBlue | BloomPalette::HydrangeaViolet => {
            color([0.42, 0.66, 0.38], 1.0)
        }
    };
    let foliage_hi = match palette {
        BloomPalette::Lavender => color([0.76, 0.90, 0.78], 1.0),
        BloomPalette::BlushBlossom => color([0.70, 0.92, 0.56], 1.0),
        BloomPalette::HydrangeaBlue | BloomPalette::HydrangeaViolet => {
            color([0.66, 0.90, 0.52], 1.0)
        }
    };

    // 1. Lush broad-leaf glossy emerald mound & scalloped collar framing the hydrangea umbels.
    let leaves: u32 = match lod {
        Lod::Near => 68,
        Lod::Mid => 34,
        Lod::Far => 16,
    };
    for i in 0..leaves {
        let h = key.wrapping_add(u64::from(i).wrapping_mul(0x6a09_e667_f3bc_c909));
        let ang = yaw + i as f32 * 2.399_963;
        let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
        let tier = i % 5;
        let tf = tier as f32 / 4.0;
        let r_reach = radius * (0.20 + 0.72 * unit(h >> 9)) * (1.0 - 0.24 * tf);
        let rise = height * (0.05 + 0.17 * tier as f32 + 0.06 * unit(h >> 17));
        let root = base + radial * r_reach + Vec3::Y * rise;
        let out_span = radius * (0.28 + 0.10 * unit(h >> 21));
        let tip = root + radial * out_span + Vec3::Y * (height * (0.05 + 0.12 * tf));
        let side = Vec3::Y.cross(radial)
            * (radius
                * if palette == BloomPalette::Lavender {
                    0.075
                } else {
                    0.225
                });
        let mix_t = 0.22 + 0.68 * tf * unit(h >> 25);
        let leaf_c = [
            foliage_base[0] + (foliage_hi[0] - foliage_base[0]) * mix_t,
            foliage_base[1] + (foliage_hi[1] - foliage_base[1]) * mix_t,
            foliage_base[2] + (foliage_hi[2] - foliage_base[2]) * mix_t,
            1.0,
        ];
        if palette == BloomPalette::Lavender {
            emit_folded_leaf(
                batch,
                root,
                tip,
                side,
                0.014,
                shade(leaf_c, 0.84 + 0.20 * tf),
                shade(leaf_c, 1.06 + 0.18 * tf),
                Surface::CutTurf,
            );
        } else {
            // Broad ovate hydrangea collar leaves cradle the flowering umbels naturally.
            emit_ovate_foliage_sprig(
                batch,
                root,
                tip,
                side,
                0.018,
                shade(leaf_c, 0.80 + 0.22 * tf),
                shade(leaf_c, 1.06 + 0.18 * tf),
                Surface::CutTurf,
            );
        }
    }

    // 2. Sculpted floral umbels (dense multi-height hydrangea mopheads) or aromatic lavender spikes.
    if palette == BloomPalette::Lavender {
        let spikes: u32 = match lod {
            Lod::Near => 22,
            Lod::Mid => 12,
            Lod::Far => 6,
        };
        let stalk_c = color([0.62, 0.80, 0.66], 1.0);
        let bloom_lo = color([0.42, 0.28, 0.82], 1.0);
        let bloom_hi = color([0.74, 0.58, 0.98], 1.0);
        for s in 0..spikes {
            let sh = key.wrapping_add(u64::from(s).wrapping_mul(0x94d0_49bb_1331_11eb));
            let ang = yaw + s as f32 * 2.399_963;
            let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
            let rr = radius * (0.10 + 0.72 * unit(sh >> 7));
            let stem_root = base + radial * rr + Vec3::Y * (height * 0.24);
            let lean = radial * (radius * (0.12 + 0.20 * unit(sh >> 15)));
            let stem_mid = stem_root + lean * 0.52 + Vec3::Y * (height * 0.42);
            let stem_upper = stem_root + lean * 0.78 + Vec3::Y * (height * 0.66);
            let stem_tip = stem_root + lean + Vec3::Y * (height * (0.86 + 0.26 * unit(sh >> 23)));
            let side = Vec3::Y.cross(radial) * 0.026;
            emit_folded_leaf(
                batch,
                stem_root,
                stem_mid,
                side * 0.75,
                0.008,
                stalk_c,
                shade(stalk_c, 1.12),
                Surface::CutTurf,
            );
            // Two-tier violet flower whorl on neutral matte `ClinicalPlaster` for luminous lavender hue!
            emit_folded_leaf(
                batch,
                stem_mid,
                stem_upper,
                side * 1.55,
                0.015,
                bloom_lo,
                shade(bloom_hi, 0.94),
                Surface::ClinicalPlaster,
            );
            emit_folded_leaf(
                batch,
                stem_upper,
                stem_tip,
                side * 1.25,
                0.014,
                shade(bloom_lo, 1.08),
                bloom_hi,
                Surface::ClinicalPlaster,
            );
        }
        return;
    }

    let blue_set = (
        color([0.20, 0.28, 0.74], 1.0),
        color([0.38, 0.50, 0.96], 1.0),
        color([0.74, 0.82, 1.00], 1.0),
    );
    let cobalt_set = (
        color([0.16, 0.24, 0.68], 1.0),
        color([0.32, 0.44, 0.90], 1.0),
        color([0.64, 0.76, 0.98], 1.0),
    );
    let violet_set = (
        color([0.32, 0.22, 0.72], 1.0),
        color([0.56, 0.42, 0.94], 1.0),
        color([0.84, 0.74, 1.00], 1.0),
    );
    let blush_set = (
        color([0.74, 0.50, 0.60], 1.0),
        color([0.95, 0.78, 0.84], 1.0),
        color([1.00, 0.94, 0.92], 1.0),
    );
    let (primary_set, secondary_set, accent_set) = match palette {
        BloomPalette::HydrangeaBlue => (blue_set, cobalt_set, violet_set),
        BloomPalette::HydrangeaViolet => (violet_set, blue_set, blush_set),
        BloomPalette::BlushBlossom => (blush_set, violet_set, blue_set),
        BloomPalette::Lavender => unreachable!(),
    };

    // Dense interlocking multi-scale botanical umbel clusters (`hero crown`, `mid mass`, `cascading skirt`
    // + smaller tucked satellite buds) with organic soil-pH chromatic variation.
    let domes: u32 = match lod {
        Lod::Near => 17,
        Lod::Mid => 9,
        Lod::Far => 5,
    };
    let petals: u32 = if lod == Lod::Near { 6 } else { 5 };
    for d in 0..domes {
        let dh = key.wrapping_add(u64::from(d).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let ang = yaw + d as f32 * 2.399_963 + (unit(dh >> 3) - 0.5) * 0.28;
        let (ring, y_frac, size_bias) = if d < 3 {
            (
                0.06 + 0.16 * unit(dh >> 6),
                0.80 + 0.16 * unit(dh >> 14),
                1.04,
            )
        } else if d < 10 {
            (
                0.26 + 0.34 * unit(dh >> 6),
                0.56 + 0.24 * unit(dh >> 14),
                0.92,
            )
        } else {
            (
                0.44 + 0.38 * unit(dh >> 6),
                0.38 + 0.22 * unit(dh >> 14),
                0.76,
            )
        };
        let center = base
            + Vec3::new(
                ang.cos() * (radius * ring),
                height * y_frac,
                ang.sin() * (radius * ring),
            );
        let dome_r = (radius * (0.19 + 0.09 * unit(dh >> 22)) * size_bias).clamp(0.064, 0.170);
        let dome_h = dome_r * (0.76 + 0.24 * unit(dh >> 30));
        let hue_var = 0.88 + 0.22 * unit(dh >> 38);
        // Natural hydrangea soil-pH chroma variation across neighboring mopheads.
        let (core, mid, tip_c) = match d % 6 {
            0 | 1 => primary_set,
            2 | 3 => secondary_set,
            4 => accent_set,
            _ => blush_set,
        };
        emit_floret_dome(
            batch,
            center,
            dome_r,
            dome_h,
            shade(core, hue_var),
            shade(mid, hue_var),
            shade(tip_c, hue_var),
            petals,
            ang + TAU * unit(dh >> 44),
        );
    }
}

/// High-frequency arching ornamental sedge / fountain-grass tuft for circular tree-island planters
/// and crisp lawn-to-paver border transitions (`Surface::CutTurf`).
pub(super) fn emit_ornamental_grass_tuft(
    batch: &mut Batch,
    base: Vec3,
    radius: f32,
    height: f32,
    tint: Tint,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    let blades: u32 = match lod {
        Lod::Near => 22,
        Lod::Mid => 12,
        Lod::Far => 6,
    };
    let yaw = ((key & 0xff) as f32) * TAU / 256.0;
    for b in 0..blades {
        let bh = key.wrapping_add(u64::from(b).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let ang = yaw + b as f32 * 2.399_963 + (unit(bh >> 4) - 0.5) * 0.25;
        let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
        let side = Vec3::Y.cross(radial) * (radius * 0.075).clamp(0.012, 0.032);
        let r0 = radius * (0.06 + 0.42 * unit(bh >> 11));
        let h_b = height * (0.68 + 0.46 * unit(bh >> 19));
        let reach = radius * (0.58 + 0.48 * unit(bh >> 27));
        let root = base + radial * r0;
        let arch = root + radial * (reach * 0.58) + Vec3::Y * (h_b * 0.84);
        let tip = root + radial * reach + Vec3::Y * (h_b * 0.62);
        let root_c = shade(tint, 0.74 + 0.14 * unit(bh >> 34));
        let mid_c = shade(tint, 1.00 + 0.16 * unit(bh >> 40));
        let tip_c = shade(tint, 1.18 + 0.14 * unit(bh >> 46));
        // Lower ascending blade segment + upper arching tip segment (all `+Y` upward normals).
        emit_folded_leaf(
            batch,
            root,
            arch,
            side,
            0.010,
            root_c,
            mid_c,
            Surface::CutTurf,
        );
        emit_folded_leaf(
            batch,
            arch,
            tip,
            side * 0.58,
            0.008,
            mid_c,
            tip_c,
            Surface::CutTurf,
        );
    }
}

/// Sculpted multi-stemmed courtyard ornamental tree (for reflecting-basin circular tree islands
/// and blossoming microdistrict accent canopies). Uses smooth multi-segment cubic-Bezier curved
/// `Surface::GroundedBark` trunks (with root flare and darker furrowed bark gradient), gracefully
/// arching forked boughs & twigs, deep shaded inner canopy massing, and lush billowing multi-scale
/// rounded-ovate foliage & cherry-blossom clusters (`Surface::CutTurf` + `Surface::ClinicalPlaster`).
pub(super) fn emit_blossom_canopy_tree(
    batch: &mut Batch,
    base: Vec3,
    trunk_h: f32,
    crown_r: f32,
    mode: BlossomTreeMode,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    // Rich dark furrowed bark tonal gradient calibrated for `Surface::GroundedBark` (linear ~0.45):
    // deep charcoal-umber / dark mahogany-cherry at root collar transitioning to warmer weathered twigs.
    let (bark_base, bark_mid, bark_upper) = match mode {
        BlossomTreeMode::LindenCanopy => (
            color([0.19, 0.15, 0.12], 1.0),
            color([0.28, 0.23, 0.19], 1.0),
            color([0.38, 0.32, 0.26], 1.0),
        ),
        BlossomTreeMode::PinkCherry => (
            color([0.22, 0.14, 0.14], 1.0),
            color([0.33, 0.22, 0.21], 1.0),
            color([0.44, 0.32, 0.30], 1.0),
        ),
    };
    let yaw = ((key & 0xff) as f32) * TAU / 256.0;
    let trunk_sides: usize = match lod {
        Lod::Near => 12,
        Lod::Mid => 9,
        Lod::Far => 6,
    };
    let limb_sides: usize = match lod {
        Lod::Near => 8,
        Lod::Mid => 6,
        Lod::Far => 5,
    };
    let trunk_steps: usize = match lod {
        Lod::Near => 6,
        Lod::Mid => 4,
        Lod::Far => 3,
    };
    let limb_steps: usize = match lod {
        Lod::Near => 4,
        Lod::Mid => 3,
        Lod::Far => 2,
    };

    // Collect deep inner-canopy volume anchors & outer billowing twig-cluster anchors.
    let mut inner_clouds: Vec<(Vec3, f32, f32, u64)> = Vec::new();
    let mut tuft_anchors: Vec<(Vec3, Vec3, f32, u64)> = Vec::new();

    // 1. Organic gently curving multi-stemmed trunks with subtle root buttress flare,
    //    forking smoothly into arching scaffold boughs and fine secondary twigs.
    let stems: u32 = match lod {
        Lod::Near => 3,
        Lod::Mid => 2,
        Lod::Far => 1,
    };
    for s in 0..stems {
        let sh = key.wrapping_add(u64::from(s).wrapping_mul(0x517c_c1b7_2722_0a95));
        let ang = yaw + s as f32 * 2.12 + (unit(sh >> 3) - 0.5) * 0.28;
        let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
        let side_t = Vec3::new(-ang.sin(), 0.0, ang.cos());
        let (r0, r_top, h_mul, lean_mul) = match s {
            0 => (0.092_f32, 0.040, 1.00, 0.19),
            1 => (0.072, 0.030, 0.88, 0.28),
            _ => (0.058, 0.023, 0.74, 0.34),
        };
        let stem_h = trunk_h * h_mul;
        let s_curve = (unit(sh >> 9) - 0.5) * 0.18;
        let c0 = base + radial * (0.035 + 0.045 * s as f32);
        let c1 =
            c0 + radial * (lean_mul * 0.32) + side_t * (s_curve * 1.15) + Vec3::Y * (stem_h * 0.34);
        let c2 =
            c0 + radial * (lean_mul * 0.92) - side_t * (s_curve * 0.65) + Vec3::Y * (stem_h * 0.68);
        let fork = c0 + radial * (lean_mul * 1.26) + Vec3::Y * (stem_h * 0.94);

        let mut trunk_pts = Vec::with_capacity(trunk_steps + 1);
        let mut trunk_rads = Vec::with_capacity(trunk_steps + 1);
        for step in 0..=trunk_steps {
            let t = step as f32 / trunk_steps as f32;
            trunk_pts.push(eval_cubic_bezier(c0, c1, c2, fork, t));
            // Smooth root buttress flare over bottom 18% of trunk height.
            let flare = 1.0 + 0.40 * (1.0 - (t / 0.22).min(1.0)).powi(2);
            let r_lin = r0 + (r_top - r0) * t.powf(0.86);
            trunk_rads.push(r_lin * flare);
        }

        emit_tapered_branch_chain(
            batch,
            &trunk_pts,
            &trunk_rads,
            trunk_sides,
            bark_base,
            bark_mid,
            Surface::GroundedBark,
            false,
        );

        let mid_fork = trunk_pts[(trunk_steps * 2) / 3];
        inner_clouds.push((
            fork + Vec3::Y * (crown_r * 0.22),
            crown_r * 0.34,
            crown_r * 0.25,
            sh ^ 0xA001,
        ));

        // Primary organically arching forked scaffold boughs.
        let limbs: u32 = match lod {
            Lod::Near => {
                if s == 0 {
                    5
                } else {
                    4
                }
            }
            Lod::Mid => 3,
            Lod::Far => 2,
        };
        for l in 0..limbs {
            let lh = sh.wrapping_add(u64::from(l).wrapping_mul(0x6a09_e667_f3bc_c909));
            let lang = ang
                + (l as f32 - (limbs as f32 - 1.0) * 0.5) * (TAU / limbs as f32 * 0.88)
                + (unit(lh >> 6) - 0.5) * 0.34;
            let lrad = Vec3::new(lang.cos(), 0.0, lang.sin());
            let lside = Vec3::new(-lang.sin(), 0.0, lang.cos());
            let limb_start = if s == 0 && l == 0 { mid_fork } else { fork };
            let reach = crown_r * (0.58 + 0.36 * unit(lh >> 12)) * if s == 2 { 0.84 } else { 1.0 };
            let rise = crown_r
                * (0.38 + 0.44 * unit(lh >> 20))
                * if l == 0 && s == 0 { 0.72 } else { 1.0 };
            let arch_sway = (unit(lh >> 28) - 0.5) * crown_r * 0.18;
            let b1 = limb_start
                + lrad * (reach * 0.30)
                + lside * (arch_sway * 0.5)
                + Vec3::Y * (rise * 0.54);
            let b2 =
                limb_start + lrad * (reach * 0.72) + lside * arch_sway + Vec3::Y * (rise * 0.94);
            // Slight graceful spread / gentle gravity ease at outer bough tips.
            let limb_tip =
                limb_start + lrad * reach + lside * (arch_sway * 0.7) + Vec3::Y * (rise * 0.92);
            let lr0 = (r_top * 0.76).clamp(0.017, 0.036);
            let lr_end = (lr0 * 0.28).max(0.007);

            let mut limb_pts = Vec::with_capacity(limb_steps + 1);
            let mut limb_rads = Vec::with_capacity(limb_steps + 1);
            for step in 0..=limb_steps {
                let t = step as f32 / limb_steps as f32;
                limb_pts.push(eval_cubic_bezier(limb_start, b1, b2, limb_tip, t));
                limb_rads.push(lr0 + (lr_end - lr0) * t);
            }

            emit_tapered_branch_chain(
                batch,
                &limb_pts,
                &limb_rads,
                limb_sides,
                bark_mid,
                bark_upper,
                Surface::GroundedBark,
                true,
            );

            let limb_mid = limb_pts[limb_steps / 2];
            let out_v = (limb_tip - limb_start).normalize_or(Vec3::Y);
            // Layered shaded inner foliage pocket hugging the mid-bough + lush outer cluster at tip.
            inner_clouds.push((
                limb_mid.lerp(limb_tip, 0.42) + Vec3::Y * (crown_r * 0.06),
                crown_r * (0.24 + 0.06 * unit(lh >> 34)),
                crown_r * (0.18 + 0.05 * unit(lh >> 40)),
                lh ^ 0xB002,
            ));
            tuft_anchors.push((limb_tip, out_v, crown_r * 0.24, lh ^ 0x1111));
            tuft_anchors.push((
                limb_mid.lerp(limb_tip, 0.48),
                (out_v + Vec3::Y * 0.48).normalize_or(Vec3::Y),
                crown_r * 0.21,
                lh ^ 0x2222,
            ));

            // Fine forked secondary twigs arching outward & upward from each scaffold bough (`Near`/`Mid`).
            let twig_count: u32 = match lod {
                Lod::Near => 3,
                Lod::Mid => 1,
                Lod::Far => 0,
            };
            for tw in 0..twig_count {
                let th = lh.wrapping_add(u64::from(tw).wrapping_mul(0x94d0_49bb_1331_11eb));
                let tang =
                    lang + match tw {
                        0 => -0.68,
                        1 => 0.68,
                        _ => (unit(th >> 2) - 0.5) * 0.52,
                    } + (unit(th >> 5) - 0.5) * 0.22;
                let trad = Vec3::new(tang.cos(), 0.0, tang.sin());
                let tw_root = match tw {
                    0 => limb_mid,
                    1 => limb_mid.lerp(limb_tip, 0.48),
                    _ => limb_mid.lerp(limb_tip, 0.72),
                };
                let tw_len = crown_r * (0.26 + 0.18 * unit(th >> 13));
                let tw_rise = crown_r * (0.12 + 0.22 * unit(th >> 21));
                let tw_mid = tw_root + trad * (tw_len * 0.52) + Vec3::Y * (tw_rise * 0.72);
                let tw_tip = tw_root + trad * tw_len + Vec3::Y * tw_rise;
                emit_tapered_branch_chain(
                    batch,
                    &[tw_root, tw_mid, tw_tip],
                    &[(lr0 * 0.48).max(0.009), 0.007, 0.004],
                    6,
                    bark_mid,
                    bark_upper,
                    Surface::GroundedBark,
                    true,
                );
                let tw_out = (tw_tip - tw_root).normalize_or(Vec3::Y);
                tuft_anchors.push((tw_tip, tw_out, crown_r * 0.205, th ^ 0x3333));
            }
        }
    }

    // Add layered crown-dome volume & sunlit terminal shoot anchors to build full architectural silhouette.
    let crown_extras: u32 = match lod {
        Lod::Near => 14,
        Lod::Mid => 8,
        Lod::Far => 5,
    };
    let crown_y0 = base.y + trunk_h * 0.90;
    for e in 0..crown_extras {
        let eh = key.wrapping_add(u64::from(e).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let ang = yaw + e as f32 * 2.399_963;
        let rr = crown_r * (0.14 + 0.64 * unit(eh >> 6));
        let ey = crown_y0 + crown_r * (0.28 + 0.72 * unit(eh >> 14));
        let pos = Vec3::new(base.x + ang.cos() * rr, ey, base.z + ang.sin() * rr);
        let out = Vec3::new(ang.cos() * 0.62, 0.78, ang.sin() * 0.62).normalize();
        tuft_anchors.push((
            pos,
            out,
            crown_r * (0.20 + 0.06 * unit(eh >> 22)),
            eh ^ 0x4444,
        ));
        if e % 2 == 0 {
            inner_clouds.push((
                pos - Vec3::Y * (crown_r * 0.06),
                crown_r * (0.23 + 0.06 * unit(eh >> 30)),
                crown_r * (0.17 + 0.04 * unit(eh >> 36)),
                eh ^ 0xC003,
            ));
        }
    }

    // 2. Deep shaded inner canopy massing + lush billowing multi-scale outer foliage/blossom sprays.
    let cloud_sectors: u32 = match lod {
        Lod::Near => 6,
        Lod::Mid => 5,
        Lod::Far => 4,
    };
    let sprigs_per_tuft: u32 = match lod {
        Lod::Near => 10,
        Lod::Mid => 7,
        Lod::Far => 5,
    };
    match mode {
        BlossomTreeMode::LindenCanopy => {
            // Deep shaded emerald understory clouds (`CutTurf`) + layered sunlit linden leaf fans
            // (`CutTurf` & `ClinicalPlaster`) + subtle sunlit cream-gold linden flower bracts.
            let turf_deep = color([0.34, 0.56, 0.28], 1.0);
            let turf_mid = color([0.56, 0.80, 0.40], 1.0);
            let turf_lit = color([0.78, 0.96, 0.54], 1.0);
            let lime_shadow = color([0.24, 0.44, 0.16], 1.0);
            let lime_mid = color([0.40, 0.64, 0.22], 1.0);
            let lime_lit = color([0.62, 0.82, 0.30], 1.0);
            let blossom_cream = color([0.92, 0.91, 0.70], 1.0);

            for &(c_pos, rx, ry, ch) in &inner_clouds {
                emit_billowing_canopy_cloud(
                    batch,
                    c_pos,
                    rx,
                    ry,
                    turf_deep,
                    turf_mid,
                    turf_lit,
                    cloud_sectors,
                    Surface::CutTurf,
                    ch,
                );
            }

            for (ti, &(pos, out, tuft_r, th)) in tuft_anchors.iter().enumerate() {
                let high_sun = pos.y > base.y + trunk_h * 1.02;
                if ti % 3 == 0 {
                    emit_canopy_tuft_cluster(
                        batch,
                        pos,
                        out,
                        tuft_r * 1.04,
                        sprigs_per_tuft,
                        turf_deep,
                        turf_mid,
                        turf_lit,
                        Surface::CutTurf,
                        th,
                    );
                } else {
                    emit_canopy_tuft_cluster(
                        batch,
                        pos,
                        out,
                        tuft_r * 0.96,
                        sprigs_per_tuft,
                        lime_shadow,
                        lime_mid,
                        if high_sun && ti % 5 == 1 {
                            blossom_cream
                        } else {
                            lime_lit
                        },
                        Surface::ClinicalPlaster,
                        th,
                    );
                }
            }
        }
        BlossomTreeMode::PinkCherry => {
            // Deep shaded rose-mauve inner sakura clouds + billowing shell-pink & sunlit blush
            // petal clusters (`ClinicalPlaster`) interwoven with fresh emerald spring shoots (`CutTurf`).
            let rose_deep = color([0.56, 0.32, 0.44], 1.0);
            let pink_shadow = color([0.74, 0.46, 0.58], 1.0);
            let pink_mid = color([0.95, 0.72, 0.82], 1.0);
            let pink_lit = color([1.00, 0.90, 0.95], 1.0);
            let shoot_dark = color([0.40, 0.64, 0.32], 1.0);
            let shoot_mid = color([0.62, 0.84, 0.44], 1.0);
            let shoot_lit = color([0.82, 0.95, 0.54], 1.0);

            for (ci, &(c_pos, rx, ry, ch)) in inner_clouds.iter().enumerate() {
                if ci % 5 == 4 {
                    emit_billowing_canopy_cloud(
                        batch,
                        c_pos,
                        rx * 0.84,
                        ry * 0.82,
                        shoot_dark,
                        shoot_mid,
                        shoot_lit,
                        cloud_sectors,
                        Surface::CutTurf,
                        ch,
                    );
                } else {
                    emit_billowing_canopy_cloud(
                        batch,
                        c_pos,
                        rx,
                        ry,
                        rose_deep,
                        pink_shadow,
                        pink_mid,
                        cloud_sectors,
                        Surface::ClinicalPlaster,
                        ch,
                    );
                }
            }

            for (ti, &(pos, out, tuft_r, th)) in tuft_anchors.iter().enumerate() {
                if ti % 5 == 4 {
                    emit_canopy_tuft_cluster(
                        batch,
                        pos,
                        out,
                        tuft_r * 0.88,
                        sprigs_per_tuft.saturating_sub(2).max(4),
                        shoot_dark,
                        shoot_mid,
                        shoot_lit,
                        Surface::CutTurf,
                        th,
                    );
                } else {
                    emit_canopy_tuft_cluster(
                        batch,
                        pos,
                        out,
                        tuft_r * 0.98,
                        sprigs_per_tuft,
                        pink_shadow,
                        pink_mid,
                        pink_lit,
                        Surface::ClinicalPlaster,
                        th,
                    );
                }
                // Ruffled cherry-blossom rosette clusters nestled through the flowering boughs.
                if lod == Lod::Near && ti % 2 == 0 {
                    let bud_r = (tuft_r * 0.36).clamp(0.055, 0.095);
                    emit_floret_dome(
                        batch,
                        pos + out * (tuft_r * 0.22),
                        bud_r,
                        bud_r * 0.78,
                        rose_deep,
                        pink_mid,
                        pink_lit,
                        5,
                        unit(th >> 7) * TAU,
                    );
                }
            }
        }
    }
}

/// Geometric attachment mode for [`emit_climbing_ivy_vines`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum IvyClimbMode {
    /// Spiral/meander around a vertical architectural post/column of half-width/radius `radius`
    /// starting at `base` and ascending `height` metres.
    Column { radius: f32, height: f32 },
    /// Meander across a vertical masonry/planter retaining wall face whose outward normal is
    /// `outward` (unit XZ vector), spanning `width` horizontally and `height` vertically from
    /// `base` (centered horizontally along the wall span, `base.y` at bottom of the climb).
    WallFace {
        outward: Vec3,
        width: f32,
        height: f32,
    },
    /// Trail and drape organically along a horizontal pergola header/lintel beam between `base`
    /// and `base + span`, hugging `half_thickness` outside the `outward` beam face with short
    /// overhead leaf tendrils that keep pedestrian headroom unobstructed.
    LintelBeam {
        span: Vec3,
        outward: Vec3,
        half_thickness: f32,
    },
}

/// Emit organic meandering woody climbing ivy vines (`Surface::GroundedBark`) ascending a
/// vertical post/column, hugging a retaining wall/planter face, or trailing along a pergola
/// lintel beam, adorned with dense layered overlapping heart/ovate ivy leaf sprays
/// (`Surface::CutTurf`: deep-shaded inner leaves, sunlit warm emerald outer tips, and subtle
/// autumn bronze-crimson edge accents controlled by `autumn_shift in 0.0..=1.0`, using
/// [`emit_ovate_foliage_sprig`] with zero blocky polyhedra and `G6`-clean textured surfaces).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_climbing_ivy_vines(
    batch: &mut Batch,
    base: Vec3,
    mode: IvyClimbMode,
    vine_strands: u32,
    autumn_shift: f32,
    lod: Lod,
    key: u64,
) {
    use std::f32::consts::TAU;

    let strands = match lod {
        Lod::Near => vine_strands.clamp(1, 6),
        Lod::Mid => vine_strands.clamp(1, 4),
        Lod::Far => vine_strands.clamp(1, 2),
    };
    let autumn = autumn_shift.clamp(0.0, 1.0);
    let bark_root = color([0.21, 0.16, 0.11], 1.0);
    let bark_tip = color([0.34, 0.27, 0.19], 1.0);

    // Calibrated for `Surface::CutTurf` dark-green albedo (~linear 0.13, 0.17, 0.06):
    // deep shaded inner cushion leaves + sunlit warm emerald outer tips + autumn bronze-crimson accents.
    let ivy_deep = color([0.30, 0.52, 0.26], 1.0);
    let ivy_mid = color([0.48, 0.75, 0.34], 1.0);
    let ivy_sunlit = color([0.70, 0.92, 0.44], 1.0);
    let ivy_bronze = color([0.92, 0.56, 0.22], 1.0);
    let ivy_crimson = color([0.92, 0.30, 0.19], 1.0);

    let blend_tint = |a: Tint, b: Tint, t: f32| -> Tint {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            1.0,
        ]
    };

    let stem_sides: usize = match lod {
        Lod::Near => 6,
        Lod::Mid => 5,
        Lod::Far => 4,
    };

    // Emit one shingled heart/ovate ivy leaf spray anchored at `stem_pt` facing outward along `outward`.
    let emit_ivy_leaf_spray = |batch: &mut Batch,
                               stem_pt: Vec3,
                               outward: Vec3,
                               tangent: Vec3,
                               leaf_scale: f32,
                               is_outer: bool,
                               tip_bias: f32,
                               lh: u64| {
        let out_n = outward.normalize_or(Vec3::Z);
        let tan_n = tangent.normalize_or(Vec3::X);
        let side_sign = if (lh & 1) == 0 { 1.0_f32 } else { -1.0_f32 };
        let fan_spread = side_sign * (0.28 + 0.56 * unit(lh >> 4));
        let droop = if is_outer {
            0.52 + 0.28 * unit(lh >> 10)
        } else {
            0.38 + 0.24 * unit(lh >> 10)
        };
        let reach_out = if is_outer {
            0.46 + 0.26 * unit(lh >> 16)
        } else {
            0.22 + 0.16 * unit(lh >> 16)
        };
        let dir = (tan_n * fan_spread + out_n * reach_out - Vec3::Y * droop).normalize_or(out_n);
        let desired_normal = (out_n * 0.78 + Vec3::Y * 0.62).normalize_or(Vec3::Y);
        let roll = (unit(lh >> 22) - 0.5) * 0.42;
        let base_side = desired_normal
            .cross(dir)
            .try_normalize()
            .unwrap_or_else(|| dir.any_orthonormal_vector());
        let leaf_len = leaf_scale * (0.82 + 0.42 * unit(lh >> 28));
        let leaf_half_w = leaf_len * (0.56 + 0.14 * unit(lh >> 34));
        let side_vec = (Quat::from_axis_angle(dir, roll) * base_side) * leaf_half_w;
        let root_off = out_n * if is_outer { 0.016 } else { 0.005 }
            + tan_n * ((unit(lh >> 40) - 0.5) * leaf_len * 0.32);
        let root = stem_pt + root_off;
        let tip = root + dir * leaf_len;

        let sun = 0.5 + 0.5 * (out_n.x * 0.52 + 0.58 + out_n.z * 0.52);
        let (mut c_left, mut c_right) = if is_outer {
            (
                shade(ivy_mid, 0.92 + 0.16 * sun),
                shade(ivy_sunlit, 0.94 + 0.14 * unit(lh >> 46)),
            )
        } else {
            (
                shade(ivy_deep, 0.80 + 0.18 * sun),
                shade(ivy_mid, 0.84 + 0.16 * sun),
            )
        };

        // Subtle autumn bronze-crimson edge accents preferentially kissing outer & terminal leaves.
        if autumn > 0.01 && is_outer {
            let edge_roll = unit(lh >> 50);
            let accent_prob = autumn * (0.30 + 0.45 * tip_bias);
            if edge_roll < accent_prob {
                let accent = if (lh >> 56).is_multiple_of(3) {
                    ivy_crimson
                } else {
                    ivy_bronze
                };
                let strength = (0.45 + 0.55 * autumn).clamp(0.0, 1.0);
                c_left = blend_tint(c_left, shade(accent, 0.86), strength * 0.72);
                c_right = blend_tint(c_right, accent, strength);
            }
        }

        emit_ovate_foliage_sprig(
            batch,
            root,
            tip,
            side_vec,
            (leaf_len * 0.12).clamp(0.007, 0.018),
            c_left,
            c_right,
            Surface::CutTurf,
        );
    };

    match mode {
        IvyClimbMode::Column { radius, height } => {
            if height <= 0.10 || radius <= 0.01 {
                return;
            }
            let steps: usize = match lod {
                Lod::Near => ((height * 6.5).round() as usize).clamp(10, 20),
                Lod::Mid => ((height * 4.2).round() as usize).clamp(7, 13),
                Lod::Far => 5,
            };
            let leaves_per_step: u32 = match lod {
                Lod::Near => 3,
                Lod::Mid => 2,
                Lod::Far => 1,
            };
            let base_phase = unit(key) * TAU;
            for s in 0..strands {
                let sh = key.wrapping_add(u64::from(s).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let start_ang =
                    base_phase + (s as f32) * (TAU / strands as f32) + (unit(sh >> 3) - 0.5) * 0.45;
                let spin_dir = if (s & 1) == 0 { 1.0_f32 } else { -1.0_f32 };
                let turns = (0.82 + 0.56 * unit(sh >> 9)) * (height / 2.2).clamp(0.6, 1.5);
                let climb_h = height * (0.86 + 0.14 * unit(sh >> 15));
                let y_start = 0.02 + 0.07 * unit(sh >> 21);

                let mut pts = Vec::with_capacity(steps + 1);
                let mut rads = Vec::with_capacity(steps + 1);
                let mut outs = Vec::with_capacity(steps + 1);
                let mut tans = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let meander = 0.24 * (t * TAU * 1.5 + unit(sh >> 27) * TAU).sin();
                    let ang = start_ang + spin_dir * (t * turns * TAU + meander);
                    let (sa, ca) = ang.sin_cos();
                    let hug_r = radius + 0.014 + 0.007 * (t * TAU * 2.0 + s as f32).sin().abs();
                    let y = y_start + (climb_h - y_start) * t;
                    let p = base + Vec3::new(ca * hug_r, y, sa * hug_r);
                    pts.push(p);
                    rads.push(0.0145 * (1.0 - 0.62 * t) + 0.004);
                    outs.push(Vec3::new(ca, 0.0, sa));
                    tans.push(Vec3::new(-sa * spin_dir, 0.32, ca * spin_dir).normalize());
                }
                emit_tapered_branch_chain(
                    batch,
                    &pts,
                    &rads,
                    stem_sides,
                    bark_root,
                    bark_tip,
                    Surface::GroundedBark,
                    true,
                );

                // Layered heart/ovate ivy foliage clusters clinging tightly around the column.
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let node_h = sh.wrapping_add(u64::from(i as u32).wrapping_mul(0x6a09_e667));
                    let scale = (0.088 + 0.026 * (1.0 - (t - 0.55).abs())).clamp(0.068, 0.116);
                    for l in 0..leaves_per_step {
                        let lh = node_h.wrapping_add(u64::from(l).wrapping_mul(0xbf58_476d));
                        let is_outer = l > 0 || leaves_per_step == 1;
                        emit_ivy_leaf_spray(
                            batch,
                            pts[i],
                            outs[i],
                            tans[i],
                            scale * if is_outer { 0.92 } else { 1.08 },
                            is_outer,
                            t,
                            lh,
                        );
                    }
                }
            }
        }
        IvyClimbMode::WallFace {
            outward,
            width,
            height,
        } => {
            if width <= 0.10 || height <= 0.10 {
                return;
            }
            let out_n = Vec3::new(outward.x, 0.0, outward.z).normalize_or(Vec3::Z);
            let wall_tan = Vec3::Y.cross(out_n).normalize_or(Vec3::X);
            let half_w = width * 0.5;
            let steps: usize = match lod {
                Lod::Near => ((height.max(width * 0.5) * 7.5).round() as usize).clamp(8, 16),
                Lod::Mid => 7,
                Lod::Far => 5,
            };
            let leaves_per_step: u32 = match lod {
                Lod::Near => 3,
                Lod::Mid => 2,
                Lod::Far => 1,
            };

            for s in 0..strands {
                let sh = key.wrapping_add(u64::from(s).wrapping_mul(0x517c_c1b7_2722_0a95));
                let frac = (s as f32 + 0.5) / strands as f32;
                let u_anchor = (frac - 0.5) * width * 0.84 + (unit(sh >> 4) - 0.5) * 0.14;
                let lateral_dir = if (s & 1) == 0 { 1.0_f32 } else { -1.0_f32 };
                let lateral_drift = lateral_dir * width * (0.14 + 0.14 * unit(sh >> 10));
                let climb_h = height * (0.80 + 0.22 * unit(sh >> 16));
                let wave_phase = unit(sh >> 22) * TAU;

                let mut pts = Vec::with_capacity(steps + 1);
                let mut rads = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let u_raw = u_anchor
                        + lateral_drift * t.powf(0.85)
                        + 0.11 * (t * TAU * 1.4 + wave_phase).sin();
                    let u = u_raw.clamp(-half_w * 0.94, half_w * 0.94);
                    // Graceful horizontal cresting as the vine nears the planter coping rim.
                    let y = 0.02 + climb_h * (1.0 - (1.0 - t).powf(1.35));
                    let lift = 0.015 + 0.010 * (t * TAU + wave_phase).sin().abs();
                    pts.push(base + wall_tan * u + out_n * lift + Vec3::Y * y);
                    rads.push(0.0125 * (1.0 - 0.58 * t) + 0.0038);
                }
                emit_tapered_branch_chain(
                    batch,
                    &pts,
                    &rads,
                    stem_sides,
                    bark_root,
                    bark_tip,
                    Surface::GroundedBark,
                    true,
                );

                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let node_h = sh.wrapping_add(u64::from(i as u32).wrapping_mul(0x94d0_49bb));
                    let seg_tan = (pts[i] - pts[i - 1]).normalize_or(wall_tan);
                    let scale = (0.078 + 0.024 * (1.0 - (t - 0.6).abs())).clamp(0.060, 0.104);
                    for l in 0..leaves_per_step {
                        let lh = node_h.wrapping_add(u64::from(l).wrapping_mul(0xbf58_476d));
                        let is_outer = l > 0 || leaves_per_step == 1;
                        let tan_mix = (wall_tan * 0.72 + seg_tan * 0.28).normalize_or(wall_tan);
                        emit_ivy_leaf_spray(
                            batch,
                            pts[i],
                            out_n,
                            tan_mix,
                            scale * if is_outer { 0.90 } else { 1.06 },
                            is_outer,
                            t,
                            lh,
                        );
                    }
                }
            }
        }
        IvyClimbMode::LintelBeam {
            span,
            outward,
            half_thickness,
        } => {
            let len = span.length();
            if len <= 0.15 {
                return;
            }
            let axis = span / len;
            let out_n = Vec3::new(outward.x, 0.0, outward.z).normalize_or(Vec3::Z);
            let steps: usize = match lod {
                Lod::Near => ((len * 4.5).round() as usize).clamp(10, 22),
                Lod::Mid => ((len * 2.8).round() as usize).clamp(7, 14),
                Lod::Far => 6,
            };
            let leaves_per_step: u32 = match lod {
                Lod::Near => 3,
                Lod::Mid => 2,
                Lod::Far => 1,
            };

            for s in 0..strands {
                let sh = key.wrapping_add(u64::from(s).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let phase = unit(sh >> 5) * TAU;
                // Anchor strands symmetrically from the two ends of the pergola lintel so ivy climbs
                // seamlessly from the vertical columns across the header beam!
                let reverse = (s & 1) == 1;
                let reach_frac = if strands <= 2 {
                    0.82 + 0.16 * unit(sh >> 11)
                } else {
                    0.46 + 0.52 * unit(sh >> 11)
                };

                let mut pts = Vec::with_capacity(steps + 1);
                let mut rads = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let u = i as f32 / steps as f32;
                    let along = if reverse {
                        1.0 - u * reach_frac
                    } else {
                        u * reach_frac
                    };
                    let y_und = 0.055 * (u * TAU * 1.6 + phase).sin() - 0.025 * u;
                    let out_off =
                        half_thickness + 0.016 + 0.010 * (u * TAU * 2.1 + phase).cos().abs();
                    pts.push(base + axis * (len * along) + out_n * out_off + Vec3::Y * y_und);
                    rads.push(0.0125 * (1.0 - 0.62 * u) + 0.0038);
                }
                emit_tapered_branch_chain(
                    batch,
                    &pts,
                    &rads,
                    stem_sides,
                    bark_root,
                    bark_tip,
                    Surface::GroundedBark,
                    true,
                );

                for (i, &pt) in pts.iter().enumerate().skip(1) {
                    let u = i as f32 / steps as f32;
                    let node_h = sh.wrapping_add(u64::from(i as u32).wrapping_mul(0x6a09_e667));
                    let scale = (0.092 + 0.028 * (1.0 - 0.35 * u)).clamp(0.072, 0.122);
                    for l in 0..leaves_per_step {
                        let lh = node_h.wrapping_add(u64::from(l).wrapping_mul(0xbf58_476d));
                        let is_outer = l > 0 || leaves_per_step == 1;
                        emit_ivy_leaf_spray(
                            batch,
                            pt,
                            out_n,
                            axis,
                            scale * if is_outer { 0.95 } else { 1.10 },
                            is_outer,
                            u,
                            lh,
                        );
                    }
                    // Short graceful trailing festoon tendrils hanging <= 0.18 m below the lintel
                    // (stays cleanly above >= 2.66 m pedestrian headroom!).
                    if lod != Lod::Far && i % 4 == 2 {
                        let drape_len = 0.11 + 0.06 * unit(node_h >> 12);
                        let drape_mid = pt + out_n * 0.018 - Vec3::Y * (drape_len * 0.55);
                        let drape_tip = pt + out_n * 0.024 - Vec3::Y * drape_len;
                        emit_tapered_branch_chain(
                            batch,
                            &[pt, drape_mid, drape_tip],
                            &[0.006, 0.0045, 0.003],
                            4,
                            bark_tip,
                            bark_tip,
                            Surface::GroundedBark,
                            true,
                        );
                        emit_ivy_leaf_spray(
                            batch,
                            drape_mid,
                            out_n,
                            axis,
                            0.082,
                            true,
                            0.85,
                            node_h ^ 0xD4A9,
                        );
                        emit_ivy_leaf_spray(
                            batch,
                            drape_tip,
                            out_n,
                            axis,
                            0.072,
                            true,
                            1.0,
                            node_h ^ 0xD4AA,
                        );
                    }
                }
            }
        }
    }
}

/// Emit deterministic wind-drifted golden/copper/ochre fallen leaves across courtyard pavers,
/// grass edges, or floating on reflecting-water surfaces (`0` untextured materials).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_fallen_leaf_scatter(
    batch: &mut Batch,
    center: Vec3,
    radius_x: f32,
    radius_z: f32,
    count: u32,
    floating: bool,
    surface: Surface,
    key: u64,
) {
    use std::f32::consts::TAU;

    let palette = [
        color([0.92, 0.72, 0.26], 1.0), // golden birch
        color([0.84, 0.49, 0.20], 1.0), // warm copper-amber
        color([0.74, 0.34, 0.16], 1.0), // burnished russet
        color([0.95, 0.83, 0.40], 1.0), // sunlit ochre
        color([0.64, 0.58, 0.24], 1.0), // olive-gold
    ];
    for i in 0..count {
        let lh = key.wrapping_add(u64::from(i).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let ang = unit(lh) * TAU;
        // Favor natural wind-drift arcs around the outer half of the scatter zone.
        let r_frac = 0.24 + 0.76 * unit(lh >> 9).sqrt();
        let ox = ang.cos() * radius_x * r_frac;
        let oz = ang.sin() * radius_z * r_frac;
        let yaw = unit(lh >> 18) * TAU;
        let (sy, cy) = yaw.sin_cos();
        let fwd = Vec3::new(cy, 0.0, sy);
        let right = Vec3::new(-sy, 0.0, cy);
        let len = 0.068 + 0.056 * unit(lh >> 26);
        let wid = len * (0.48 + 0.26 * unit(lh >> 34));
        let curl = if floating {
            0.002
        } else {
            0.006 + 0.008 * unit(lh >> 42)
        };
        let p = center + Vec3::new(ox, 0.002 + 0.003 * unit(lh >> 50), oz);
        let tint = shade(
            palette[(i as usize + ((lh >> 5) as usize)) % palette.len()],
            0.90 + 0.20 * unit(lh >> 46),
        );
        // Ovate diamond quad with exact `+Y` CCW upward winding.
        let p_tail = p - fwd * (len * 0.5);
        let p_left = p - right * (wid * 0.5) + Vec3::Y * curl;
        let p_tip = p + fwd * (len * 0.5) + Vec3::Y * (curl * 0.45);
        let p_right = p + right * (wid * 0.5) + Vec3::Y * curl;
        batch.surface_face([p_tail, p_right, p_tip, p_left], tint, surface);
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

    #[test]
    fn botanical_clusters_emit_layered_pbr_surfaces_with_chromatic_diversity() {
        let mut shrub_batch = Batch::default();
        emit_botanical_shrub(
            &mut shrub_batch,
            Vec3::ZERO,
            0.55,
            0.78,
            color([0.24, 0.46, 0.23], 1.0),
            Lod::Near,
            0x0000_0003,
        );
        assert!(
            shrub_batch.surface_quads.len() >= 180,
            "expected dense layered botanical shrub quads, got {}",
            shrub_batch.surface_quads.len()
        );
        assert!(
            shrub_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::GroundedBark),
            "near shrub must include textured inner bark branches"
        );
        assert!(
            shrub_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::CutTurf),
            "shrub foliage must use textured CutTurf PBR surface"
        );

        let mut hydrangea_batch = Batch::default();
        emit_hydrangea_cluster(
            &mut hydrangea_batch,
            Vec3::ZERO,
            0.52,
            0.66,
            BloomPalette::HydrangeaBlue,
            Lod::Near,
            0x4242,
        );
        let has_blue_blooms = hydrangea_batch
            .colors
            .iter()
            .any(|c| c[2] > c[1] * 1.35 && c[2] > 0.35);
        let has_green_foliage = hydrangea_batch
            .colors
            .iter()
            .any(|c| c[1] > c[2] * 1.25 && c[1] > 0.04);
        assert!(
            has_blue_blooms && has_green_foliage,
            "hydrangea cluster must pair vivid blue-violet blooms with dark-green foliage"
        );
        let mut dome_batch = Batch::default();
        emit_floret_dome(
            &mut dome_batch,
            Vec3::ZERO,
            0.20,
            0.16,
            color([0.2, 0.25, 0.6], 1.0),
            color([0.4, 0.5, 0.9], 1.0),
            color([0.7, 0.75, 0.98], 1.0),
            6,
            0.0,
        );
        for quad_idx in 0..(dome_batch.positions.len() / 4) {
            let p_avg = (0..4)
                .map(|k| Vec3::from_array(dome_batch.positions[quad_idx * 4 + k]))
                .sum::<Vec3>()
                * 0.25;
            let n = Vec3::from_array(dome_batch.normals[quad_idx * 4]);
            assert!(
                n.dot(p_avg) > 0.0,
                "floret dome quad {quad_idx} normal {n:?} must point outward from center (p={p_avg:?})"
            );
        }

        let mut cherry_batch = Batch::default();
        emit_blossom_canopy_tree(
            &mut cherry_batch,
            Vec3::ZERO,
            1.8,
            1.2,
            BlossomTreeMode::PinkCherry,
            Lod::Near,
            0x7777,
        );
        assert!(
            cherry_batch
                .colors
                .iter()
                .any(|c| c[0] > 0.55 && c[2] > 0.30 && c[0] > c[1]),
            "blossoming pink accent canopy tree must carry warm pink-blush petals"
        );
        assert!(
            cherry_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::ClinicalPlaster),
            "blossom petals must use neutral matte ClinicalPlaster surface for true sakura hues"
        );
        let bark_quads = cherry_batch
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::GroundedBark)
            .count();
        assert!(
            bark_quads >= 180,
            "slender multi-stemmed tapered 8-10 sided trunks + scaffold limbs + twigs should emit >= 180 bark quads, got {bark_quads}"
        );

        // Verify tapered cylinder segment normals point strictly outward from the branch axis.
        let mut limb_batch = Batch::default();
        emit_tapered_branch_chain(
            &mut limb_batch,
            &[
                Vec3::ZERO,
                Vec3::new(0.0, 0.8, 0.0),
                Vec3::new(0.0, 1.6, 0.0),
            ],
            &[0.09, 0.065, 0.045],
            10,
            color([0.48, 0.42, 0.36], 1.0),
            color([0.62, 0.55, 0.48], 1.0),
            Surface::GroundedBark,
            true,
        );
        for q in 0..(limb_batch.positions.len() / 4) {
            let p_avg = (0..4)
                .map(|k| Vec3::from_array(limb_batch.positions[q * 4 + k]))
                .sum::<Vec3>()
                * 0.25;
            let n = Vec3::from_array(limb_batch.normals[q * 4]);
            let radial = Vec3::new(p_avg.x, 0.0, p_avg.z);
            assert!(
                n.dot(radial) > 0.0,
                "tapered trunk quad {q} normal {n:?} must point radially outward (radial={radial:?})"
            );
        }

        let mut leaf_batch = Batch::default();
        emit_fallen_leaf_scatter(
            &mut leaf_batch,
            Vec3::new(0.0, 0.21, 0.0),
            1.4,
            1.4,
            24,
            false,
            Surface::ClinicalPlaster,
            0xA11F,
        );
        assert_eq!(leaf_batch.surface_quads.len(), 24);
        assert!(
            leaf_batch.normals.iter().all(|n| n[1] > 0.5),
            "fallen leaf scatter quads must face upward (+Y) to catch sky & sunlight"
        );
    }

    #[test]
    fn climbing_ivy_vines_emit_grounded_bark_and_layered_foliage_across_columns_walls_and_lintels()
    {
        // 1. Vertical column climbing ivy (summer emerald, zero autumn bronze).
        let mut col_batch = Batch::default();
        emit_climbing_ivy_vines(
            &mut col_batch,
            Vec3::new(0.0, 0.36, 0.0),
            IvyClimbMode::Column {
                radius: 0.095,
                height: 2.48,
            },
            3,
            0.0,
            Lod::Near,
            0x1F40_C001,
        );
        let col_bark = col_batch
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::GroundedBark)
            .count();
        let col_foliage = col_batch
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::CutTurf)
            .count();
        assert!(
            col_bark >= 120 && col_foliage >= 240,
            "column climbing ivy must emit meandering GroundedBark stems ({col_bark}) + dense CutTurf leaf sprays ({col_foliage})"
        );
        assert!(
            col_batch
                .surface_quads
                .iter()
                .all(|&(_, s)| matches!(s, Surface::GroundedBark | Surface::CutTurf)),
            "climbing ivy must stay strictly G6-clean on GroundedBark + CutTurf surfaces"
        );
        // Column vines must hug the post tightly without sprawling into adjacent walkways.
        let max_radial = col_batch
            .positions
            .iter()
            .map(|p| p[0].hypot(p[2]))
            .fold(0.0_f32, f32::max);
        assert!(
            max_radial <= 0.28,
            "column ivy radial envelope ({max_radial:.3} m) must hug the post cleanly"
        );

        // 2. Retaining wall ivy with autumn bronze-crimson edge accents (`autumn_shift = 0.75`).
        let mut wall_batch = Batch::default();
        emit_climbing_ivy_vines(
            &mut wall_batch,
            Vec3::new(0.0, 0.24, 0.0),
            IvyClimbMode::WallFace {
                outward: Vec3::X,
                width: 1.75,
                height: 0.38,
            },
            4,
            0.75,
            Lod::Near,
            0x1F40_A002,
        );
        assert!(
            wall_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::GroundedBark)
                && wall_batch
                    .surface_quads
                    .iter()
                    .any(|&(_, s)| s == Surface::CutTurf),
            "retaining wall ivy must pair GroundedBark stems with CutTurf leaf sprays"
        );
        // Every wall vine vertex must remain cleanly on the outward side (`x >= -0.02 m`, never burying behind stone).
        let min_x = wall_batch
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_x >= -0.02,
            "retaining wall ivy must hug the outward masonry face cleanly (min_x={min_x:.3})"
        );
        // Autumn shift must produce warm bronze/crimson edge-accent leaves (`r > g`) alongside emerald foliage (`g > r`).
        let has_autumn_accent = wall_batch
            .colors
            .iter()
            .any(|c| c[0] > c[1] * 1.35 && c[0] > 0.35);
        let has_emerald_foliage = wall_batch
            .colors
            .iter()
            .any(|c| c[1] > c[0] * 1.25 && c[1] > 0.15);
        assert!(
            has_autumn_accent && has_emerald_foliage,
            "autumn climbing ivy must blend emerald foliage with bronze-crimson edge accents"
        );

        // 3. Overhead pergola lintel beam ivy (stays cleanly above pedestrian headroom).
        let mut lintel_batch = Batch::default();
        emit_climbing_ivy_vines(
            &mut lintel_batch,
            Vec3::new(5.63, 2.98, 2.53),
            IvyClimbMode::LintelBeam {
                span: Vec3::new(4.74, 0.0, 0.0),
                outward: Vec3::Z,
                half_thickness: 0.095,
            },
            2,
            0.35,
            Lod::Near,
            0x1F40_B003,
        );
        let min_lintel_y = lintel_batch
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_lintel_y >= 2.55,
            "overhead pergola lintel ivy must preserve pedestrian headroom >= 2.55 m (got {min_lintel_y:.3})"
        );
    }
}
