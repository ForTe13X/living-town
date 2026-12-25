//! Foreground cuts for occupied rooms and nearby shop entrances.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

use bevy::{
    asset::AssetId, camera::primitives::Aabb, math::Affine3A,
    picking::mesh_picking::ray_cast::ray_aabb_intersection_3d, prelude::*,
};
use worldgen::Point;

use super::{Cutaway, NonGridShellPiece, RegionalOccluder, exterior_blocks_actor};

const MAX_PROBES: usize = 6;
const MAX_NON_GRID_PROBES: usize = 20;
const TIMING_WINDOW: usize = 256;
const SUBJECT_CLEARANCE: f32 = 0.025;
const OUTDOOR_MIN_NON_GRID_CUT_HEIGHT_M: f32 = 4.2;
/// Orthographic ISO cameras render geometry behind `camera.translation` up to `-near`
/// (see `camera_lens::ortho_near_far`). Pull `NonGridShell` sight rays back past the camera
/// plane so tall hillside buildings on `v400` relief never hide above `camera.translation.y`.
const NON_GRID_ORTHO_PULLBACK_M: f32 = 48.0;

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ForegroundStats {
    pub active_frames: u64,
    pub idle_frames: u64,
    pub full_solves: u64,
    pub cache_hits: u64,
    pub active_cpu_ns: u64,
    /// Nearest-rank percentile of the most recent active frames.
    pub p95_active_ns: u64,
    pub maximum_active_ns: u64,
    pub scanned_pieces: u64,
    pub broadphase_candidates: u64,
    pub exact_mesh_tests: u64,
    pub exact_mesh_hits: u64,
    /// Probe outcomes before cuts. Ground floor and subject pieces are excluded.
    pub hit_probes: u64,
    pub clear_probes: u64,
    pub last_probe_count: usize,
    pub last_hit_probes: usize,
    pub peak_hidden_buildings: usize,
    pub restored_buildings: u64,
}

#[derive(Resource)]
pub(crate) struct ForegroundCutaway {
    subject: Option<Point>,
    probes: Vec<Vec3>,
    limits: BTreeMap<Point, i8>,
    next: BTreeMap<Point, i8>,
    hidden_non_grid: BTreeSet<u64>,
    next_non_grid: BTreeSet<u64>,
    cached_view: Option<View>,
    cached_ng_key: Option<NonGridViewKey>,
    cached_pieces: Vec<Piece>,
    scratch_pieces: Vec<Piece>,
    cached_non_grid_pieces: Vec<NonGridPiece>,
    scratch_non_grid_pieces: Vec<NonGridPiece>,
    stats: ForegroundStats,
    timing: [u64; TIMING_WINDOW],
}

impl Default for ForegroundCutaway {
    fn default() -> Self {
        Self {
            subject: None,
            probes: Vec::with_capacity(MAX_PROBES),
            limits: BTreeMap::new(),
            next: BTreeMap::new(),
            hidden_non_grid: BTreeSet::new(),
            next_non_grid: BTreeSet::new(),
            cached_view: None,
            cached_ng_key: None,
            cached_pieces: Vec::new(),
            scratch_pieces: Vec::new(),
            cached_non_grid_pieces: Vec::new(),
            scratch_non_grid_pieces: Vec::new(),
            stats: ForegroundStats::default(),
            timing: [0; TIMING_WINDOW],
        }
    }
}

impl ForegroundCutaway {
    /// Subjects are metre positions in the render origin used by the camera.
    pub(crate) fn replace_subject(&mut self, building: Option<Point>, probes: &[Vec3]) {
        self.subject = building;
        self.probes.clear();
        self.probes.extend(
            probes
                .iter()
                .copied()
                .filter(|point| point.is_finite())
                .take(MAX_PROBES),
        );
    }

    pub(crate) fn hidden(&self, building: Point, level: i8) -> bool {
        self.limits
            .get(&building)
            .is_some_and(|&first| level >= first)
    }

    /// Returns `true` when `v400` `NonGridBuilding` shell `building_id` blocks any active ISO
    /// camera sight ray to the occupied interior or outdoor walker probes.
    pub(crate) fn hidden_non_grid(&self, building_id: u64) -> bool {
        self.hidden_non_grid.contains(&building_id)
    }

    #[cfg_attr(not(feature = "demos"), allow(dead_code))]
    pub(crate) fn hidden_non_grid_ids(&self) -> &BTreeSet<u64> {
        &self.hidden_non_grid
    }

    #[cfg_attr(not(feature = "demos"), allow(dead_code))]
    pub(crate) fn limits(&self) -> &BTreeMap<Point, i8> {
        &self.limits
    }

    #[cfg_attr(not(feature = "demos"), allow(dead_code))]
    pub(crate) fn stats(&self) -> ForegroundStats {
        let mut results = self.stats;
        let count = usize::try_from(results.active_frames)
            .unwrap_or(TIMING_WINDOW)
            .min(TIMING_WINDOW);
        if count > 0 {
            let mut timing = self.timing;
            let measurements = &mut timing[..count];
            let index = (count * 95).div_ceil(100) - 1;
            results.p95_active_ns = *measurements.select_nth_unstable(index).1;
        }
        results
    }

    fn finish_frame(&mut self, started: Instant) {
        let ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.timing[(self.stats.active_frames % TIMING_WINDOW as u64) as usize] = ns;
        self.stats.active_frames += 1;
        self.stats.active_cpu_ns += ns;
        self.stats.maximum_active_ns = self.stats.maximum_active_ns.max(ns);
    }

