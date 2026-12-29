//! Live vegetation census for --profile-route. No registration systems,
//! queries or extra entity components run in the ordinary game.
use super::{
    distant_lod::{self, DistantLodState, LodRing},
    forest_aggregate::{
        self, FOREST_INDEX_STRIDE_BYTES, FOREST_TILE_GRID_L1, FOREST_VERTEX_STRIDE_BYTES,
    },
    outdoors::GrassWindMaterial,
};
use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    census_us: u64,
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

#[derive(Resource, Default)]
pub(crate) struct Census {
    samples: Vec<Sample>,
    frame: u32,
    next: Duration,
}

impl Census {
    pub(crate) fn report(&self) -> serde_json::Value {
        serde_json::json!({
            "visibility":"Bevy ViewVisibility across views, before GPU culling",
            "bytes":"vertex and index payload, counted once per mesh, excluding textures and allocator padding",
            "proxy_limits": {
                "inner_slots": distant_lod::MAX_RING2_TILES,
                "outer_slots": distant_lod::MAX_RING3_TILES,
                "outer_tile_area_m2": distant_lod::RING3_CELL_M.pow(2),
                "outer_cells_per_tile": FOREST_TILE_GRID_L1.pow(2),
                "outer_triangles_per_tile": forest_aggregate::max_terrain_forest_triangles(FOREST_TILE_GRID_L1),
                "outer_bytes_per_tile": forest_aggregate::max_terrain_forest_bytes(FOREST_TILE_GRID_L1),
                "shared_atlas_bytes": forest_aggregate::SHARED_SILHOUETTE_BYTES,
                "all_slots_bytes_with_allowance": distant_lod::FOREST_ALL_SLOTS_BYTES,
                "budget_bytes": forest_aggregate::DEFAULT_FOREST_VRAM_BUDGET_BYTES,
            },
            "samples":self.samples
        })
    }
}

fn measure(
    mut census: ResMut<Census>,
    observation: Res<crate::site_observation::Observation>,
    clock: Res<Time<Real>>,
    plants: Query<(&Mesh3d, &Cost, &ViewVisibility)>,
    visible: Query<&ViewVisibility>,
    state: Option<Res<DistantLodState>>,
) {
    if !observation.render_ready() {
        return;
    }
    census.frame += 1;
    if clock.elapsed() < census.next {
        return;
    }
    census.next = clock.elapsed() + Duration::from_millis(250);
    let started = Instant::now();
    let mut row = Sample {
        frame: census.frame,
        ..default()
    };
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
        row.pending_tiles = state.inflight_len() + state.ready_len();
        for (ring, entity, tile) in state.resident_forest() {
            let layer = match ring {
                LodRing::Ring2 => Layer::Inner,
                LodRing::Ring3 => Layer::Outer,
            };
            let cost = Cost {
                layer,
                vertices: tile.vertex_count,
                triangles: tile.index_count / 3,
                bytes: tile.vertex_count as usize * FOREST_VERTEX_STRIDE_BYTES
                    + tile.index_count as usize * FOREST_INDEX_STRIDE_BYTES,
            };
            row.layer(layer)
                .add(cost, visible.get(entity).is_ok_and(|v| v.get()), true);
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
}
