//! Live vegetation census for --profile-route. No registration systems,
//! queries or extra entity components run in the ordinary game.
use super::{
    distant_lod::{self, DistantLodState, LodRing},
    forest_aggregate::{self, FOREST_TILE_GRID_L1},
    outdoors::GrassWindMaterial,
};
use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use std::time::{Duration, Instant};

mod footprint;
pub(crate) use footprint::RouteView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Layer {
    Blades,
    Cards,
    Bark,
    Leaves,
    Inner,
    Outer,
}

#[derive(Component, Clone, Copy)]
struct Cost {
    layer: Layer,
    vertices: u32,
    triangles: u32,
    bytes: usize,
}

impl Cost {
    fn measure(layer: Layer, mesh: &Mesh) -> Self {
        let vertices = mesh.count_vertices();
        let indices = mesh.indices().map_or(vertices, |i| i.len());
        let bytes =
            mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len);
        Self {
            layer,
            vertices: vertices as u32,
            triangles: (indices / 3) as u32,
            bytes,
        }
    }
}

#[derive(Default, Serialize)]
struct Totals {
    instances: u32,
    visible: u32,
    vertices: u64,
    triangles: u64,
    visible_triangles: u64,
    unique_meshes: u32,
    mesh_bytes: u64,
}

impl Totals {
    fn add(&mut self, cost: Cost, visible: bool, unique: bool) {
        self.instances += 1;
        self.vertices += u64::from(cost.vertices);
        self.triangles += u64::from(cost.triangles);
        if visible {
            self.visible += 1;
            self.visible_triangles += u64::from(cost.triangles);
        }
        if unique {
            self.unique_meshes += 1;
            self.mesh_bytes += cost.bytes as u64;
        }
    }
}

#[derive(Default, Serialize)]
struct Sample {
    frame: u32,
    scene: Scene,
    blades: Totals,
    cards: Totals,
    bark: Totals,
    leaves: Totals,
    inner: Totals,
    outer: Totals,
    proxy_bytes_with_allowance: usize,
    canopy_cells: u64,
    estimated_stems: u64,
    tile_area_km2: f64,
    pending_tiles: usize,
    queued_tiles: Option<usize>,
    horizon_sectors: usize,
    census_us: u64,
}

/// Meshes competing for the same visibility pass, including non-vegetation.
/// Changes are for this frame only, not accumulated since the previous census.
#[derive(Default, Serialize)]
struct Scene {
    meshes: u32,
    visible: u32,
    changed_meshes: u32,
    changed_bounds: u32,
}

impl Sample {
    fn layer(&mut self, layer: Layer) -> &mut Totals {
        match layer {
            Layer::Blades => &mut self.blades,
            Layer::Cards => &mut self.cards,
            Layer::Bark => &mut self.bark,
            Layer::Leaves => &mut self.leaves,
            Layer::Inner => &mut self.inner,
            Layer::Outer => &mut self.outer,
        }
    }
}

/// The startup catalogue is fixed. Dynamic grass batches live only on
/// their entities, so their counters retire with the streamed chunk.
#[derive(Resource, Default)]
pub(super) struct Catalogue {
    fixed: FxHashMap<AssetId<Mesh>, Cost>,
    blades: Option<AssetId<GrassWindMaterial>>,
}

impl Catalogue {
    pub(super) fn remember(&mut self, layer: Layer, meshes: &Assets<Mesh>, handle: &Handle<Mesh>) {
        if let Some(mesh) = meshes.get(handle) {
            self.fixed.insert(handle.id(), Cost::measure(layer, mesh));
        }
    }
    pub(super) fn blade_material(&mut self, material: &Handle<GrassWindMaterial>) {
        self.blades = Some(material.id());
    }
}