    fn idle(&mut self) {
        self.stats.idle_frames += 1;
        let had_view = self.cached_view.take().is_some();
        let had_ng = self.cached_ng_key.take().is_some();
        if had_view || had_ng {
            self.cached_pieces.clear();
            self.cached_non_grid_pieces.clear();
            self.stats.restored_buildings +=
                (self.limits.len() + self.hidden_non_grid.len()) as u64;
            self.limits.clear();
            self.hidden_non_grid.clear();
            self.stats.last_probe_count = 0;
            self.stats.last_hit_probes = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn adopt(
        &mut self,
        view: View,
        ng_key: NonGridViewKey,
        pieces: &mut Vec<Piece>,
        limits: &mut BTreeMap<Point, i8>,
        ng_pieces: &mut Vec<NonGridPiece>,
        ng_hidden: &mut BTreeSet<u64>,
        probes: usize,
        stats: SolveStats,
    ) {
        let restored_legacy = self
            .limits
            .iter()
            .filter(|(building, old)| limits.get(building).is_none_or(|new| new > *old))
            .count();
        let restored_ng = self
            .hidden_non_grid
            .iter()
            .filter(|id| !ng_hidden.contains(id))
            .count();
        self.stats.restored_buildings += (restored_legacy + restored_ng) as u64;
        self.stats.peak_hidden_buildings = self
            .stats
            .peak_hidden_buildings
            .max(limits.len() + ng_hidden.len());
        self.stats.full_solves += 1;
        self.stats.broadphase_candidates += (pieces.len() + ng_pieces.len()) as u64;
        self.stats.exact_mesh_tests += stats.tests;
        self.stats.exact_mesh_hits += stats.hits;
        let hit_probes = stats.blocked.count_ones() as usize;
        self.stats.hit_probes += hit_probes as u64;
        self.stats.clear_probes += probes.saturating_sub(hit_probes) as u64;
        self.stats.last_probe_count = probes;
        self.stats.last_hit_probes = hit_probes;
        std::mem::swap(&mut self.limits, limits);
        std::mem::swap(&mut self.hidden_non_grid, ng_hidden);
        std::mem::swap(&mut self.cached_pieces, pieces);
        std::mem::swap(&mut self.cached_non_grid_pieces, ng_pieces);
        self.cached_view = Some(view);
        self.cached_ng_key = Some(ng_key);
    }
}

fn mesh_bounds(mesh: &Mesh) -> Option<Aabb> {
    let positions = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()
        .and_then(|v| v.as_float3())?;
    Aabb::enclosing(positions.iter().copied().map(Vec3::from_array))
}

type Exterior<'a> = (
    Entity,
    &'a RegionalOccluder,
    &'a Cutaway,
    &'a ChildOf,
    &'a Aabb,
    &'a Mesh3d,
    Option<&'a Transform>,
    Has<super::workshop_section::StreetSection>,
);

type NonGridShellQuery<'a> = (
    Entity,
    &'a NonGridShellPiece,
    &'a ChildOf,
    Option<&'a Transform>,
    Option<&'a Aabb>,
    Option<&'a Mesh3d>,
    Option<&'a Children>,
);

type ShellChildMeshQuery<'a> = (&'a Mesh3d, Option<&'a Aabb>, Option<&'a Transform>);

