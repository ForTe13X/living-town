//! Grade-level covers and the exposed earth section of the active cellar.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    BuildingPlan, CHUNK_SIZE, ChunkCoord, ExteriorAccessKind, FoundationKind, ParcelPad, Point,
    regional::{RegionalWorld, TerrainSurface},
    storeys::{FloorCellKind, FloorPlan},
};

use super::{
    Batch, FLOOR, FRAC_PI_2, Kit, Role, SIDES, Surface, ViewAssets, color, exterior_faces, ground,
    mix_color, storey_elevation,
};
use crate::CELLAR_CAMERA_OFFSET;

/// Pad elevation in metres for `building_id` under PCG v2 (`0.0` in legacy worlds).
pub(crate) fn parcel_pad_y(world: &Sandbox, building_id: Point) -> f32 {
    let WorldSource::Region(region) = world.worldgen() else {
        return 0.0;
    };
    if !region.features().pcg_v2 {
        return 0.0;
    }
    region
        .parcel_pad_at(building_id)
        .map_or(0.0, |pad| pad.pad_cm as f32 * 0.01)
}

/// Emit `ParcelPad` stepped foundation skirts, retaining walls, and exterior access stairs/ramps
/// grounded cleanly onto `height_cm` terrain in chunk `coord` (with zero floating buildings).
pub(crate) fn draw_parcel_foundation(
    batch: &mut Batch,
    region: &RegionalWorld,
    pad: &ParcelPad,
    plan: &BuildingPlan,
    coord: ChunkCoord,
    relief: Option<&TerrainSurface>,
    kit: &Kit,
) {
    let chunk_origin = coord.origin();
    let pad_y = pad.pad_cm as f32 * 0.01;
    let footprint: HashSet<Point> = plan.tiles.iter().copied().collect();
    let wall_style = kit.style(Role::Wall);
    let skirt_tint = mix_color(wall_style.accent, [0.46, 0.45, 0.41], 0.68);
    let ledge_tint = mix_color(wall_style.accent, [0.36, 0.36, 0.33], 0.72);
    let coping_tint = mix_color(wall_style.color, [0.58, 0.57, 0.52], 0.75);
    let step_tint = mix_color(wall_style.accent, [0.54, 0.53, 0.49], 0.70);

    let sample_corner_y = |wx: f32, wz: f32| -> f32 {
        let lx = wx - chunk_origin.x as f32;
        let lz = wz - chunk_origin.y as f32;
        if let Some(surface) = relief
            && (-0.5..=CHUNK_SIZE as f32 - 0.5).contains(&lx)
            && (-0.5..=CHUNK_SIZE as f32 - 0.5).contains(&lz)
        {
            return super::terrain_surface_y(surface, lx, lz);
        }
        region.height_cm(Point::new(wx.round() as i32, wz.round() as i32)) as f32 * 0.01
    };

    for &point in plan.tiles.iter().filter(|p| p.chunk() == coord) {
        let tile_x = (point.x - chunk_origin.x) as f32;
        let tile_z = (point.y - chunk_origin.y) as f32;
        let center = Vec3::new(tile_x, 0.0, tile_z);
        for (side, (dx, dz)) in SIDES.into_iter().enumerate() {
            let adj = Point::new(point.x + dx, point.y + dz);
            if footprint.contains(&adj) {
                continue;
            }
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let local_a = center + rotation * Vec3::new(0.5, 0.0, -0.5);
            let local_b = center + rotation * Vec3::new(-0.5, 0.0, -0.5);
            let y_a = sample_corner_y(
                point.x as f32 + (local_a.x - tile_x),
                point.y as f32 + (local_a.z - tile_z),
            );
            let y_b = sample_corner_y(
                point.x as f32 + (local_b.x - tile_x),
                point.y as f32 + (local_b.z - tile_z),
            );
            let y_outside = region.height_cm(adj) as f32 * 0.01;
            let low_a = y_a.min(y_outside);
            let low_b = y_b.min(y_outside);
            let high_a = y_a.max(y_outside);
            let high_b = y_b.max(y_outside);

            match pad.foundation_kind {
                FoundationKind::Slab => {
                    let bot_a = (low_a - 0.16).min(pad_y - 0.12);
                    let bot_b = (low_b - 0.16).min(pad_y - 0.12);
                    let top_y = pad_y + FLOOR;
                    let first = batch.colors.len();
                    batch.face(
                        [
                            Vec3::new(local_a.x, top_y, local_a.z),
                            Vec3::new(local_a.x, bot_a, local_a.z),
                            Vec3::new(local_b.x, bot_b, local_b.z),
                            Vec3::new(local_b.x, top_y, local_b.z),
                        ],
                        skirt_tint,
                    );
                    for (idx, ao) in [(0, 0.86), (1, 0.65), (2, 0.65), (3, 0.86)] {
                        if let Some(c) = batch.colors.get_mut(first + idx) {
                            c[0] *= ao;
                            c[1] *= ao;
                            c[2] *= ao;
                        }
                    }
                }
                FoundationKind::SteppedSkirt => {
                    let top_y = pad_y + FLOOR;
                    let bot_a = (low_a - 0.20).min(pad_y - 0.16);
                    let bot_b = (low_b - 0.20).min(pad_y - 0.16);
                    let first = batch.colors.len();
                    batch.face(
                        [
                            Vec3::new(local_a.x, top_y, local_a.z),
                            Vec3::new(local_a.x, bot_a, local_a.z),
                            Vec3::new(local_b.x, bot_b, local_b.z),
                            Vec3::new(local_b.x, top_y, local_b.z),
                        ],
                        skirt_tint,
                    );
                    for (idx, ao) in [(0, 0.86), (1, 0.65), (2, 0.65), (3, 0.86)] {
                        if let Some(c) = batch.colors.get_mut(first + idx) {
                            c[0] *= ao;
                            c[1] *= ao;
                            c[2] *= ao;
                        }
                    }
                    // Stepped masonry plinth courses protruding outward along the downhill drop.
                    let min_bot = bot_a.min(bot_b);
                    let drop = (pad_y - min_bot).max(0.0);
                    let tiers = ((drop / 0.45).floor() as usize).clamp(1, 4);
                    for tier in 1..=tiers {
                        let tier_top = pad_y - 0.45 * (tier - 1) as f32;
                        let tier_bot = (pad_y - 0.45 * tier as f32).max(min_bot);
                        if tier_top <= tier_bot + 0.04 {
                            continue;
                        }
                        let step_out = 0.04 * tier as f32;
                        let h = tier_top - tier_bot;
                        batch.oriented_box(
                            center
                                + rotation
                                    * Vec3::new(0.0, tier_bot + h * 0.5, -0.5 - step_out * 0.5),
                            Vec3::new(1.0 + step_out * 0.5, h, step_out + 0.04),
                            rotation,
                            ledge_tint,
                        );
                    }
                    if (point.x + point.y).rem_euclid(3) == 0 {
                        let pier_h = (top_y - min_bot).max(0.24);
                        batch.surface_oriented_box(
                            center + rotation * Vec3::new(0.0, min_bot + pier_h * 0.5, -0.54),
                            Vec3::new(0.20, pier_h, 0.14),
                            rotation,
                            coping_tint,
                            Surface::Concrete,
                        );
                    }
                }
                FoundationKind::RetainingWall => {
                    let min_low = low_a.min(low_b);
                    let max_high = high_a.max(high_b);
                    let top_y = (pad_y + FLOOR).max(max_high + 0.14);
                    let bot_y = (min_low - 0.30).min(pad_y - 0.24);
                    let wall_h = (top_y - bot_y).max(0.32);
                    // Heavy battered concrete retaining wall sealing both downhill & uphill slopes.
                    batch.oriented_box(
                        center + rotation * Vec3::new(0.0, bot_y + wall_h * 0.5, -0.55),
                        Vec3::new(1.04, wall_h, 0.24),
                        rotation,
                        ledge_tint,
                    );
                    // Stone coping cap along the top of the retaining wall.
                    batch.surface_oriented_box(
                        center + rotation * Vec3::new(0.0, top_y + 0.04, -0.55),
                        Vec3::new(1.06, 0.08, 0.28),
                        rotation,
                        coping_tint,
                        Surface::Concrete,
                    );
                    if (point.x + point.y).rem_euclid(3) == 0 {
                        batch.surface_oriented_box(
                            center + rotation * Vec3::new(0.0, bot_y + wall_h * 0.5, -0.66),
                            Vec3::new(0.22, wall_h, 0.16),
                            rotation,
                            skirt_tint,
                            Surface::Concrete,
                        );
                    }
                }
            }
        }
    }

    if let Some(access) = pad.access
        && pad.building_id.chunk() == coord
    {
        let base_y = sample_corner_y(access.base.x as f32, access.base.y as f32);
        let top_y = pad_y + FLOOR;
        let base_xz = Vec2::new(
            (access.base.x - chunk_origin.x) as f32,
            (access.base.y - chunk_origin.y) as f32,
        );
        let top_xz = Vec2::new(
            (access.top.x - chunk_origin.x) as f32,
            (access.top.y - chunk_origin.y) as f32,
        );
        let delta = top_xz - base_xz;
        if delta.length_squared() > 0.01 {
            let forward = delta.normalize();
            let right = Vec2::new(-forward.y, forward.x);
            let sub_y = base_y.min(pad_y) - 0.18;
            let emit_span = |batch: &mut Batch,
                             p0: Vec2,
                             p1: Vec2,
                             lat_lo: f32,
                             lat_hi: f32,
                             y0_bot: f32,
                             y1_bot: f32,
                             y0_top: f32,
                             y1_top: f32,
                             tint| {
                let to3 = |p: Vec2, lat: f32, y: f32| {
                    let xz = p + right * lat;
                    Vec3::new(xz.x, y, xz.y)
                };
                let lower = [
                    to3(p0, lat_lo, y0_bot),
                    to3(p0, lat_hi, y0_bot),
                    to3(p1, lat_hi, y1_bot),
                    to3(p1, lat_lo, y1_bot),
                ];
                let upper = [
                    to3(p0, lat_lo, y0_top),
                    to3(p0, lat_hi, y0_top),
                    to3(p1, lat_hi, y1_top),
                    to3(p1, lat_lo, y1_top),
                ];
                batch.prism(lower, upper, tint);
            };
            match access.kind {
                ExteriorAccessKind::Stair => {
                    let steps = usize::from(access.steps.max(2));
                    let half_w = 0.50;
                    for s in 0..steps {
                        let t0 = s as f32 / steps as f32;
                        let t1 = (s + 1) as f32 / steps as f32;
                        let p0 = base_xz.lerp(top_xz, t0);
                        let p1 = base_xz.lerp(top_xz, t1);
                        let tread_y = base_y + (top_y - base_y) * t1;
                        emit_span(
                            batch, p0, p1, -half_w, half_w, sub_y, sub_y, tread_y, tread_y,
                            step_tint,
                        );
                    }
                    for side_sign in [-1.0_f32, 1.0_f32] {
                        let lo = side_sign * (half_w + 0.04) - 0.04;
                        let hi = lo + 0.08;
                        emit_span(
                            batch,
                            base_xz,
                            top_xz,
                            lo,
                            hi,
                            sub_y,
                            sub_y,
                            base_y + 0.14,
                            top_y + 0.14,
                            coping_tint,
                        );
                    }
                }
                ExteriorAccessKind::Ramp => {
                    let half_w = 0.54;
                    emit_span(
                        batch, base_xz, top_xz, -half_w, half_w, sub_y, sub_y, base_y, top_y,
                        step_tint,
                    );
                    for side_sign in [-1.0_f32, 1.0_f32] {
                        let lo = side_sign * (half_w + 0.05) - 0.05;
                        let hi = lo + 0.10;
                        emit_span(
                            batch,
                            base_xz,
                            top_xz,
                            lo,
                            hi,
                            sub_y,
                            sub_y,
                            base_y + 0.16,
                            top_y + 0.16,
                            coping_tint,
                        );
                    }
                }
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct CellarGrade {
    pub building: Point,
    cover: bool,
}

impl CellarGrade {
    pub(crate) fn visibility_at(&self, active: Option<Point>, level: i8) -> Visibility {
        if active == Some(self.building) && (level < 0 || (level == 0 && self.cover)) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }
}

#[derive(Default)]
pub(super) struct GradeGeometry {
    by_tile: HashMap<Point, (usize, bool)>,
    pieces: Vec<GradePiece>,
}

struct GradePiece {
    building: Point,
    slab: Batch,
    cover: Batch,
}

impl GradeGeometry {
    pub(super) fn for_chunk(coord: ChunkCoord, plans: &[BuildingPlan]) -> Self {
        let mut geometry = Self::default();
        for plan in plans {
            let Some(storeys) = &plan.resolved_storeys else {
                continue;
            };
            let Some(cellar) = storeys.floor(-1) else {
                continue;
            };
            let Some(grade) = storeys.floor(0) else {
                continue;
            };
            let Some((min, max)) = section_bounds(plan, cellar) else {
                continue;
            };
            let index = geometry.pieces.len();
            for &point in plan
                .tiles
                .iter()
                .filter(|&&point| point.chunk() == coord && in_section(point, min, max))
            {
                let cover = grade.cell(point) == Some(FloorCellKind::Opening);
                geometry.by_tile.insert(point, (index, cover));
            }
            geometry.pieces.push(GradePiece {
                building: plan.id,
                slab: Batch::default(),
                cover: Batch::default(),
            });
        }
        geometry
    }

    pub(super) fn batch_at(&mut self, point: Point) -> Option<&mut Batch> {
        let &(index, cover) = self.by_tile.get(&point)?;
        let piece = &mut self.pieces[index];
        Some(if cover {
            &mut piece.cover
        } else {
            &mut piece.slab
        })
    }

    pub(super) fn prebuild(&mut self, origin: Point) {
        for piece in &mut self.pieces {
            piece.slab.prebuild(false, origin);
            piece.cover.prebuild(false, origin);
        }
    }

    pub(super) fn attach(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        root: Entity,
        active: Option<Point>,
        level: i8,
        pad_heights: &std::collections::BTreeMap<Point, f32>,
    ) {
        for piece in self.pieces {
            let pad_y = pad_heights.get(&piece.building).copied().unwrap_or(0.0);
            for (cover, batch) in [(false, piece.slab), (true, piece.cover)] {
                if let Some(entity) = batch.spawn(commands, meshes, assets, root) {
                    let grade = CellarGrade {
                        building: piece.building,
                        cover,
                    };
                    let visibility = grade.visibility_at(active, level);
                    commands.entity(entity).insert((grade, visibility));
                    if pad_y != 0.0 {
                        commands
                            .entity(entity)
                            .insert(Transform::from_xyz(0.0, pad_y, 0.0));
                    }
                }
            }
        }
    }
}

// A ray from the cellar to the camera rises through grade after this horizontal
// displacement. Keep surface tiles outside that envelope in the normal mesh.
fn section_bounds(building: &BuildingPlan, floor: &FloorPlan) -> Option<(Point, Point)> {
    let mut points = floor.cells.iter().map(|cell| cell.point);
    let first = points.next()?;
    let (mut min, mut max) = points.fold((first, first), |(min, max), point| {
        (
            Point::new(min.x.min(point.x), min.y.min(point.y)),
            Point::new(max.x.max(point.x), max.y.max(point.y)),
        )
    });
    let depth = -storey_elevation(building.kind, floor.level);
    let displacement = CELLAR_CAMERA_OFFSET * (depth / CELLAR_CAMERA_OFFSET.y);
    min.x += displacement.x.floor().min(0.0) as i32;
    min.y += displacement.z.floor().min(0.0) as i32;
    max.x += displacement.x.ceil().max(0.0) as i32;
    max.y += displacement.z.ceil().max(0.0) as i32;
    Some((min, max))
}

fn in_section(point: Point, min: Point, max: Point) -> bool {
    (min.x..=max.x).contains(&point.x) && (min.y..=max.y).contains(&point.y)
}

/// Draw the excavated section under the removed grade slab. Wall normals face
/// into the cut and the camera-side cellar walls stop at section height.
pub(super) fn section(
    mesh: &mut Batch,
    building: &BuildingPlan,
    floor: &FloorPlan,
    origin: Vec3,
    floor_y: f32,
    kit: &Kit,
) {
    let Some((min, max)) = section_bounds(building, floor) else {
        return;
    };
    let grade = building
        .tiles
        .iter()
        .copied()
        .filter(|&point| in_section(point, min, max))
        .collect::<HashSet<_>>();
    let basement = floor
        .cells
        .iter()
        .filter_map(|cell| (cell.kind != FloorCellKind::Opening).then_some(cell.point))
        .collect::<HashSet<_>>();
    let soil = mix_color(kit.style(Role::Grass).accent, [0.26, 0.19, 0.13], 0.69);
    let topsoil = mix_color(kit.style(Role::Grass).color, [0.35, 0.27, 0.17], 0.79);
    let foundation = mix_color(kit.style(Role::Wall).accent, [0.45, 0.45, 0.40], 0.65);

    for &point in building.tiles.iter().filter(|point| grade.contains(point)) {
        let center = ground(point) - origin;
        if !basement.contains(&point) {
            mesh.horizontal(center + Vec3::Y * (floor_y - 0.08), Vec2::ONE, soil);
        }
        for (side, exposed) in exterior_faces(&grade, point).into_iter().enumerate() {
            if exposed {
                interior_face(mesh, center, side, floor_y - 0.08, -0.30, soil);
                interior_face(mesh, center, side, -0.30, FLOOR, topsoil);
            }
        }
    }

    for cell in &floor.cells {
        if !basement.contains(&cell.point) {
            continue;
        }
        let center = ground(cell.point) - origin + Vec3::Y * floor_y;
        for (side, exposed) in exterior_faces(&basement, cell.point)
            .into_iter()
            .enumerate()
        {
            if exposed {
                // Keep the southeast section low under the fixed isometric
                // camera. High walls at the back define the retained structure.
                let height = if matches!(side, 1 | 2) { 0.34 } else { 0.96 };
                let angle = -std::f32::consts::FRAC_PI_2 * side as f32;
                let rotation = Quat::from_rotation_y(angle);
                mesh.surface_oriented_box(
                    center + rotation * Vec3::new(0.0, height * 0.5, -0.43),
                    Vec3::new(1.0, height, 0.14),
                    rotation,
                    foundation,
                    Surface::Concrete,
                );
                mesh.surface_oriented_box(
                    center + rotation * Vec3::new(0.0, height, -0.43),
                    Vec3::new(1.0, 0.04, 0.18),
                    rotation,
                    color(kit.style(Role::Wall).color, 0.79),
                    Surface::UpperLimewash,
                );
            }
        }
    }
}

fn interior_face(mesh: &mut Batch, tile: Vec3, side: usize, low: f32, high: f32, tint: [f32; 4]) {
    let rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * side as f32);
    let at = |x, y| tile + rotation * Vec3::new(x, y, -0.5);
    mesh.face(
        [at(-0.5, high), at(-0.5, low), at(0.5, low), at(0.5, high)],
        tint,
    );
}

/// A shallow section lip has a solid edge at every side of the load-bearing
/// grade slab next to a stair opening.
pub(super) fn opening_edge(
    mesh: &mut Batch,
    grade: &FloorPlan,
    hole: Point,
    at: Vec3,
    thickness: f32,
    tint: [f32; 4],
) {
    for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
        let adjacent = Point::new(hole.x + dx, hole.y + dy);
        if grade
            .cell(adjacent)
            .is_some_and(|cell| cell != FloorCellKind::Opening)
        {
            interior_face(mesh, at, side, -thickness, 0.0, tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{BuildingStoreys, FloorCell};

    #[test]
    fn grade_and_lids_have_building_ownership_across_signed_chunks() {
        let cellar = Point::new(-1, 0);
        let neighbor = Point::new(1, 9);
        let tiles = [Point::new(-1, 0), Point::new(0, 0), Point::new(1, 0)];
        let occupied = FloorCellKind::Room(worldgen::RoomKind::Circulation);
        let floor = |level, opening| FloorPlan {
            edges: Vec::new(),
            level,
            cells: tiles
                .iter()
                .copied()
                .map(|point| FloorCell {
                    point,
                    kind: if opening && point == tiles[1] {
                        FloorCellKind::Opening
                    } else {
                        occupied
                    },
                })
                .collect(),
            props: Vec::new(),
        };
        let mut plan = BuildingPlan {
            id: cellar,
            kind: worldgen::BuildingKind::House,
            storeys: 1,
            door: cellar,
            supply: Point::new(1, 0),
            tiles: tiles.to_vec(),
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                upper_home: Default::default(),
                lodging: Default::default(),
                seating: Default::default(),
                id: cellar,
                floors: vec![floor(-1, false), floor(0, true)],
                stairs: Vec::new(),
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let distant_slab = Point::new(8, 0);
        plan.tiles.push(distant_slab);
        let left = GradeGeometry::for_chunk(tiles[0].chunk(), std::slice::from_ref(&plan));
        let right = GradeGeometry::for_chunk(tiles[1].chunk(), std::slice::from_ref(&plan));
        assert_eq!(left.by_tile.len(), 1);
        assert_eq!(right.by_tile.len(), 2);
        assert!(!right.by_tile.contains_key(&distant_slab));
        assert_eq!(left.by_tile[&tiles[0]], (0, false));
        assert_eq!(right.by_tile[&tiles[1]], (0, true));
        assert_eq!(right.by_tile[&tiles[2]], (0, false));
        assert_eq!(left.pieces[0].building, cellar);
        assert_eq!(right.pieces[0].building, cellar);
        assert!(!right.by_tile.contains_key(&neighbor));
        plan.resolved_storeys = None;
        let plain = GradeGeometry::for_chunk(tiles[0].chunk(), &[plan]);
        assert!(plain.pieces.is_empty());

        let slab = CellarGrade {
            building: cellar,
            cover: false,
        };
        let cover = CellarGrade {
            building: cellar,
            cover: true,
        };
        for part in [&slab, &cover] {
            assert_eq!(part.visibility_at(None, 0), Visibility::Inherited);
            assert_eq!(
                part.visibility_at(Some(neighbor), -1),
                Visibility::Inherited
            );
            assert_eq!(part.visibility_at(Some(cellar), 1), Visibility::Inherited);
            assert_eq!(part.visibility_at(Some(cellar), -1), Visibility::Hidden);
        }
        assert_eq!(slab.visibility_at(Some(cellar), 0), Visibility::Inherited);
        assert_eq!(cover.visibility_at(Some(cellar), 0), Visibility::Hidden);
    }

    #[test]
    fn parcel_pad_stepped_skirt_and_retaining_wall_match_height_cm() {
        let region = RegionalWorld::new_v2(42).expect("v300 world");
        let kit = Kit::default();
        let coord = region.first_outpost().chunk();
        let relief = region.terrain_surface(coord).expect("v300 surface");
        let pads = region.parcel_pads_in_chunk(coord);
        let plans = region.buildings_in_chunk(coord);
        assert!(!pads.is_empty());

        let pad = &pads[0];
        let plan = plans
            .iter()
            .find(|p| p.id == pad.building_id)
            .expect("plan");
        let pad_y = pad.pad_cm as f32 * 0.01;

        for kind in [
            FoundationKind::Slab,
            FoundationKind::SteppedSkirt,
            FoundationKind::RetainingWall,
        ] {
            let mut test_pad = pad.clone();
            test_pad.foundation_kind = kind;
            test_pad.access = Some(worldgen::ExteriorAccess {
                kind: if kind == FoundationKind::RetainingWall {
                    ExteriorAccessKind::Ramp
                } else {
                    ExteriorAccessKind::Stair
                },
                base: Point::new(plan.door.x, plan.door.y + 2),
                top: plan.door,
                steps: 4,
            });

            let mut batch = Batch::default();
            draw_parcel_foundation(
                &mut batch,
                &region,
                &test_pad,
                plan,
                coord,
                Some(&relief),
                &kit,
            );
            assert!(
                !batch.positions.is_empty(),
                "expected foundation mesh for {kind:?}"
            );

            let min_y = batch
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::INFINITY, f32::min);
            let max_y = batch
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::NEG_INFINITY, f32::max);
            let min_neighbor_cm = plan
                .tiles
                .iter()
                .map(|&p| region.height_cm(p))
                .min()
                .unwrap_or(pad.pad_cm);
            let min_neighbor_y = min_neighbor_cm as f32 * 0.01;

            assert!(
                min_y <= min_neighbor_y.min(pad_y) - 0.10,
                "{kind:?}: foundation bottom {min_y} must reach <= terrain {} (no floating)",
                min_neighbor_y.min(pad_y)
            );
            assert!(
                max_y >= pad_y + FLOOR - 1e-3,
                "{kind:?}: foundation top {max_y} must reach pad_y + FLOOR {}",
                pad_y + FLOOR
            );
        }
    }
}
