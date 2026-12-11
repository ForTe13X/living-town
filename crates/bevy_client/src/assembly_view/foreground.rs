//! Foreground cuts for occupied rooms and nearby shop entrances.

use std::{collections::BTreeMap, time::Instant};

use bevy::{
    asset::AssetId, camera::primitives::Aabb, math::Affine3A,
    picking::mesh_picking::ray_cast::ray_aabb_intersection_3d, prelude::*,
};
use worldgen::Point;

use super::{Cutaway, RegionalOccluder, exterior_blocks_actor};

const MAX_PROBES: usize = 6;
const TIMING_WINDOW: usize = 256;
const SUBJECT_CLEARANCE: f32 = 0.025;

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
    cached_view: Option<View>,
    cached_pieces: Vec<Piece>,
    scratch_pieces: Vec<Piece>,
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
            cached_view: None,
            cached_pieces: Vec::new(),
            scratch_pieces: Vec::new(),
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
        if self.cached_view.take().is_some() {
            self.cached_pieces.clear();
            self.stats.restored_buildings += self.limits.len() as u64;
            self.limits.clear();
            self.stats.last_probe_count = 0;
            self.stats.last_hit_probes = 0;
        }
    }

    fn adopt(
        &mut self,
        view: View,
        pieces: &mut Vec<Piece>,
        limits: &mut BTreeMap<Point, i8>,
        probes: usize,
        stats: SolveStats,
    ) {
        let restored = self
            .limits
            .iter()
            .filter(|(building, old)| limits.get(building).is_none_or(|new| new > *old))
            .count();
        self.stats.restored_buildings += restored as u64;
        self.stats.peak_hidden_buildings = self.stats.peak_hidden_buildings.max(limits.len());
        self.stats.full_solves += 1;
        self.stats.broadphase_candidates += pieces.len() as u64;
        self.stats.exact_mesh_tests += stats.tests;
        self.stats.exact_mesh_hits += stats.hits;
        let hit_probes = stats.blocked.count_ones() as usize;
        self.stats.hit_probes += hit_probes as u64;
        self.stats.clear_probes += (probes - hit_probes) as u64;
        self.stats.last_probe_count = probes;
        self.stats.last_hit_probes = hit_probes;
        std::mem::swap(&mut self.limits, limits);
        std::mem::swap(&mut self.cached_pieces, pieces);
        self.cached_view = Some(view);
    }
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

/// Read local transforms after rebase and streaming. Current visibility plays
/// no part in the solve, so an already hidden foreground remains eligible.
pub(crate) fn solve_foreground(
    mut foreground: ResMut<ForegroundCutaway>,
    camera: Query<&Transform, With<Camera3d>>,
    parents: Query<&Transform>,
    pieces: Query<Exterior>,
    meshes: Res<Assets<Mesh>>,
) {
    let subject = foreground.subject;
    if foreground.probes.is_empty() {
        foreground.idle();
        return;
    }
    let Ok(camera) = camera.single() else {
        foreground.idle();
        return;
    };
    let started = Instant::now();
    let view = View::new(subject, &foreground.probes, camera);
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
    if probe_count == 0 {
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
        if (subject.is_none() && (occluder.storeys == 1 || street_section))
            || (occluder.level <= 0 && subject.is_some())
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
    foreground.stats.scanned_pieces += scanned;
    if foreground.cached_view.as_ref() == Some(&view)
        && foreground.cached_pieces == candidates
        && !meshes.is_changed()
    {
        foreground.stats.cache_hits += 1;
    } else {
        let mut limits = std::mem::take(&mut foreground.next);
        limits.clear();
        let measured = select_limits(&sights, &candidates, &meshes, &mut limits);
        foreground.adopt(view, &mut candidates, &mut limits, probe_count, measured);
        foreground.next = limits;
    }
    foreground.scratch_pieces = candidates;
    foreground.finish_frame(started);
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