fn collect_active_floor_probes(
    expedition: Option<&crate::Expedition>,
    base_probes: &[Vec3],
) -> (Vec<Vec3>, Option<u64>, bool) {
    let mut out = Vec::with_capacity(MAX_NON_GRID_PROBES);
    for &p in base_probes {
        if p.is_finite() && out.len() < MAX_NON_GRID_PROBES {
            out.push(p);
        }
    }
    let Some(exp) = expedition else {
        return (out, None, false);
    };
    if exp.force_exterior || exp.is_archviz() {
        return (out, None, false);
    }
    let world = &exp.world;
    let origin = super::ground(exp.render_origin);
    let level = world.player_level();
    let active_ng = world.active_non_grid_building();
    let active_ng_id = active_ng.map(|b| b.id);
    let mut indoor_active = active_ng.is_some();

    if let Some(plan) = world.active_building_plan() {
        indoor_active = true;
        let pad_y = super::cellar::parcel_pad_y(world, plan.id);
        let elev_y = pad_y + crate::explorer_elevation(world) + 0.25;
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        let floor_cells = plan
            .resolved_storeys
            .as_deref()
            .and_then(|s| s.floor(level))
            .map(|f| f.cells.as_slice());
        if let Some(cells) = floor_cells
            && !cells.is_empty()
        {
            for c in cells {
                let gx = c.point.x as f32 - origin.x;
                let gz = c.point.y as f32 - origin.z;
                min_x = min_x.min(gx);
                max_x = max_x.max(gx);
                min_z = min_z.min(gz);
                max_z = max_z.max(gz);
            }
        } else {
            for &pt in &plan.tiles {
                let gx = pt.x as f32 - origin.x;
                let gz = pt.y as f32 - origin.z;
                min_x = min_x.min(gx);
                max_x = max_x.max(gx);
                min_z = min_z.min(gz);
                max_z = max_z.max(gz);
            }
        }
        if min_x.is_finite() && min_z.is_finite() {
            let cx = 0.5 * (min_x + max_x);
            let cz = 0.5 * (min_z + max_z);
            let mut push_unique = |s: Vec3| {
                if out.len() < MAX_NON_GRID_PROBES
                    && out.iter().all(|p| p.distance_squared(s) > 0.25)
                {
                    out.push(s);
                }
            };
            // On `v400` (`geology_v3`), ground-floor visits (`level == 0`) ground the explorer &
            // ISO camera onto `terrain_y` while `NonGridShell` neighbors sit on `terrain_y`.
            // Probe that grounded floor plane first when it sits above `pad_y`, plus the exact
            // `storey_y` plane (`pad_y + explorer_elevation`) so both ground & multi-storey visits
            // cut every occluding `v400` shell cleanly.
            let surf_y = super::terrain_y(world, exp.render_origin, cx, cz) + 0.25;
            if level == 0 && (surf_y - elev_y).abs() > 0.5 {
                for s in [
                    Vec3::new(cx, surf_y, cz),
                    Vec3::new(min_x, surf_y, min_z),
                    Vec3::new(max_x, surf_y, min_z),
                    Vec3::new(min_x, surf_y, max_z),
                    Vec3::new(max_x, surf_y, max_z),
                    Vec3::new(cx, surf_y + 1.25, cz),
                ] {
                    push_unique(s);
                }
            }
            for s in [
                Vec3::new(cx, elev_y, cz),
                Vec3::new(min_x, elev_y, min_z),
                Vec3::new(max_x, elev_y, min_z),
                Vec3::new(min_x, elev_y, max_z),
                Vec3::new(max_x, elev_y, max_z),
                Vec3::new(cx, elev_y + 1.25, cz),
                Vec3::new(max_x, elev_y + 1.25, max_z),
                Vec3::new(min_x, elev_y + 1.25, max_z),
                Vec3::new(max_x, elev_y + 1.25, min_z),
            ] {
                push_unique(s);
            }
        }
    } else if let Some(b) = active_ng {
        let floor_y = super::non_grid::non_grid_floor_y(world, &b, level) + 0.25;
        let cx = (b.obb.center[0] - f64::from(exp.render_origin.x)) as f32;
        let cz = (b.obb.center[1] - f64::from(exp.render_origin.y)) as f32;
        let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
        let hx = (b.obb.half_extents[0] as f32 * 0.88).max(0.5);
        let hz = (b.obb.half_extents[1] as f32 * 0.88).max(0.5);
        let center = Vec3::new(cx, floor_y, cz);
        let samples = [
            center,
            center + rot * Vec3::new(-hx, 0.0, -hz),
            center + rot * Vec3::new(hx, 0.0, -hz),
            center + rot * Vec3::new(-hx, 0.0, hz),
            center + rot * Vec3::new(hx, 0.0, hz),
            center + Vec3::Y * 1.25,
            center + rot * Vec3::new(hx, 1.25, hz),
        ];
        for s in samples {
            if out.len() >= MAX_NON_GRID_PROBES {
                break;
            }
            if out.iter().all(|p| p.distance_squared(s) > 0.25) {
                out.push(s);
            }
        }
    }

    (out, active_ng_id, indoor_active)
}