#[allow(clippy::type_complexity)]
fn classify(
    mut commands: Commands,
    catalogue: Res<Catalogue>,
    meshes: Res<Assets<Mesh>>,
    added: Query<(Entity, &Mesh3d, Option<&MeshMaterial3d<GrassWindMaterial>>), Added<Mesh3d>>,
) {
    for (entity, mesh, material) in &added {
        if let Some(&cost) = catalogue.fixed.get(&mesh.id()) {
            commands.entity(entity).insert(cost);
        } else if let Some(material) = material
            && let Some(source) = meshes.get(&mesh.0)
        {
            let layer = if Some(material.0.id()) == catalogue.blades {
                Layer::Blades
            } else {
                Layer::Cards
            };
            commands.entity(entity).insert(Cost::measure(layer, source));
        }
    }
}

/// Observe the queue every rendered frame. The much heavier mesh inventory
/// runs only four times a second and can miss both completion and refill.
#[derive(Default, Serialize)]
struct TerrainClock {
    #[serde(skip)]
    start: Option<Duration>,
    elapsed_us: u64,
    known_us: u64,
    busy_us: u64,
    first_idle_us: Option<u64>,
    idle_since_us: Option<u64>,
    outstanding: Option<usize>,
    peak: usize,
}

impl TerrainClock {
    fn record(&mut self, now: Duration, outstanding: Option<usize>) {
        let start = *self.start.get_or_insert(now);
        let elapsed = now.saturating_sub(start).as_micros() as u64;
        let delta = elapsed.saturating_sub(self.elapsed_us);
        // Attribute the interval to the queue observed at its start.
        if let Some(previous) = self.outstanding {
            self.known_us += delta;
            if previous > 0 {
                self.busy_us += delta;
            }
        }
        self.elapsed_us = elapsed;
        self.outstanding = outstanding;
        if outstanding == Some(0) {
            self.first_idle_us.get_or_insert(elapsed);
            self.idle_since_us.get_or_insert(elapsed);
        } else {
            self.idle_since_us = None;
            self.peak = self.peak.max(outstanding.unwrap_or_default());
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Census {
    samples: Vec<Sample>,
    frame: u32,
    next: Duration,
    terrain: TerrainClock,
}

impl Census {
    pub(crate) fn report(&self) -> serde_json::Value {
        serde_json::json!({
            "visibility":"Bevy ViewVisibility across views, before GPU culling",
            "bytes":"vertex and index payload, counted once per mesh, excluding textures and allocator padding",
            "proxy_limits": {
                "inner_slots": distant_lod::MAX_RING2_TILES,
                "outer_slots": distant_lod::MAX_RING3_TILES,
                "woodland_stems_per_m2": worldgen::ecology::WOODLAND_STEMS_PER_M2,
                "outer_tile_area_m2": distant_lod::RING3_CELL_M.pow(2),
                "outer_cells_per_tile": FOREST_TILE_GRID_L1.pow(2),
                "outer_triangles_per_tile": forest_aggregate::max_terrain_forest_triangles(FOREST_TILE_GRID_L1),
                "outer_bytes_per_tile": forest_aggregate::max_terrain_forest_bytes(FOREST_TILE_GRID_L1),
                "shared_atlas_bytes": forest_aggregate::SHARED_SILHOUETTE_BYTES,
                "all_slots_bytes_with_allowance": distant_lod::FOREST_ALL_SLOTS_BYTES,
                "budget_bytes": forest_aggregate::DEFAULT_FOREST_VRAM_BUDGET_BYTES,
            },
            "terrain_clock":self.terrain,
            "samples":self.samples
        })
    }
}

fn measure(
    mut census: ResMut<Census>,
    observation: Res<crate::site_observation::Observation>,
    clock: Res<Time<Real>>,
    plants: Query<(&Mesh3d, &Cost, &ViewVisibility)>,
    scene: Query<(
        Ref<Mesh3d>,
        &ViewVisibility,
        Option<Ref<bevy::camera::primitives::Aabb>>,
    )>,
    state: Option<Res<DistantLodState>>,
) {
    if !observation.render_ready() {
        return;
    }
    census.frame += 1;
    let pending = state
        .as_deref()
        .map_or(0, |s| s.inflight_len() + s.ready_len());
    let queued = state.as_deref().and_then(DistantLodState::queued_tiles);
    census
        .terrain
        .record(clock.elapsed(), queued.map(|waiting| waiting + pending));
    if clock.elapsed() < census.next {
        return;
    }
    census.next = clock.elapsed() + Duration::from_millis(250);
    let started = Instant::now();
    let mut row = Sample {
        frame: census.frame,
        ..default()
    };
    for (mesh, visibility, bounds) in &scene {
        row.scene.meshes += 1;
        row.scene.visible += u32::from(visibility.get());
        row.scene.changed_meshes += u32::from(mesh.is_changed());
        row.scene.changed_bounds += u32::from(bounds.is_some_and(|b| b.is_changed()));
    }
    let mut seen = FxHashSet::default();
    for (mesh, &cost, visibility) in &plants {
        row.layer(cost.layer)
            .add(cost, visibility.get(), seen.insert(mesh.id()));
    }
    if let Some(state) = state {
        let ledger = state.forest_telemetry();
        row.proxy_bytes_with_allowance =
            ledger.vram_bytes + forest_aggregate::SHARED_SILHOUETTE_BYTES;
        row.canopy_cells = ledger.occupied_nodes;
        row.estimated_stems = ledger.represented_trees_total;
        row.tile_area_km2 = ledger.area_km2_covered;
        row.pending_tiles = pending;
        row.queued_tiles = queued;
        row.horizon_sectors = state.spawned_ring4_len();
        for (ring, entity, tile) in state.resident_forest() {
            let layer = match ring {
                LodRing::Ring2 => Layer::Inner,
                LodRing::Ring3 => Layer::Outer,
            };
            let cost = Cost {
                layer,
                vertices: tile.vertex_count,
                triangles: tile.index_count / 3,
                bytes: tile.payload_bytes(),
            };
            let visible = scene.get(entity).is_ok_and(|(_, v, _)| v.get());
            row.layer(layer).add(cost, visible, true);
        }
    }
    row.census_us = started.elapsed().as_micros() as u64;
    census.samples.push(row);
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Collection;

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Catalogue>()
        .init_resource::<Census>()
        .add_systems(Last, (classify, measure).chain().in_set(Collection));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_scales_with_instances_but_shared_storage_does_not() {
        let mesh = Mesh::from(Cuboid::default());
        let cost = Cost::measure(Layer::Leaves, &mesh);
        let mut totals = Totals::default();
        totals.add(cost, true, true);
        totals.add(cost, false, false);
        assert_eq!(totals.instances, 2);
        assert_eq!(totals.triangles, 24);
        assert_eq!(totals.visible_triangles, 12);
        assert_eq!(totals.unique_meshes, 1);
        assert_eq!(totals.mesh_bytes, cost.bytes as u64);
        assert!(cost.bytes > cost.vertices as usize * 12);
    }
    #[test]
    fn terrain_time_preserves_refills_and_unknown_intervals() {
        let mut clock = TerrainClock::default();
        for (t, depth) in [
            (2, None),
            (4, Some(3)),
            (9, Some(0)),
            (13, Some(5)),
            (14, None),
            (16, Some(0)),
            (19, Some(0)),
        ] {
            clock.record(Duration::from_micros(t), depth);
        }
        assert_eq!(
            (clock.elapsed_us, clock.known_us, clock.busy_us),
            (17, 13, 6)
        );
        assert_eq!(clock.peak, 5);
        assert_eq!(clock.first_idle_us, Some(7));
        assert_eq!(clock.idle_since_us, Some(14));
        clock.record(Duration::from_micros(24), None);
        assert_eq!(clock.idle_since_us, None);
        assert_eq!(clock.first_idle_us, Some(7));
    }
}