/// Read local transforms after rebase and streaming. Current visibility plays
/// no part in the solve, so an already hidden foreground remains eligible.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn solve_foreground(
    mut foreground: ResMut<ForegroundCutaway>,
    expedition: Option<Res<crate::Expedition>>,
    camera: Query<&Transform, With<Camera3d>>,
    parents: Query<&Transform>,
    pieces: Query<Exterior>,
    non_grid_shells: Query<NonGridShellQuery>,
    shell_child_meshes: Query<
        ShellChildMeshQuery,
        (Without<RegionalOccluder>, Without<NonGridShellPiece>),
    >,
    meshes: Res<Assets<Mesh>>,
) {
    let subject = foreground.subject;
    let (ng_probes, active_ng_id, indoor_active) =
        collect_active_floor_probes(expedition.as_deref(), &foreground.probes);
    if foreground.probes.is_empty() && ng_probes.is_empty() {
        foreground.idle();
        return;
    }
    let Ok(camera) = camera.single() else {
        foreground.idle();
        return;
    };
    let started = Instant::now();
    // Preserve exact legacy probe slice when supplied; fall back to synthesized active
    // non-grid interior probes when standing inside a `v400` building without legacy probes.
    let legacy_probe_slice: &[Vec3] = if !foreground.probes.is_empty() {
        &foreground.probes
    } else {
        &ng_probes[..ng_probes.len().min(MAX_PROBES)]
    };
    let view = View::new(subject, legacy_probe_slice, camera);
    let mut sights = [None; MAX_PROBES];
    let mut fan_bounds = Bounds::empty();
    for (slot, &probe) in sights.iter_mut().zip(&view.probes[..view.probe_count]) {
        let distance = view.camera_plane - probe.dot(*view.back);
        if distance > SUBJECT_CLEARANCE {
            let start = probe + distance * *view.back;
            *slot = Some(Sight {
                ray: Ray3d::new(start, -view.back),
                distance,
            });
            fan_bounds.include(start);
            fan_bounds.include(probe);
        }
    }
    let probe_count = sights.iter().flatten().count();

    let mut ng_sights = [None; MAX_NON_GRID_PROBES];
    let mut ng_fan_bounds = Bounds::empty();
    for (slot, &probe) in ng_sights.iter_mut().zip(ng_probes.iter()) {
        let base_distance = view.camera_plane - probe.dot(*view.back);
        if base_distance > SUBJECT_CLEARANCE {
            let distance = base_distance + NON_GRID_ORTHO_PULLBACK_M;
            let start = probe + distance * *view.back;
            *slot = Some(Sight {
                ray: Ray3d::new(start, -view.back),
                distance,
            });
            ng_fan_bounds.include(start);
            ng_fan_bounds.include(probe);
        }
    }
    let ng_probe_count = ng_sights.iter().flatten().count();
    if probe_count == 0 && ng_probe_count == 0 {
        foreground.idle();
        return;
    }

    let mut candidates = std::mem::take(&mut foreground.scratch_pieces);
    candidates.clear();
    let mut scanned = 0;
    for (entity, occluder, cutaway, root, bounds, mesh, local, street_section) in &pieces {
        scanned += 1;
        // Outside a one-storey building the existing occlusion cue can show the
        // walker through the shell. Removing its only roof or wall would expose
        // an unfurnished foundation before the player actually enters.
        if (subject.is_none() && !indoor_active && (occluder.storeys == 1 || street_section))
            || (occluder.level <= 0 && (subject.is_some() || indoor_active))
            || cutaway.inside
            || Some(cutaway.building) == subject
        {
            continue;
        }
        let Ok(parent) = parents.get(root.parent()) else {
            continue;
        };
        let parent = parent.compute_affine();
        let transform = local.map_or(parent, |local| parent * local.compute_affine());
        if !fan_bounds.intersects(*bounds, &transform) || meshes.get(&mesh.0).is_none() {
            continue;
        }
        candidates.push(Piece {
            entity,
            building: cutaway.building,
            level: occluder.level,
            transform,
            bounds: *bounds,
            mesh: mesh.0.id(),
        });
    }
    candidates.sort_unstable_by_key(|piece| (piece.building, piece.level, piece.entity.to_bits()));

    let mut ng_candidates = std::mem::take(&mut foreground.scratch_non_grid_pieces);
    ng_candidates.clear();
    if ng_probe_count > 0 {
        let allow_all_heights = subject.is_some() || indoor_active;
        for (entity, shell, root, local, own_bounds, own_mesh, children) in &non_grid_shells {
            scanned += 1;
            if active_ng_id == Some(shell.0) {
                continue;
            }
            let Ok(parent) = parents.get(root.parent()) else {
                continue;
            };
            let parent_affine = parent.compute_affine();
            let shell_affine = local.map_or(parent_affine, |local| {
                parent_affine * local.compute_affine()
            });

            let mut push_mesh = |mesh_entity: Entity,
                                 mesh_handle: &Mesh3d,
                                 aabb_opt: Option<&Aabb>,
                                 mesh_affine: Affine3A| {
                let Some(mesh_asset) = meshes.get(&mesh_handle.0) else {
                    return;
                };
                let Some(bounds) = aabb_opt.copied().or_else(|| mesh_bounds(mesh_asset)) else {
                    return;
                };
                if !allow_all_heights
                    && bounds.half_extents.y * 2.0 < OUTDOOR_MIN_NON_GRID_CUT_HEIGHT_M
                {
                    return;
                }
                if !ng_fan_bounds.intersects(bounds, &mesh_affine) {
                    return;
                }
                ng_candidates.push(NonGridPiece {
                    entity: mesh_entity,
                    building_id: shell.0,
                    transform: mesh_affine,
                    bounds,
                    mesh: mesh_handle.0.id(),
                });
            };

            if let Some(mesh_handle) = own_mesh {
                push_mesh(entity, mesh_handle, own_bounds, shell_affine);
            }
            if let Some(children) = children {
                for child in children.iter() {
                    if let Ok((child_mesh, child_aabb, child_tf)) = shell_child_meshes.get(child) {
                        let child_affine =
                            child_tf.map_or(shell_affine, |tf| shell_affine * tf.compute_affine());
                        push_mesh(child, child_mesh, child_aabb, child_affine);
                    }
                }
            }
        }
        ng_candidates.sort_unstable_by_key(|p| (p.building_id, p.entity.to_bits()));
    }

    let ng_key = NonGridViewKey::new(&ng_probes, active_ng_id, indoor_active);
    foreground.stats.scanned_pieces += scanned;
    if foreground.cached_view.as_ref() == Some(&view)
        && foreground.cached_ng_key.as_ref() == Some(&ng_key)
        && foreground.cached_pieces == candidates
        && foreground.cached_non_grid_pieces == ng_candidates
        && !meshes.is_changed()
    {
        foreground.stats.cache_hits += 1;
    } else {
        let mut limits = std::mem::take(&mut foreground.next);
        limits.clear();
        let mut ng_hidden = std::mem::take(&mut foreground.next_non_grid);
        ng_hidden.clear();
        let mut measured = select_limits(&sights, &candidates, &meshes, &mut limits);
        let ng_measured =
            select_non_grid_hidden(&ng_sights, &ng_candidates, &meshes, &mut ng_hidden);
        measured.tests += ng_measured.tests;
        measured.hits += ng_measured.hits;
        if probe_count == 0 {
            measured.blocked |= ng_measured.blocked;
        }
        foreground.adopt(
            view,
            ng_key,
            &mut candidates,
            &mut limits,
            &mut ng_candidates,
            &mut ng_hidden,
            probe_count.max(ng_probe_count),
            measured,
        );
        foreground.next = limits;
        foreground.next_non_grid = ng_hidden;
    }
    foreground.scratch_pieces = candidates;
    foreground.scratch_non_grid_pieces = ng_candidates;
    foreground.finish_frame(started);
}

#[derive(PartialEq)]
struct NonGridViewKey {
    probes: [Vec3; MAX_NON_GRID_PROBES],
    probe_count: usize,
    active_ng_id: Option<u64>,
    indoor_active: bool,
}

impl NonGridViewKey {
    fn new(probes: &[Vec3], active_ng_id: Option<u64>, indoor_active: bool) -> Self {
        let mut stored = [Vec3::ZERO; MAX_NON_GRID_PROBES];
        let count = probes.len().min(MAX_NON_GRID_PROBES);
        stored[..count].copy_from_slice(&probes[..count]);
        Self {
            probes: stored,
            probe_count: count,
            active_ng_id,
            indoor_active,
        }
    }
}

struct NonGridPiece {
    entity: Entity,
    building_id: u64,
    transform: Affine3A,
    bounds: Aabb,
    mesh: AssetId<Mesh>,
}

impl PartialEq for NonGridPiece {
    fn eq(&self, other: &Self) -> bool {
        self.entity == other.entity
            && self.building_id == other.building_id
            && self.transform == other.transform
            && self.mesh == other.mesh
            && self.bounds.center == other.bounds.center
            && self.bounds.half_extents == other.bounds.half_extents
    }
}

#[derive(PartialEq)]
struct View {
    subject: Option<Point>,
    probes: [Vec3; MAX_PROBES],
    probe_count: usize,
    back: Dir3,
    camera_plane: f32,
}

impl View {
    fn new(subject: Option<Point>, probes: &[Vec3], camera: &Transform) -> Self {
        let mut stored = [Vec3::ZERO; MAX_PROBES];
        stored[..probes.len()].copy_from_slice(probes);
        let back = camera.back();
        Self {
            subject,
            probes: stored,
            probe_count: probes.len(),
            back,
            camera_plane: camera.translation.dot(*back),
        }
    }
}

#[derive(Clone, Copy)]
struct Sight {
    ray: Ray3d,
    distance: f32,
}

struct Bounds {
    min: Vec3,
    max: Vec3,
}

impl Bounds {
    fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    fn include(&mut self, point: Vec3) {
        self.min = self.min.min(point);
        self.max = self.max.max(point);
    }

    fn intersects(&self, bounds: Aabb, transform: &Affine3A) -> bool {
        let center = transform.transform_point3a(bounds.center);
        let half = bounds.half_extents;
        let radius = transform.matrix3.x_axis.abs() * half.x
            + transform.matrix3.y_axis.abs() * half.y
            + transform.matrix3.z_axis.abs() * half.z;
        let min = Vec3::from(center - radius);
        let max = Vec3::from(center + radius);
        self.min.cmple(max).all() && self.max.cmpge(min).all()
    }
}

struct Piece {
    entity: Entity,
    building: Point,
    level: i8,
    transform: Affine3A,
    bounds: Aabb,
    mesh: AssetId<Mesh>,
}

impl PartialEq for Piece {
    fn eq(&self, other: &Self) -> bool {
        self.entity == other.entity
            && self.building == other.building
            && self.level == other.level
            && self.transform == other.transform
            && self.mesh == other.mesh
            && self.bounds.center == other.bounds.center
            && self.bounds.half_extents == other.bounds.half_extents
    }
}

#[derive(Default)]
struct SolveStats {
    blocked: u8,
    tests: u64,
    hits: u64,
}

fn select_limits(
    sights: &[Option<Sight>; MAX_PROBES],
    pieces: &[Piece],
    meshes: &Assets<Mesh>,
    limits: &mut BTreeMap<Point, i8>,
) -> SolveStats {
    let mut counts = SolveStats::default();
    for piece in pieces {
        let Some(mesh) = meshes.get(piece.mesh) else {
            continue;
        };
        for (index, sight) in sights.iter().enumerate() {
            let Some(sight) = sight else { continue };
            let seen = counts.blocked & (1 << index) != 0;
            if seen
                && limits
                    .get(&piece.building)
                    .is_some_and(|&first| first <= piece.level)
            {
                continue;
            }
            if ray_aabb_intersection_3d(sight.ray, &piece.bounds.into(), &piece.transform)
                .is_none_or(|entry| entry >= sight.distance - SUBJECT_CLEARANCE)
            {
                continue;
            }
            counts.tests += 1;
            if exterior_blocks_actor(mesh, &piece.transform, sight.ray, sight.distance) {
                counts.hits += 1;
                counts.blocked |= 1 << index;
                limits
                    .entry(piece.building)
                    .and_modify(|level| *level = (*level).min(piece.level))
                    .or_insert(piece.level);
            }
        }
    }
    counts
}

fn select_non_grid_hidden(
    sights: &[Option<Sight>; MAX_NON_GRID_PROBES],
    pieces: &[NonGridPiece],
    meshes: &Assets<Mesh>,
    hidden: &mut BTreeSet<u64>,
) -> SolveStats {
    let mut counts = SolveStats::default();
    for piece in pieces {
        if hidden.contains(&piece.building_id) {
            continue;
        }
        let Some(mesh) = meshes.get(piece.mesh) else {
            continue;
        };
        for (index, sight) in sights.iter().enumerate() {
            let Some(sight) = sight else { continue };
            if ray_aabb_intersection_3d(sight.ray, &piece.bounds.into(), &piece.transform)
                .is_none_or(|entry| entry >= sight.distance - SUBJECT_CLEARANCE)
            {
                continue;
            }
            counts.tests += 1;
            if exterior_blocks_actor(mesh, &piece.transform, sight.ray, sight.distance) {
                counts.hits += 1;
                if index < 8 {
                    counts.blocked |= 1 << index;
                }
                hidden.insert(piece.building_id);
                break;
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::super::Batch;
    use super::*;

    #[test]
    fn foreground_cuts_are_independent_and_stable_after_rebase() {
        let (mut app, camera) = setup();
        let subject = Point::new(-30, 24);
        let near = Point::new(-30, 25);
        let far = Point::new(-31, 26);
        let adjacent = Point::new(-32, 25);
        let ground = Point::new(-33, 25);
        let mut roots = vec![camera];
        for (building, level, transform) in [
            (near, 3, Vec3::new(0.0, 0.0, 5.0)),
            (near, 1, Vec3::new(0.0, 0.0, 3.0)),
            (far, 2, Vec3::new(0.0, 0.0, 7.0)),
            (adjacent, 1, Vec3::new(2.0, 0.0, 3.0)),
            (ground, 0, Vec3::new(0.0, 0.0, 2.0)),
            (subject, 1, Vec3::new(0.0, 0.0, 6.0)),
        ] {
            let (root, _) = piece(&mut app, building, level, transform, &[Vec3::Y]);
            roots.push(root);
        }
        let probes = [Vec3::Y, Vec3::new(4.0, 1.0, 0.0)];
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(subject), &probes);
        app.update();
        app.update();
        {
            let result = app.world().resource::<ForegroundCutaway>();
            assert_eq!(result.limits(), &BTreeMap::from([(near, 1), (far, 2)]));
            assert!(result.hidden(near, 4));
            assert!(!result.hidden(near, 0));
            assert!(!result.hidden(adjacent, 1));
            let counts = result.stats();
            assert_eq!(counts.cache_hits, 1);
            assert_eq!(counts.full_solves, 1);
            assert_eq!(counts.last_probe_count, 2);
            assert_eq!(counts.last_hit_probes, 1);
            assert_eq!(counts.peak_hidden_buildings, 2);
        }
        let shift = Vec3::new(-24.0, 0.0, 48.0);
        for entity in roots {
            app.world_mut()
                .get_mut::<Transform>(entity)
                .unwrap()
                .translation += shift;
        }
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(subject), &probes.map(|point| point + shift));
        app.update();
        let result = app.world().resource::<ForegroundCutaway>();
        assert_eq!(result.limits(), &BTreeMap::from([(near, 1), (far, 2)]));
        assert_eq!(result.stats().full_solves, 2);

        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(None, &[]);
        app.update();
        app.update();
        let result = app.world().resource::<ForegroundCutaway>();
        assert!(result.limits().is_empty());
        assert_eq!(result.stats().idle_frames, 2);
        assert_eq!(result.stats().restored_buildings, 2);
        assert_eq!(result.stats().last_probe_count, 0);
    }

    #[test]
    fn an_outdoor_walker_keeps_a_one_storey_shell_until_entry() {
        let (mut app, _) = setup();
        let house = Point::new(-25, 42);
        for level in [0, 1] {
            let (_, entity) = piece(&mut app, house, level, Vec3::Z * 3.0, &[Vec3::Y]);
            app.world_mut()
                .get_mut::<RegionalOccluder>(entity)
                .unwrap()
                .storeys = 1;
        }
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(None, &[Vec3::Y]);
        app.update();
        assert!(
            app.world()
                .resource::<ForegroundCutaway>()
                .limits()
                .is_empty()
        );

        // A neighboring roof can still be cut when it obscures an occupied room.
        let neighbor = Point::new(-24, 42);
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(neighbor), &[Vec3::Y]);
        app.update();
        let cut = app.world().resource::<ForegroundCutaway>();
        assert!(cut.hidden(house, 1));
        assert!(!cut.hidden(house, 0));
    }

    #[test]
    fn walking_behind_a_street_front_reveals_the_player_then_restores_the_building() {
        let (mut app, _) = setup();
        let building = Point::new(-25, 42);
        piece(&mut app, building, 0, Vec3::Z * 3.0, &[Vec3::Y]);
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(None, &[Vec3::Y]);
        app.update();
        assert!(
            app.world()
                .resource::<ForegroundCutaway>()
                .hidden(building, 0)
        );
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(None, &[Vec3::Y + Vec3::X * 2.0]);
        app.update();
        assert!(
            app.world()
                .resource::<ForegroundCutaway>()
                .limits()
                .is_empty()
        );
    }

    #[test]
    fn aabb_gaps_and_geometry_behind_room_do_not_hide_a_building() {
        let (mut app, _) = setup();
        let subject = Point::new(30, -30);
        let adjacent = Point::new(30, -29);
        piece(
            &mut app,
            adjacent,
            1,
            Vec3::new(0.0, 0.0, 2.0),
            &[
                Vec3::new(-1.0, 1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(0.0, 1.0, -5.0),
            ],
        );
        let (_, blocker) = piece(&mut app, adjacent, 3, Vec3::new(0.0, 0.0, 4.0), &[Vec3::Y]);
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(subject), &[Vec3::Y]);
        app.update();
        assert!(
            app.world()
                .resource::<ForegroundCutaway>()
                .hidden(adjacent, 3)
        );
        app.world_mut().entity_mut(blocker).despawn();
        app.update();
        let result = app.world().resource::<ForegroundCutaway>();
        assert!(!result.hidden(adjacent, 3));
        assert_eq!(result.stats().full_solves, 2);
        assert_eq!(result.stats().last_hit_probes, 0);
        assert_eq!(result.stats().restored_buildings, 1);
    }

    #[test]
    fn non_grid_shell_child_meshes_cut_when_blocking_active_floor_and_restore_on_exit() {
        let (mut app, _) = setup();
        let subject = Point::new(62944, -212289);
        let blocking_id = 0x400_0001_u64;
        let aside_id = 0x400_0002_u64;
        let behind_id = 0x400_0003_u64;

        let spawn_ng_shell = |app: &mut App, building_id: u64, origin: Vec3, center: Vec3| {
            let mut batch = Batch::default();
            batch.box_at(center, Vec3::new(3.0, 6.0, 3.0), [1.0; 4]);
            let bounds =
                Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array)).unwrap();
            let world = app.world_mut();
            let mesh = world.resource_mut::<Assets<Mesh>>().add(batch.into_mesh());
            let chunk_root = world.spawn(Transform::from_translation(origin)).id();
            // Mirrors live `Batch::spawn` + `BuiltPiece::NonGridShell`: parent holds
            // `NonGridShellPiece(id)` without a direct `Mesh3d`, while child holds the surface mesh.
            let shell = world
                .spawn((
                    NonGridShellPiece(building_id),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(chunk_root),
                ))
                .id();
            world.spawn((Mesh3d(mesh), bounds, Transform::IDENTITY, ChildOf(shell)));
            shell
        };

        // Blocking `v400` shell sits between Floor +3 probe `(0, 1, 0)` and camera `(0, 1, 12)`.
        spawn_ng_shell(
            &mut app,
            blocking_id,
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::Y * 3.0,
        );
        // Side neighbor does not overlap sight ray.
        spawn_ng_shell(&mut app, aside_id, Vec3::new(8.0, 0.0, 5.0), Vec3::Y * 3.0);
        // Behind neighbor sits behind the active floor (`z < 0`).
        spawn_ng_shell(
            &mut app,
            behind_id,
            Vec3::new(0.0, 0.0, -5.0),
            Vec3::Y * 3.0,
        );

        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(subject), &[Vec3::Y]);
        app.update();
        app.update();
        {
            let result = app.world().resource::<ForegroundCutaway>();
            assert!(
                result.hidden_non_grid(blocking_id),
                "blocking v400 NonGridShellPiece child mesh must be cut"
            );
            assert!(!result.hidden_non_grid(aside_id));
            assert!(!result.hidden_non_grid(behind_id));
            assert_eq!(result.stats().cache_hits, 1);
            assert_eq!(result.stats().full_solves, 1);
        }

        // Stepping out / clearing subject restores the `v400` shell cleanly.
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(None, &[]);
        app.update();
        let result = app.world().resource::<ForegroundCutaway>();
        assert!(!result.hidden_non_grid(blocking_id));
        assert!(result.hidden_non_grid_ids().is_empty());
        assert_eq!(result.stats().restored_buildings, 1);
    }

    #[test]
    fn v400_seed42_apartment_and_home_iso_cut_every_occluding_non_grid_shell() {
        use crate::{CAMERA_OFFSET, Options, build_ordinary_expedition, explorer_elevation};

        for visit in ["apartment", "home"] {
            let opts = Options::parse_args(
                ["--seed", "42", "--visit", visit, "--camera-mode", "iso"]
                    .into_iter()
                    .map(String::from),
            )
            .expect("parse v400 visit options");
            let mut exp = build_ordinary_expedition(&opts).expect("build v400 expedition");
            assert_eq!(
                exp.world.generation_version(),
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
                "{visit}: must build real v400 world"
            );
            let active_plan = exp
                .world
                .active_building_plan()
                .expect("active legacy building")
                .clone();
            let level = exp.world.player_level();
            if visit == "apartment" {
                assert!(
                    level > 0,
                    "apartment visit must land on an upper storey, got level={level}"
                );
            }
            let player = exp.world.player();
            let origin = player.chunk().origin();
            exp.render_origin = origin;
            let player_xz = super::super::ground_rel(player, origin);
            let focus_y = if level == 0 {
                super::super::terrain_y(&exp.world, origin, player_xz.x, player_xz.z) + 0.25
            } else {
                super::super::cellar::parcel_pad_y(&exp.world, active_plan.id)
                    + explorer_elevation(&exp.world)
                    + 0.25
            };
            let player_local = player_xz + Vec3::Y * focus_y;

            // Build the real `Lod::Near` 5x5 chunk `NonGridShell` pieces around the player (`v400`).
            let mut app = App::new();
            app.init_resource::<Assets<Mesh>>()
                .init_resource::<ForegroundCutaway>()
                .init_resource::<super::super::CutawayEpoch>()
                .add_systems(
                    Update,
                    (
                        solve_foreground,
                        super::super::update_cutaway,
                        super::super::face_exterior_detail,
                    )
                        .chain(),
                );

            // Position the ISO camera at `CAMERA_OFFSET` looking at the active floor.
            let cam_tf = Transform::from_translation(player_local + CAMERA_OFFSET)
                .looking_at(player_local, Vec3::Y);
            app.world_mut().spawn((Camera3d::default(), cam_tf));

            let mut spawned_shells = Vec::new();
            let p_chunk = player.chunk();
            let kit = super::super::Kit::default();
            let pinned = exp.world.pinned_legacy_building();
            if let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() {
                for dz in -2..=2 {
                    for dx in -2..=2 {
                        let cc = worldgen::ChunkCoord::new(p_chunk.x + dx, p_chunk.y + dz);
                        let cc_lod = crate::streaming::chunk_lod(
                            crate::streaming::chunk_distance(cc, super::super::ground(player)),
                            1.0,
                            None,
                        );
                        let mut geom = super::super::ChunkGeometry::default();
                        geom.relief = region.terrain_surface(cc);
                        let mut pieces = Vec::new();
                        super::super::non_grid::emit_non_grid_buildings(
                            &mut geom,
                            &mut pieces,
                            &exp.world,
                            region,
                            cc,
                            cc_lod,
                            pinned,
                            &kit,
                            false,
                        );
                        let chunk_origin = super::super::ground_rel(cc.origin(), origin);
                        let chunk_root = app
                            .world_mut()
                            .spawn(Transform::from_translation(chunk_origin))
                            .id();
                        for piece in pieces {
                            if let super::super::chunk::BuiltPiece::NonGridShell {
                                building_id,
                                batch,
                                ..
                            } = piece
                            {
                                let mesh = batch.into_mesh();
                                let Some(bounds) = mesh_bounds(&mesh) else {
                                    continue;
                                };
                                let handle =
                                    app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
                                let shell_ent = app
                                    .world_mut()
                                    .spawn((
                                        NonGridShellPiece(building_id),
                                        Transform::IDENTITY,
                                        Visibility::Inherited,
                                        ChildOf(chunk_root),
                                    ))
                                    .id();
                                app.world_mut().spawn((
                                    Mesh3d(handle),
                                    bounds,
                                    Transform::IDENTITY,
                                    ChildOf(shell_ent),
                                ));
                                spawned_shells.push((building_id, shell_ent, chunk_origin, dx, dz));
                            }
                        }
                    }
                }
            }
            app.insert_resource(exp);

            assert!(
                !spawned_shells.is_empty(),
                "{visit}: expected nearby v400 NonGridShellPiece neighbors on seed 42"
            );

            // Feed the active player/room probe into `ForegroundCutaway` and tick.
            app.world_mut()
                .resource_mut::<ForegroundCutaway>()
                .replace_subject(Some(active_plan.id), &[player_local]);
            app.update();

            // Verify zero remaining visible `NonGridShellPiece` blocks the camera-to-player sight ray.
            let back = cam_tf.back();
            let distance =
                (cam_tf.translation - player_local).dot(*back) + NON_GRID_ORTHO_PULLBACK_M;
            let ray = Ray3d::new(player_local + distance * *back, -back);
            let mut blocking_ids = Vec::new();
            for (bid, shell_ent, chunk_origin, _dx, _dz) in &spawned_shells {
                let vis = *app.world().get::<Visibility>(*shell_ent).unwrap();
                if vis == Visibility::Hidden {
                    continue;
                }
                let children: Vec<Entity> = app
                    .world()
                    .get::<Children>(*shell_ent)
                    .map(|c| c.iter().collect())
                    .unwrap_or_default();
                let xf = Transform::from_translation(*chunk_origin).compute_affine();
                for child in children {
                    if let Some(m3d) = app.world().get::<Mesh3d>(child)
                        && let Some(mesh) = app.world().resource::<Assets<Mesh>>().get(&m3d.0)
                        && exterior_blocks_actor(mesh, &xf, ray, distance)
                    {
                        blocking_ids.push(*bid);
                        break;
                    }
                }
            }
            assert!(
                blocking_ids.is_empty(),
                "{visit}: visible NonGridShellPiece(s) {blocking_ids:?} still block ISO sightline!"
            );
            let hidden_ids = app
                .world()
                .resource::<ForegroundCutaway>()
                .hidden_non_grid_ids()
                .clone();
            if visit == "apartment" {
                assert!(
                    focus_y > 20.0,
                    "apartment Floor +3 must ground onto Seed 42 hillside (+41.37 m pad + storey), got focus_y={focus_y}"
                );
            } else {
                assert!(
                    !hidden_ids.is_empty(),
                    "{visit}: expected at least 1 occluding v400 NonGridShellPiece cut on seed 42"
                );
            }
        }
    }

    fn setup() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<ForegroundCutaway>()
            .add_systems(Update, solve_foreground);
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 1.0, 12.0)))
            .id();
        (app, camera)
    }

    fn piece(
        app: &mut App,
        building: Point,
        level: i8,
        origin: Vec3,
        boxes: &[Vec3],
    ) -> (Entity, Entity) {
        let mut batch = Batch::default();
        for &center in boxes {
            batch.box_at(center, Vec3::splat(0.75), [1.0; 4]);
        }
        let bounds =
            Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array)).unwrap();
        let world = app.world_mut();
        let mesh = world.resource_mut::<Assets<Mesh>>().add(batch.into_mesh());
        let root = world.spawn(Transform::from_translation(origin)).id();
        let entity = world
            .spawn((
                RegionalOccluder { level, storeys: 3 },
                Cutaway {
                    building,
                    inside: false,
                },
                bounds,
                Mesh3d(mesh),
                ChildOf(root),
                Visibility::Hidden,
            ))
            .id();
        (root, entity)
    }
}
