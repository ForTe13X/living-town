//! Chunk-local terrain, road, field, and building assembly.
use super::{assets::ChunkBuildConfig, *};
mod paving;
mod rail;

#[derive(Component, Clone, Copy, Debug)]
pub struct CurbsideLampAnchor(pub Vec3);

#[derive(Default)]
pub(super) struct ChunkGeometry {
    pub(super) ground: Batch,
    pub(super) substrate: substrate::Geometry,
    pub(super) relief: Option<Arc<TerrainSurface>>,
    pub(super) ground_surfaces: surfaces::SurfaceBatches,
    pub(super) habitat_trees: bool,
    pub(super) blended_road_shoulders: bool,
    pub(super) fitted_soils: bool,
    pub(super) pcg_v2: bool,
    pub(super) geology_v3: bool,
    pub(super) cellar_grade: cellar::GradeGeometry,
    // One lookup per floor cell. Exclude streets and gaps in irregular pads.
    floor_heights: rustc_hash::FxHashMap<Point, f32>,
    pub(super) foundation: Batch,
    pub(super) decor: Batch,
    pub(super) lamp_bulbs: Batch,
    pub(super) lamp_anchors: Vec<Vec3>,
    pub(super) models: Vec<ModelPlacement>,
    pub(super) outdoor_imports: Vec<ImportedFixture>,
    pub(super) outdoor_stock: Vec<outdoor_worktop::Worktop>,
    pub(super) bridge_spans: Vec<BridgeSpan>,
    pub(super) arterial: Option<arterial::ArterialSurface>,
    pub(super) suppress_legacy_road_paint: bool,
    pub(super) legacy_road_exclusions: std::sync::Arc<[worldgen::OrientedBox]>,
    pub(super) frontage_clear_pts: Vec<[f64; 2]>,
    pub(super) q013_sku_batch: sku_atlas::SkuAtlasBatch,
    pub(super) xpbd_cloth_patches: Vec<(cloth_sim::DynamicClothPatch, Transform, usize)>,
}

pub(in crate::assembly_view) fn pavement_fascia(
    batch: &mut Batch,
    center: Vec3,
    rotation: Quat,
    tint: Tint,
) {
    let at = |x, y| center + rotation * Vec3::new(x, y, -0.50);
    let first = batch.colors.len();
    batch.face(
        [
            at(0.5, -PAVEMENT_HEIGHT),
            at(-0.5, -PAVEMENT_HEIGHT),
            at(-0.5, 0.0),
            at(0.5, 0.0),
        ],
        tint,
    );
    // Vertical contact AO at road gutter (0.65 at bottom, 0.78 at curb top).
    for (idx, ao) in [(0, 0.65), (1, 0.65), (2, 0.78), (3, 0.78)] {
        if let Some(c) = batch.colors.get_mut(first + idx) {
            c[0] *= ao;
            c[1] *= ao;
            c[2] *= ao;
        }
    }
}

pub(crate) struct BuiltChunk {
    pub(crate) coord: ChunkCoord,
    pub(crate) lod: Lod,
    origin: Point,
    active: Option<Point>,
    geom: ChunkGeometry,
    pieces: Vec<BuiltPiece>,
    direct_plans: Vec<BuildingPlan>,
    pad_heights: std::collections::BTreeMap<Point, f32>,
    uses_substrate: bool,
    player_level: i8,
}

pub(super) enum BuiltPiece {
    Floors {
        building: Point,
        floors: surfaces::SurfaceBatches,
    },
    Commons {
        building: Point,
        fittings: Batch,
    },
    Entrance {
        building: Point,
        entrance: ExteriorLevels,
    },
    Building {
        building: Point,
        geometry: Box<BuildingGeometry>,
        work_address: Option<Box<worldgen::regional::WorksAddress>>,
        carton_link: Option<worldgen::regional::CorrugatedLink>,
        preserves: Option<worldgen::regional::PreservesMarket>,
    },
    CompoundFrontage {
        building: Point,
        frontage: Box<BuildingGeometry>,
    },
    NonGridShell {
        building_id: u64,
        batch: Box<Batch>,
        lamp_bulbs: Box<Batch>,
    },
    RotatedInteriorCutaway {
        batch: Box<Batch>,
    },
    RotatedInteriorArchViz {
        batch: Box<Batch>,
        lamp_bulbs: Box<Batch>,
        light_positions: Vec<Vec3>,
    },
}

pub fn draw_chunk(
    commands: &mut Commands,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    assets: &ViewAssets,
    meshes: &mut Assets<Mesh>,
    active: Option<Point>,
) -> Entity {
    let built = build_chunk_cpu(world, coord, lod, &assets.chunk_config(), active);
    commit_built_chunk(commands, meshes, assets, world, built)
}

/// Legacy grid building ID currently occupied or explicitly pinned by the player/observer.
/// Never suppressed by `non_grid_towns`, `megaprojects`, or `pcg_v2` chunk filters so active
/// multi-storey interiors (e.g. Seed 42 `--visit apartment` Floor +3) always build cleanly.
pub(crate) fn preserved_active_legacy_id(world: &Sandbox, active: Option<Point>) -> Option<Point> {
    if let Some(plan) = world.active_building_plan() {
        return Some(plan.id);
    }
    if let Some(id) = active {
        let is_non_grid_door = matches!(
            world.worldgen(),
            WorldSource::Region(region)
                if region.features().non_grid_towns
                    && region
                        .non_grid_building_at_door_or_interior(world.player())
                        .is_some()
        );
        if !is_non_grid_door && world.worldgen().building_id_at(id) == Some(id) {
            return Some(id);
        }
    }
    None
}

/// Authoritative terrain-grounded pad elevation for a kept/active legacy building under `pcg_v2`.
/// Falls back to local hillside `terrain_y` when `region.parcel_pad_at(building_id)` omits a
/// pinned/active building inside a `non_grid_towns` core (`extra_kept = None` in worldgen).
pub(crate) fn grounded_legacy_pad_y(world: &Sandbox, building_id: Point) -> f32 {
    let WorldSource::Region(region) = world.worldgen() else {
        return 0.0;
    };
    if !region.features().pcg_v2 {
        return 0.0;
    }
    if let Some(pad) = region.parcel_pad_at(building_id) {
        return pad.pad_cm as f32 * 0.01;
    }
    super::terrain_y(world, building_id, 0.0, 0.0)
}

pub(crate) fn build_chunk_cpu(
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    cfg: &ChunkBuildConfig,
    active: Option<Point>,
) -> BuiltChunk {
    let origin = coord.origin();
    let kit = &cfg.kit;
    let has_live = cfg.live;
    let uses_native_canopy = cfg.uses_native_canopy;
    let stitched_edges =
        world.generation_version() >= worldgen::regional::STITCHED_EDGE_REGION_GENERATOR_VERSION;
    let pcg_v2 =
        matches!(world.worldgen(), WorldSource::Region(region) if region.features().pcg_v2);
    let geology_v3 =
        matches!(world.worldgen(), WorldSource::Region(region) if region.features().geology_v3);
    let (bridge_spans, road_spans) = match world.worldgen() {
        WorldSource::Region(region) => (
            region.bridge_spans_in_chunk(coord),
            if stitched_edges {
                Vec::new()
            } else {
                region.road_spans_in_chunk(coord)
            },
        ),
        WorldSource::Expedition(_) => (Vec::new(), Vec::new()),
    };
    let mut plans = world.buildings_in_chunk(coord);
    let mut ng_suppressed_ids = std::collections::HashSet::new();
    let active_legacy_id = preserved_active_legacy_id(world, active);
    let ng_pinned = world.pinned_legacy_building().or(active_legacy_id);
    let is_protected_plan = |id: Point| ng_pinned == Some(id) || active_legacy_id == Some(id);
    if let WorldSource::Region(region) = world.worldgen() {
        plans.retain(|plan| region.airport(plan.id).is_none());
        if region.features().megaprojects {
            plans.retain(|plan| {
                if is_protected_plan(plan.id) {
                    return true;
                }
                if plan
                    .tiles
                    .iter()
                    .any(|&t| point_inside_megaproject_or_nts_region(region, t, 5.0, 0))
                {
                    ng_suppressed_ids.insert(plan.id);
                    false
                } else {
                    true
                }
            });
        }
        if region.features().non_grid_towns {
            plans.retain(|plan| {
                if is_protected_plan(plan.id) {
                    return true;
                }
                if region.is_legacy_building_suppressed(plan.id, ng_pinned) {
                    ng_suppressed_ids.insert(plan.id);
                    false
                } else {
                    true
                }
            });
        }
        if region.features().pcg_v2 {
            plans.retain(|plan| {
                if is_protected_plan(plan.id) {
                    return true;
                }
                let overlaps_q011 = plan.tiles.iter().any(|&t| {
                    super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(
                        t,
                        region,
                        t.chunk(),
                    )
                });
                if overlaps_q011 {
                    ng_suppressed_ids.insert(plan.id);
                    false
                } else {
                    true
                }
            });
        }
    }
    let compounds: Vec<_> = match world.worldgen() {
        WorldSource::Region(region) => region
            .compounds_in_chunk(coord)
            .filter(|c| !ng_suppressed_ids.contains(&c.stationery.entrance))
            .collect(),
        WorldSource::Expedition(_) => Vec::new(),
    };
    let seed = world.seed();
    let fitted_turf = substrate::uses_fitted_turf(world.generation_version());
    let courts =
        courts::ChunkCourts::new(coord, world.courts_in_chunk(coord), seed, kit, fitted_turf);
    let markets = market_pavilion::ChunkMarkets::new(world, coord);
    let market_receiving = market_receiving::ChunkReceiving::new(world, coord);
    let civic = civic::ChunkCivic::new(coord, world, kit);
    let fringe =
        fringe::ChunkFringe::new(coord, world.fringe_sites_in_chunk(coord), kit, fitted_turf);
    let estates = estate::ChunkEstate::new(
        coord,
        world.employment_estates_in_chunk(coord),
        kit,
        fitted_turf,
    );
    let district_drives = match world.worldgen() {
        WorldSource::Region(r) => r.district_driveways_in_chunk(coord),
        _ => Vec::new(),
    };
    let frontage_yards = match world.worldgen() {
        WorldSource::Region(r) => r.frontage_yards_in_chunk(coord),
        _ => Vec::new(),
    };
    let frontage_ops = match world.worldgen() {
        WorldSource::Region(region) => region.frontage_operations_in_chunk(coord),
        _ => Vec::new(),
    };
    let forecourts = match world.worldgen() {
        WorldSource::Region(region) => {
            let margin = i32::from(stitched_edges);
            region
                .neighborhood_forecourts()
                .filter(|court| {
                    court.min.x < origin.x + CHUNK_SIZE + margin
                        && court.max.x > origin.x - margin
                        && court.min.y < origin.y + CHUNK_SIZE + margin
                        && court.max.y > origin.y - margin
                })
                .map(|court| (court, region.design_school_at(court.hall)))
                .collect()
        }
        _ => Vec::new(),
    };
    let tracts = tract::ChunkTract::new(
        coord,
        world.settlement_tracts_in_chunk(coord),
        world.urban_districts_in_chunk(coord),
        forecourts,
        kit,
        world.generation_version(),
    );
    let curves = approach_curve::ChunkCurves::new(world, coord, kit);
    let industrial =
        industry::ChunkIndustry::new(coord, world.industrial_sites_in_chunk(coord), kit);
    let works_surfaces = work_block::surfaces(world, coord);
    let corner_commons = corner_commons::ChunkCorners::new(world, coord);
    let postal_yards: Vec<_> = postal::collection_yards(world)
        .map(|(_, yard)| yard)
        .filter(|yard| yard.apron.iter().any(|cell| cell.chunk() == coord))
        .collect();
    let mut geom = ChunkGeometry {
        habitat_trees: has_live,
        blended_road_shoulders: stitched_edges && has_live,
        fitted_soils: world.generation_version()
            >= worldgen::regional::SOIL_MATERIAL_REGION_GENERATOR_VERSION,
        pcg_v2,
        geology_v3,
        bridge_spans,
        relief: match world.worldgen() {
            WorldSource::Region(region) => region.terrain_surface(coord),
            WorldSource::Expedition(_) => None,
        },
        cellar_grade: cellar::GradeGeometry::for_chunk(coord, &plans),
        frontage_clear_pts: match world.worldgen() {
            WorldSource::Region(region) => region
                .street_plan(coord, world.pinned_legacy_building())
                .clearance
                .clone(),
            WorldSource::Expedition(_) => Vec::new(),
        },
        ..Default::default()
    };
    let mut pad_heights = std::collections::BTreeMap::new();
    if let WorldSource::Region(region) = world.worldgen()
        && pcg_v2
    {
        for pad in region.parcel_pads_in_chunk(coord) {
            let pad_y = pad.pad_cm as f32 * 0.01;
            pad_heights.insert(pad.building_id, pad_y);
            if let Some(plan) = plans.iter().find(|p| p.id == pad.building_id) {
                geom.record_floor(plan, coord, pad_y);
                cellar::draw_parcel_foundation(
                    &mut geom.foundation,
                    region,
                    &pad,
                    plan,
                    coord,
                    geom.relief.as_deref(),
                    kit,
                );
            }
        }
        // Kept/active legacy buildings inside a `non_grid_towns` core are omitted from
        // `region.parcel_pads_in_chunk(coord)` (`extra_kept = None`). Ground them onto local
        // terrain elevation so multi-storey cutaways (e.g. Seed 42 Apartments) never sink to 0 m.
        for plan in &plans {
            if pad_heights.contains_key(&plan.id) || !is_protected_plan(plan.id) {
                continue;
            }
            let pad_y = grounded_legacy_pad_y(world, plan.id);
            if pad_y.abs() > 1e-4 {
                pad_heights.insert(plan.id, pad_y);
                geom.record_floor(plan, coord, pad_y);
            }
        }
    }
    let pre_site_decor = geom.decor.positions.len();
    work_block::fence::draw(&mut geom.decor, world, coord, lod);
    tracts.civic_markers(&mut geom, world);
    work_block::loading::paint(&mut geom.decor, world, coord, lod);
    grain_elevator::draw(world, coord, lod, &mut geom);
    airport::draw_apron(world, coord, lod, &mut geom);
    airport_link::draw_stops(world, coord, lod, &mut geom);
    airport_coach::draw_fixtures(world, coord, lod, &mut geom, kit);
    subway_transfer::draw_fixtures(world, coord, lod, &mut geom);
    // Kit-supplied trees use the same stand locations as the native canopy.
    let non_grid_mask_early: Option<(
        Vec<worldgen::regional::NonGridRoadEdge>,
        Vec<worldgen::regional::NonGridParcel>,
    )> = match world.worldgen() {
        WorldSource::Region(region) if region.features().non_grid_towns => Some((
            region.non_grid_road_edges_in_chunk(coord),
            region.non_grid_parcels_in_chunk(coord),
        )),
        _ => None,
    };
    let q011_batch_early = match world.worldgen() {
        WorldSource::Region(region) if region.features().pcg_v2 => {
            Some(region.chunk_streaming_batch_view(coord))
        }
        _ => None,
    };
    if geom.habitat_trees && !uses_native_canopy {
        let tree_style = kit.style(Role::Tree);
        for stem in world.canopy_in_chunk(coord) {
            let pose = canopy::placement(&stem, coord);
            let stem_pt = Point::new(
                origin.x + pose.translation.x.round() as i32,
                origin.y + pose.translation.z.round() as i32,
            );
            if let Some((ref ng_roads, ref ng_parcels)) = non_grid_mask_early
                && tile_inside_non_grid_footprint(stem_pt, ng_roads, ng_parcels)
            {
                continue;
            }
            if let Some(ref q011_view) = q011_batch_early
                && super::non_grid::point_inside_q011_rural_footprint(stem_pt, q011_view)
            {
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(
                    stem_pt, region, coord,
                )
            {
                continue;
            }
            let placement = ModelPlacement {
                role: Role::Tree,
                origin: pose.translation,
                rotation: pose.rotation,
                scale: pose.scale.x,
            };
            if lod == Lod::Near {
                geom.models.push(placement);
            } else {
                let mut placement = placement;
                if let Some(relief) = &geom.relief {
                    placement.origin.y +=
                        super::terrain_surface_y(relief, placement.origin.x, placement.origin.z);
                }
                tree(&mut geom.decor, placement, tree_style, lod);
            }
        }
    }
    let pre_tile_decor = geom.decor.positions.len();
    let uses_substrate = has_live && substrate::enabled(world);
    let airport_turnout_soils = airport_link::draw_gateway_turnouts(world, coord, &mut geom);
    let county = match world.worldgen() {
        WorldSource::Region(region)
            if region.version() >= worldgen::regional::SURFACE_EDGE_REGION_GENERATOR_VERSION =>
        {
            Some(county_edges::ChunkCountyEdges::new(
                region.atlas(),
                coord,
                kit,
                |point| {
                    (!adjacent_grain_vehicle(region, point))
                        .then(|| region.county_edge_substrate(point))
                        .flatten()
                },
            ))
        }
        _ => None,
    };
    let ng_in_core = matches!(world.worldgen(), WorldSource::Region(region)
        if region.features().non_grid_towns && region.chunk_inside_non_grid_town_core(coord));
    let ng_road_exclusions = match world.worldgen() {
        WorldSource::Region(region) if region.features().non_grid_towns => {
            region.street_exclusions(coord, ng_pinned)
        }
        _ => std::sync::Arc::default(),
    };
    geom.legacy_road_exclusions = ng_road_exclusions.clone();
    let point_suppresses_legacy_road = |point: Point| -> bool {
        if ng_in_core {
            return true;
        }
        if worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
            &ng_road_exclusions,
            f64::from(point.x),
            f64::from(point.y),
            0.85,
        ) {
            return true;
        }
        if let WorldSource::Region(region) = world.worldgen()
            && region.features().urban_planning_v1
            && region.third_places().iter().any(|s| {
                point.x >= s.min.x - 1
                    && point.x <= s.max.x + 1
                    && point.y >= s.min.y - 1
                    && point.y <= s.max.y + 1
            })
        {
            return true;
        }
        false
    };
    let stitched = match world.worldgen() {
        WorldSource::Region(region) if stitched_edges && !ng_in_core => {
            let spans = region.stitched_edge_spans_in_chunk(coord);
            (!spans.is_empty()).then(|| {
                arterial::StitchedEdges::new(
                    coord,
                    spans,
                    kit,
                    |point| world.tile(point).terrain,
                    |point| {
                        (!curves.reserves(point)
                            && !adjacent_grain_vehicle(region, point)
                            && !point_suppresses_legacy_road(point))
                        .then(|| region.stitched_edge_substrate(point))
                        .flatten()
                    },
                )
            })
        }
        _ => None,
    };
    let river_ends = river_street_ends::ChunkEnds::new(world, coord, kit);
    let fitted_soil = |point| {
        airport_turnout_soils
            .get(&point)
            .copied()
            .or_else(|| match world.worldgen() {
                WorldSource::Region(region) => airport_coach::backing_terrain(region, point),
                WorldSource::Expedition(_) => None,
            })
            .or_else(|| county.as_ref()?.backing_terrain(point))
            .or_else(|| stitched.as_ref()?.backing_terrain(point))
            .or_else(|| river_ends.backing_terrain(point))
    };
    let landscape_tile = |point| {
        let mut tile = world.tile(point);
        if let Some(terrain) = fitted_soil(point) {
            tile.terrain = terrain;
        }
        tile
    };
    let landscape = world.atlas().map(|atlas| {
        landscape::Landscaping::sample(origin, kit, landscape_tile, |point| {
            atlas.sample(point).is_some_and(|sample| sample.water)
        })
        .with_substrate(
            uses_substrate.then_some(atlas),
            world.generation_version(),
            landscape_tile,
            || world.woodland_shelter_in_chunk(coord),
        )
    });
    if !road_spans.is_empty() && !ng_in_core {
        geom.arterial = Some(arterial::ArterialSurface::new(
            origin,
            road_spans,
            kit.style(Role::Road).color,
            |point| {
                if point_suppresses_legacy_road(point) {
                    return Terrain::Grass;
                }
                if point.chunk() == coord
                    && let Some(land) = &landscape
                    && fitted_soil(point).is_none()
                {
                    return land
                        .at(point.x - origin.x, point.y - origin.y)
                        .tile()
                        .terrain;
                }
                world.tile(point).terrain
            },
        ));
    }

    let motel_parcels = motel::within_chunk(world, coord);
    let park_fieldhouses = match world.worldgen() {
        WorldSource::Region(region)
            if world.generation_version()
                >= worldgen::regional::PARK_FIELDHOUSE_REGION_GENERATOR_VERSION =>
        {
            Some(region)
        }
        _ => None,
    };
    let (street_cover, ng_buildings_here) = match world.worldgen() {
        WorldSource::Region(region) if region.features().non_grid_towns => (
            Some(region.street_footprint(coord)),
            region
                .solid_non_grid_buildings_in_chunk(coord, ng_pinned)
                .collect::<Vec<_>>(),
        ),
        _ => (None, Vec::new()),
    };
    let has_megaprojects = matches!(world.worldgen(), WorldSource::Region(region)
        if region.features().megaprojects && !region.megaprojects_in_chunk(coord).is_empty());
    // Hoist the 3x3 neighbor `chunk_streaming_batch_view` lookups out of the 24x24 tile loop
    // (reducing 576 * 9 = 5,184 calls/chunk down to 9 calls/chunk).
    let neighbor_batch_views: Option<Vec<worldgen::regional::ChunkStreamingBatchView>> =
        match world.worldgen() {
            WorldSource::Region(region) if region.features().pcg_v2 => {
                let mut views = Vec::with_capacity(9);
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        let nc = ChunkCoord::new(coord.x + dx, coord.y + dz);
                        views.push(region.chunk_streaming_batch_view(nc));
                    }
                }
                Some(views)
            }
            _ => None,
        };
    let player_pt = world.player();
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let point = Point::new(origin.x + x, origin.y + z);
            let inside_open_cutaway = neighbor_batch_views.as_ref().is_some_and(|views| {
                let wx = f64::from(point.x) + 0.5;
                let wz = f64::from(point.y) + 0.5;
                views.iter().any(|bv| {
                    if super::non_grid::point_inside_open_root_cellar_cutaway(world, point, bv, lod)
                    {
                        return true;
                    }
                    if lod == Lod::Near {
                        for urb in &bv.rotated_interiors {
                            let d = (f64::from(player_pt.x) - urb.frame.obb.center[0])
                                .hypot(f64::from(player_pt.y) - urb.frame.obb.center[1]);
                            if d <= 26.0 {
                                let loc = urb.frame.world_to_local([wx, wz]);
                                if loc[0].abs() <= (urb.frame.obb.half_extents[0] - 0.05).max(0.5)
                                    && loc[1].abs()
                                        <= (urb.frame.obb.half_extents[1] - 0.05).max(0.5)
                                {
                                    return true;
                                }
                            }
                        }
                    }
                    false
                })
            });
            if inside_open_cutaway {
                continue;
            }
            let ng_bldg_id = world.worldgen().building_id_at(point);
            let raw_terrain = world.tile(point).terrain;
            if pcg_v2 && ng_bldg_id.is_some_and(|id| ng_suppressed_ids.contains(&id)) {
                let backing = Tile {
                    terrain: Terrain::Grass,
                    feature: None,
                    ..world.tile(point)
                };
                geom.tile(world, point, backing, None, None, kit);
                continue;
            }
            if has_megaprojects
                && let WorldSource::Region(region) = world.worldgen()
                && (ng_bldg_id.is_some_and(|id| ng_suppressed_ids.contains(&id))
                    || (raw_terrain != Terrain::Water
                        && point_inside_megaproject_or_nts_region(region, point, 0.5, -1)))
            {
                let backing = Tile {
                    terrain: Terrain::Grass,
                    feature: None,
                    ..world.tile(point)
                };
                geom.tile(world, point, backing, None, None, kit);
                continue;
            }
            if let Some(cover) = &street_cover
                && (ng_bldg_id.is_none()
                    || ng_bldg_id.is_some_and(|id| ng_suppressed_ids.contains(&id)))
            {
                let inside_ng_building = ng_buildings_here
                    .iter()
                    .any(|b| b.contains_padded(f64::from(point.x), f64::from(point.y), -0.55));
                if inside_ng_building {
                    continue;
                }
                if ng_bldg_id.is_some() || cover.covers(point, raw_terrain) {
                    let backing = Tile {
                        terrain: Terrain::Grass,
                        feature: None,
                        ..world.tile(point)
                    };
                    geom.tile(world, point, backing, None, None, kit);
                    continue;
                }
            }
            let at = worldgen::storeys::StoreyPosition { point, level: 0 };
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(role) = region.airport_link_surface_at(point)
            {
                if let Some(&terrain) = airport_turnout_soils.get(&point) {
                    let land = landscape.as_ref().map(|land| land.at(x, z));
                    let tile = Tile {
                        terrain,
                        ..world.tile(point)
                    };
                    geom.tile(world, point, tile, land, None, kit);
                } else {
                    airport_link::draw_tile(&mut geom, role, point, origin, lod);
                }
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((site, surface)) = region.airport_at(point)
            {
                airport::draw_tile(&mut geom, site, surface, point, origin);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(station) = region.subway_station_on(at)
                && let Some(role) = station.surface(at)
            {
                subway::draw_grade(&mut geom, station, role, point, origin, lod);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(role) = region.subway_transfer_surface_at(point)
                && subway_transfer::draw_tile(&mut geom, region, role, point, origin, lod)
            {
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(role) = region.airport_coach_surface_at(point)
            {
                if let Some(terrain) = airport_coach::backing_terrain(region, point) {
                    let land = landscape.as_ref().map(|land| land.at(x, z));
                    let tile = Tile {
                        terrain,
                        ..world.tile(point)
                    };
                    geom.tile(world, point, tile, land, None, kit);
                } else {
                    airport_coach::draw_tile(&mut geom, region, role, point, origin, lod);
                }
                continue;
            }
            if let Some(region) = park_fieldhouses
                && let Some(surface) = region.park_fieldhouse_surface_at(point)
            {
                civic::park_entry::paving(&mut geom, region, surface, point, origin, lod);
                continue;
            }
            // Each motel section owns the finish visible under its removable roof.
            if motel_parcels
                .iter()
                .any(|m| m.site.space_at(seed, point).is_some())
            {
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((yard, role)) = region.factory_yard_at(point)
            {
                industry::yard::draw_tile(&mut geom, yard, role, point, origin, lod, seed);
                continue;
            }
            if let Some(&surface) = works_surfaces.get(&point) {
                work_block::paving(&mut geom, world, surface, point, origin, lod);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(island) = region.medical_parking_island_at(point)
            {
                parking::island_tile(&mut geom, island, point, origin, lod, seed);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((farm, role)) = region.livestock_farm_at(point)
            {
                livestock_farm::tile(&mut geom, farm, role, point, seed);
                if role.is_building() {
                    continue;
                }
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((site, role)) = region.feed_mill_at(point)
            {
                feed_mill::tile(&mut geom, site, role, point, seed);
                if role.is_building() {
                    continue;
                }
            }
            let land = landscape.as_ref().map(|land| land.at(x, z));
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((site, role)) = region.oilseed_at(point)
            {
                if role == worldgen::regional::OilseedTile::Crop {
                    geom.tile(world, point, world.tile(point), land, None, kit);
                }
                if oilseed_press::tile(&mut geom, site, role, point, lod) {
                    continue;
                }
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((_, yard, role)) = region.construction_at(point)
            {
                construction_yard::tile(&mut geom, region, yard, role, point, lod);
                continue;
            }
            let tile = land.map_or_else(|| world.tile(point), |land| land.tile());
            if river_ends.draw_tile(&mut geom, point, lod) {
                geom.tile(world, point, tile, land, None, kit);
                continue;
            }
            if matches!(tile.terrain, Terrain::Pavement | Terrain::Rock)
                && let WorldSource::Region(region) = world.worldgen()
                && let Some(surface) = region.medical_emergency_surface_at(point)
            {
                emergency::draw_tile(&mut geom, origin, point, surface, seed);
                continue;
            }
            if tile.terrain == Terrain::Pavement
                && let WorldSource::Region(region) = world.worldgen()
                && let Some((court, surface)) = region.grocery_service_court_at(point)
            {
                compound_grocery::delivery::draw_court(
                    &mut geom, court, surface, point, origin, lod,
                );
                continue;
            }
            if tile.terrain == Terrain::Pavement
                && matches!(world.worldgen(), WorldSource::Region(region) if region.bus_shelter_pad_at(point))
            {
                transit::draw_stop_pad(&mut geom, point, origin, lod);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(drive) = region.residential_drive_at(point)
            {
                parking::drive_tile(&mut geom, drive, point, origin, lod, seed);
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((garden, cell)) = region.residential_front_garden_at(point)
            {
                residential_front_gardens::draw(&mut geom, garden, cell, origin, lod, seed);
                continue;
            }
            if tile.terrain == Terrain::Pavement
                && let WorldSource::Region(region) = world.worldgen()
                && let Some(cell) = region
                    .residential_front_walk_at(point)
                    .or_else(|| tracts.home_walk_cell(region, point))
            {
                residential_walk::draw(&mut geom, cell, point, origin, lod, seed);
                continue;
            }
            if tile.terrain == Terrain::Pavement
                && let Some(operation) = frontage_ops.iter().find(|op| op.apron.contains(&point))
            {
                let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
                frontage_operations::draw(&mut geom, operation, point, at, lod);
                continue;
            }
            if tile.terrain == Terrain::Pavement
                && (matches!(world.worldgen(), WorldSource::Region(r) if r.parking_pavement_at(point))
                    || district_drives.iter().any(|d| d.paved(point))
                    || frontage_yards
                        .iter()
                        .any(|yard| yard.parking_pavement_at(point)))
            {
                let asphalt = geom.ground_surfaces.ground(
                    &mut geom.ground,
                    Terrain::Road,
                    geom.habitat_trees,
                    geom.fitted_soils,
                );
                let base = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
                asphalt.horizontal(
                    base,
                    Vec2::ONE,
                    color(
                        [0.47, 0.47, 0.455],
                        0.97 + 0.045 * unit(visual_sample(seed, point) >> 5),
                    ),
                );
                continue;
            }
            if curves.draw_tile(&mut geom, point, tile.terrain, lod, seed) {
                continue;
            }
            if market_receiving.draw_tile(&mut geom, point, lod, seed)
                || markets.draw_tile(&mut geom, point, lod, kit, seed)
            {
                continue;
            }
            if let Some(yard) = postal_yards.iter().find(|yard| yard.apron.contains(&point)) {
                postal::collection_paving(&mut geom, world, yard, point, origin, lod);
                continue;
            }
            let ground_batch = geom.ground_surfaces.ground(
                &mut geom.ground,
                tile.terrain,
                geom.habitat_trees,
                geom.fitted_soils,
            );
            if motel::paving(
                ground_batch,
                &mut geom.decor,
                &motel_parcels,
                point,
                origin,
                kit,
            ) || industrial.draw_tile(ground_batch, &mut geom.decor, point, lod, seed)
                || estates.draw_tile(ground_batch, &mut geom.decor, point, lod, seed)
            {
                continue;
            }
            if !matches!(world.worldgen(),WorldSource::Region(r) if r.rail_reserves_point(point,0.84))
                && tracts.draw(
                    ground_batch,
                    &mut geom.decor,
                    &mut geom.lamp_bulbs,
                    &mut geom.lamp_anchors,
                    &mut geom.outdoor_imports,
                    point,
                    lod,
                    seed,
                )
            {
                tracts.draw_walk_join(&mut geom, point);
                continue;
            }
            if courts.draw_tile(ground_batch, &mut geom.decor, point, lod, kit)
                || civic.draw_tile(ground_batch, &mut geom.decor, point, lod, seed)
                || fringe.draw_tile(ground_batch, &mut geom.decor, point, lod, seed)
            {
                continue;
            }
            if let Some((surface, tint)) = compounds
                .iter()
                .find_map(|site| tract_trade::public_finish(site, point, seed))
            {
                let paving = if geom.habitat_trees {
                    geom.ground_surfaces.with(surface)
                } else {
                    &mut geom.ground
                };
                let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
                paving.horizontal(at, Vec2::ONE, tint);
                continue;
            }
            if corner_commons.draw(&mut geom, point, origin, lod, seed) {
                continue;
            }
            let road_soil = county
                .as_ref()
                .and_then(|road| {
                    let soil = road.backing_terrain(point)?;
                    road.draw_tile(&mut geom, point, lod).then_some(soil)
                })
                .or_else(|| {
                    let road = stitched.as_ref()?;
                    let soil = road.backing_terrain(point)?;
                    road.draw_tile_with_paint(
                        &mut geom,
                        point,
                        lod,
                        !point_suppresses_legacy_road(point),
                    )
                    .then_some(soil)
                });
            let suppress_q011_foliage = q011_batch_early
                .as_ref()
                .is_some_and(|v| super::non_grid::point_inside_q011_rural_footprint(point, v))
                || matches!(
                    world.worldgen(),
                    WorldSource::Region(region)
                        if super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(
                            point, region, coord
                        )
                );
            if let Some(terrain) = road_soil {
                geom.tile(world, point, Tile { terrain, ..tile }, land, None, kit);
            } else {
                geom.tile(
                    world,
                    point,
                    tile,
                    land,
                    (!suppress_q011_foliage).then_some(lod),
                    kit,
                );
            }
        }
    }

    // The render-thread handoff needs the completed geometry only.
    geom.floor_heights = Default::default();
    let mut pieces = Vec::new();
    let mut direct_plans = Vec::new();
    for plan in plans {
        if matches!(world.worldgen(), WorldSource::Region(region) if region.subway_station(plan.id).is_some() || region.construction_pair(plan.id).is_some())
        {
            continue;
        }
        if lod != Lod::Far && plan.id.chunk() == coord {
            compound_grocery::delivery::mark_bay(&mut geom.decor, world, &plan, origin);
        }
        if let WorldSource::Region(region) = world.worldgen()
            && (region.livestock_farm(plan.id).is_some()
                || region.feed_mill(plan.id).is_some()
                || region.oilseed_press(plan.id).is_some())
        {
            direct_plans.push(plan);
            continue;
        }
        let furnishings = cfg.furnishings(world, &plan);
        let hall = neighborhood_hall::at(world, plan.id)
            .and_then(|site| neighborhood_hall::HallView::new(site, furnishings.school));
        let training = vocational::at(world, plan.id);
        let reserve = furnishings
            .live
            .then(|| retail_reserve::fit(world, &plan))
            .flatten();
        if furnishings.live {
            let commons = apartment_commons::Commons::new(world, &plan, 0);
            let mut floors = if let Some(hall) = &hall {
                hall.floors(&plan, coord)
            } else if let Some(training) = training {
                vocational::floors(training, &plan, coord, furnishings.school)
            } else {
                room_floors::grade(
                    &plan,
                    coord,
                    furnishings.dressing,
                    world.tract_shop_kind(plan.id),
                    reserve.as_ref(),
                    compound_grocery::fit(world, &plan).as_ref(),
                    commons.as_ref(),
                )
            };
            floors.prebuild(origin, has_live);
            pieces.push(BuiltPiece::Floors {
                building: plan.id,
                floors,
            });
            if let (Some(commons), Some(floor)) = (
                commons,
                plan.resolved_storeys.as_ref().and_then(|s| s.floor(0)),
            ) && commons.intersects(coord)
            {
                let mut fittings = Batch::default();
                commons.dress(&mut fittings, floor, origin, FLOOR, |p| p.chunk() == coord);
                fittings.prebuild(has_live, origin);
                pieces.push(BuiltPiece::Commons {
                    building: plan.id,
                    fittings,
                });
            }
        }
        if let Some(address) = work_block::address(world, plan.id)
            && let Some(mut building) =
                work_block::assemble(address, &plan, world, coord, lod, furnishings)
        {
            building.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Building {
                building: plan.id,
                geometry: Box::new(building),
                work_address: Some(Box::new(address.clone())),
                carton_link: None,
                preserves: None,
            });
            continue;
        }
        if hall.is_none()
            && training.is_none()
            && plan.door.chunk() == coord
            && (!geom.habitat_trees || commercial_entry::for_world(world, &plan).is_none())
            && (!geom.habitat_trees || commercial_entry::apartment_side(world, &plan).is_none())
            && !(geom.habitat_trees
                && plan.kind == BuildingKind::House
                && world.attached_bay_at(plan.id).is_none()
                && estates.building(plan.id).is_none()
                && commercial_entry::fits_solid_height(
                    plan.kind,
                    plan.storeys,
                    world.generation_version(),
                )
                && plan
                    .resolved_storeys
                    .as_ref()
                    .and_then(|plan| plan.floor(0))
                    .and_then(|floor| commercial_entry::supported_side(floor, plan.door))
                    .is_some())
            && retail_front::Front::for_world(&plan, world).is_none()
            && !worldgen::regional::venue::twin::is_twin(&plan)
            && !matches!(world.worldgen(), WorldSource::Region(region) if region.urban_cinema_access(plan.id).is_some())
            && highstreet_facade::compact_lobby_side(
                tract_trade::compound(world, plan.id),
                plan.door,
            )
            .is_none()
            && let Some(school) = furnishings.school
        {
            let mut entrance = ExteriorLevels::new(1);
            design::entry(
                &mut entrance.ground,
                &plan,
                origin,
                kit,
                school,
                lod,
                if civic.site_for_building(plan.id).is_some() {
                    design::EntranceHead::LibraryPortico
                } else if plan.kind == BuildingKind::Workshop
                    && world.generation_version()
                        >= worldgen::regional::CONNECTED_WORKS_REGION_GENERATOR_VERSION
                    && world.industrial_site_at(plan.id).is_none()
                    && plan
                        .resolved_storeys
                        .as_ref()
                        .and_then(|plan| plan.floor(0))
                        .and_then(|floor| commercial_entry::supported_side(floor, plan.door))
                        .is_some()
                {
                    design::EntranceHead::WorkshopHood
                } else if plan.kind != BuildingKind::Hotel
                    && world.generation_version()
                        >= worldgen::regional::POSTAL_COLLECTION_REGION_GENERATOR_VERSION
                {
                    design::EntranceHead::WallMounted
                } else {
                    design::EntranceHead::Original
                },
            );
            entrance.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Entrance {
                building: plan.id,
                entrance,
            });
        }
        if let Some(site) = estates.building(plan.id)
            && let Some(mut building) =
                estate::assemble(&plan, site, world, coord, lod, furnishings)
        {
            building.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Building {
                building: plan.id,
                geometry: Box::new(building),
                work_address: None,
                carton_link: None,
                preserves: None,
            });
            continue;
        }
        if let Some(site) = civic.site_for_building(plan.id) {
            let mut building = civic::assemble(&plan, site, world, coord, lod, furnishings);
            building.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Building {
                building: plan.id,
                geometry: Box::new(building),
                work_address: None,
                carton_link: None,
                preserves: None,
            });
            continue;
        }
        if plan.kind == BuildingKind::Hotel
            && let WorldSource::Region(region) = world.worldgen()
            && let Some(building) = region.hall_hotel_building_on(plan.id, 0)
        {
            let mut shell = hotel::lowrise::shell(&plan, building, world, coord, kit, lod);
            shell.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Building {
                building: plan.id,
                geometry: Box::new(shell),
                work_address: None,
                carton_link: None,
                preserves: None,
            });
            continue;
        }
        if plan.kind == BuildingKind::Hotel
            && let WorldSource::Region(region) = world.worldgen()
            && let Some(building) = region.hotel_building_at(plan.id)
        {
            let mut shell = hotel::shell(&plan, building.site, world, coord, kit, lod);
            shell.prebuild(has_live, origin);
            pieces.push(BuiltPiece::Building {
                building: plan.id,
                geometry: Box::new(shell),
                work_address: None,
                carton_link: None,
                preserves: None,
            });
            continue;
        }
        if plan.kind == BuildingKind::Motel
            && motel_parcels.iter().any(|m| m.site.entrance == plan.id)
        {
            direct_plans.push(plan);
            continue;
        }
        let site = (plan.kind == BuildingKind::Workshop)
            .then(|| industrial.site_for_building(plan.id))
            .flatten();
        let house = fringe.site_for_building(plan.id);
        if hall.is_none()
            && site.is_none()
            && house.is_none()
            && tract::parcel(world, plan.id).is_none()
            && tract_trade::compound(world, plan.id).is_none()
            && world.attached_bay_at(plan.id).is_none()
        {
            frontage::draw(&mut geom, &plan, world, coord, kit, lod);
        }
        let mut building = BuildingGeometry::assemble(
            &plan,
            world,
            coord,
            lod,
            cfg,
            (site, house),
            reserve.as_ref(),
        );
        let carton_link = if let WorldSource::Region(region) = world.worldgen()
            && let Some(link) = region.corrugated_link(plan.id)
        {
            carton_works::dress(&mut building, region, &plan, coord, lod);
            (lod != Lod::Far).then_some(link)
        } else {
            None
        };
        let preserves = (lod != Lod::Far)
            .then(|| preserves_market::site(world, plan.id))
            .flatten();
        building.prebuild(has_live, origin);
        pieces.push(BuiltPiece::Building {
            building: plan.id,
            geometry: Box::new(building),
            work_address: None,
            carton_link: carton_link.cloned(),
            preserves: preserves.cloned(),
        });
    }

    for compound in compounds {
        let mut frontage = BuildingGeometry::default();
        tract_trade::sheltered_front(&mut frontage, compound, coord, lod);
        let has_court = matches!(world.worldgen(), WorldSource::Region(region)
            if region.grocery_service_court(compound.produce.entrance).is_some());
        tract_trade::side_receiving_marks(&mut geom.decor, compound, coord, lod, has_court);
        frontage.prebuild(has_live, origin);
        pieces.push(BuiltPiece::CompoundFrontage {
            building: compound.stationery.entrance,
            frontage: Box::new(frontage),
        });
    }
    if pcg_v2 && let WorldSource::Region(region) = world.worldgen() {
        if !region.features().non_grid_towns {
            draw_surface_rail(&mut geom.decor, region, coord, lod);
        }
        draw_street_utilities(&mut geom.decor, region, coord, lod);
    }
    if let WorldSource::Region(region) = world.worldgen()
        && region.features().non_grid_towns
    {
        let pre_ng_foundation = geom.foundation.positions.len();
        let pre_ng_outdoor_imports = geom.outdoor_imports.len();
        draw_non_grid_town_overlay(
            &mut geom,
            region,
            coord,
            lod,
            ng_pinned,
            kit,
            world.season(),
        );
        if let Some(relief) = &geom.relief {
            let chunk_span = CHUNK_SIZE as f32;
            let sample_ng_y = |lx: f32, lz: f32| -> f32 {
                if (0.0..=chunk_span).contains(&lx) && (0.0..=chunk_span).contains(&lz) {
                    super::terrain_surface_y(relief, lx, lz)
                } else {
                    super::terrain_y(world, origin, lx, lz)
                }
            };
            for (position, normal) in geom.foundation.positions[pre_ng_foundation..]
                .iter_mut()
                .zip(&mut geom.foundation.normals[pre_ng_foundation..])
            {
                let [x, y, z] = *position;
                let height = sample_ng_y(x, z);
                let along_x = sample_ng_y(x + 0.5, z) - sample_ng_y(x - 0.5, z);
                let along_z = sample_ng_y(x, z + 0.5) - sample_ng_y(x, z - 0.5);
                *position = [x, y + height, z];
                if along_x != 0.0 || along_z != 0.0 {
                    let [nx, ny, nz] = *normal;
                    *normal = Vec3::new(nx - along_x * ny, ny, nz - along_z * ny)
                        .normalize_or_zero()
                        .to_array();
                }
            }
            for imp in &mut geom.outdoor_imports[pre_ng_outdoor_imports..] {
                imp.pose.translation.y +=
                    sample_ng_y(imp.pose.translation.x, imp.pose.translation.z);
            }
        }
        super::non_grid::emit_non_grid_buildings(
            &mut geom,
            &mut pieces,
            world,
            region,
            coord,
            lod,
            ng_pinned,
            has_live,
        );
    }
    if let WorldSource::Region(region) = world.worldgen()
        && region.features().pcg_v2
    {
        super::non_grid::emit_q011_spline_and_rural_interiors(
            &mut geom,
            &mut pieces,
            world,
            region,
            coord,
            lod,
            has_live,
        );
    }
    if let WorldSource::Region(region) = world.worldgen()
        && (region.features().urban_planning_v1
            || region.features().modular_variants_v1
            || region.features().nts_micro)
    {
        let pre_site_foundation = geom.foundation.positions.len();
        let pre_site_signs = geom.foundation.diegetic_signs.len();
        let pre_site_outdoor_imports = geom.outdoor_imports.len();
        if region.features().urban_planning_v1 {
            super::third_places::emit_chunk_open_plazas(
                &mut geom.foundation,
                &mut geom.outdoor_imports,
                world,
                region,
                coord,
                lod,
            );
        }
        if region.features().modular_variants_v1 {
            super::modular_venues::emit_chunk_open_variants(
                &mut geom.foundation,
                world,
                region,
                coord,
            );
        }
        super::site_frontage::emit_chunk_site_frontage_connectors(
            &mut geom.foundation,
            world,
            region,
            coord,
        );
        if let Some(relief) = &geom.relief {
            let chunk_span = CHUNK_SIZE as f32;
            let sample_cross_chunk_y = |lx: f32, lz: f32| -> f32 {
                if (0.0..=chunk_span).contains(&lx) && (0.0..=chunk_span).contains(&lz) {
                    super::terrain_surface_y(relief, lx, lz)
                } else {
                    super::terrain_y(world, origin, lx, lz)
                }
            };
            for (position, normal) in geom.foundation.positions[pre_site_foundation..]
                .iter_mut()
                .zip(&mut geom.foundation.normals[pre_site_foundation..])
            {
                let [x, y, z] = *position;
                let height = sample_cross_chunk_y(x, z);
                let along_x = sample_cross_chunk_y(x + 0.5, z) - sample_cross_chunk_y(x - 0.5, z);
                let along_z = sample_cross_chunk_y(x, z + 0.5) - sample_cross_chunk_y(x, z - 0.5);
                *position = [x, y + height, z];
                if along_x != 0.0 || along_z != 0.0 {
                    let [nx, ny, nz] = *normal;
                    *normal = Vec3::new(nx - along_x * ny, ny, nz - along_z * ny)
                        .normalize_or_zero()
                        .to_array();
                }
            }
            for sign in &mut geom.foundation.diegetic_signs[pre_site_signs..] {
                sign.position.y += sample_cross_chunk_y(sign.position.x, sign.position.z);
            }
            for imp in &mut geom.outdoor_imports[pre_site_outdoor_imports..] {
                imp.pose.translation.y +=
                    sample_cross_chunk_y(imp.pose.translation.x, imp.pose.translation.z);
            }
        }
    }
    if geom.pcg_v2
        && let Some(relief) = &geom.relief
    {
        geom.decor.grade(relief, pre_site_decor);
    }
    if geom.pcg_v2
        && let WorldSource::Region(region) = world.worldgen()
    {
        if region.features().non_grid_towns {
            rail::draw(&mut geom.foundation, region, coord, lod);
        }
        let decks = region.transport_decks_in_chunk(coord);
        for deck in decks.iter() {
            bridges::draw_crossing(
                deck,
                &decks,
                origin,
                &mut geom.foundation,
                kit.style(Role::Road).color,
                lod,
            );
        }
    } else {
        for span in std::mem::take(&mut geom.bridge_spans) {
            bridges::draw(
                span,
                origin,
                &mut geom.decor,
                kit.style(Role::Road).color,
                lod,
            );
        }
    }
    if geom.fitted_soils && geom.habitat_trees {
        geom.ground_surfaces
            .finish_soils(&mut geom.ground, world.generation_version());
    }
    if let Some(relief) = &geom.relief {
        geom.ground.grade(relief, 0);
        geom.ground_surfaces.grade(relief);
        geom.substrate.grade(relief);
        geom.lamp_bulbs.grade(relief, 0);
        for anchor in &mut geom.lamp_anchors {
            anchor.y += super::terrain_surface_y(relief, anchor.x, anchor.z);
        }
    }
    // This geometry, including bridge lamps, already uses absolute elevations.
    if let WorldSource::Region(region) = world.worldgen() {
        if region.features().megaprojects {
            super::megaprojects::emit_approaches(&mut geom, region, coord);
        }
        if region.features().geology_v3 {
            super::citadel::emit_chunk_citadel(&mut geom, region, coord);
        }
    }
    geom.ground.prebuild(has_live, origin);
    if uses_substrate {
        geom.substrate.prebuild(origin);
    }
    geom.ground_surfaces.prebuild(origin, has_live);
    geom.cellar_grade.prebuild(origin);
    geom.foundation.prebuild(has_live, origin);
    geom.decor.prebuild(has_live, origin);
    geom.lamp_bulbs.prebuild(has_live, origin);
    let _ = pre_tile_decor;
    BuiltChunk {
        coord,
        lod,
        origin,
        active,
        geom,
        pieces,
        direct_plans,
        pad_heights,
        uses_substrate,
        player_level: world.player_level(),
    }
}

pub(super) fn attach_lamps(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    root: Entity,
    bulbs: Batch,
    anchors: Vec<Vec3>,
    origin: Point,
) {
    if bulbs.has_geometry() {
        let bulb_mesh = match bulbs.prebuilt {
            Some((mesh, _)) => mesh,
            None => bulbs.into_mesh(),
        };
        commands.spawn((
            Mesh3d(meshes.add(bulb_mesh)),
            MeshMaterial3d(assets.lamp_bulb.clone()),
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
    }
    let origin_world = ground(origin);
    for anchor in anchors {
        commands.spawn((CurbsideLampAnchor(origin_world + anchor), ChildOf(root)));
    }
}

pub(crate) fn commit_built_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    world: &Sandbox,
    built: BuiltChunk,
) -> Entity {
    let coord = built.coord;
    let lod = built.lod;
    let origin = built.origin;
    let active = built.active;
    let active_non_grid_id = world.active_non_grid_building().map(|b| b.id);
    let root = commands
        .spawn((
            Transform::from_translation(ground(origin)),
            Visibility::Inherited,
        ))
        .id();

    let mut pad_roots: std::collections::BTreeMap<Point, Entity> =
        std::collections::BTreeMap::new();
    let mut building_root = |commands: &mut Commands, building: Point| -> Entity {
        let pad_y = built.pad_heights.get(&building).copied().unwrap_or(0.0);
        if pad_y == 0.0 {
            return root;
        }
        *pad_roots.entry(building).or_insert_with(|| {
            commands
                .spawn((
                    Transform::from_xyz(0.0, pad_y, 0.0),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id()
        })
    };

    if !built.direct_plans.is_empty() {
        let motel_parcels = motel::within_chunk(world, coord);
        for plan in built.direct_plans {
            let parent = building_root(commands, plan.id);
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(farm) = region.livestock_farm(plan.id)
            {
                livestock_farm::attach(
                    farm,
                    world,
                    commands,
                    meshes,
                    assets,
                    (parent, coord),
                    active,
                );
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(site) = region.feed_mill(plan.id)
            {
                feed_mill::attach(
                    site,
                    world,
                    commands,
                    meshes,
                    assets,
                    (parent, coord),
                    active,
                );
                continue;
            }
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(site) = region.oilseed_press(plan.id)
            {
                oilseed_press::attach(
                    site,
                    world,
                    commands,
                    meshes,
                    assets,
                    (parent, coord),
                    active,
                );
                continue;
            }
            if plan.kind == BuildingKind::Motel
                && let Some(site) = motel_parcels.iter().find(|m| m.site.entrance == plan.id)
            {
                motel::draw(
                    commands, meshes, assets, parent, world, site, coord, lod, active,
                );
            }
        }
    }

    for piece in built.pieces {
        match piece {
            BuiltPiece::Floors { building, floors } => {
                let parent = building_root(commands, building);
                floors.spawn(
                    commands,
                    meshes,
                    assets,
                    parent,
                    origin,
                    |commands, entity, _| {
                        mark_cutaway(commands, entity, building, true, active);
                    },
                );
            }
            BuiltPiece::Commons { building, fittings } => {
                let b_parent = building_root(commands, building);
                let parent = commands
                    .spawn((
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        ChildOf(b_parent),
                    ))
                    .id();
                fittings.spawn(commands, meshes, assets, parent);
                mark_cutaway(commands, parent, building, true, active);
            }
            BuiltPiece::Entrance { building, entrance } => {
                let parent = building_root(commands, building);
                entrance.attach(
                    commands,
                    meshes,
                    assets,
                    (parent, origin),
                    (building, active),
                );
            }
            BuiltPiece::Building {
                building,
                geometry,
                work_address,
                carton_link,
                preserves,
            } => {
                let parent = building_root(commands, building);
                if let Some(link) = carton_link {
                    carton_works::attach(&link, building, commands, (parent, coord), active);
                }
                if let Some(market) = preserves {
                    preserves_market::attach_receiving(&market, commands, parent, coord, active);
                }
                geometry.attach(
                    commands,
                    meshes,
                    assets,
                    (parent, origin),
                    (building, active),
                    lod,
                );
                if let Some(address) = work_address {
                    work_block::loading::spawn(
                        commands,
                        assets,
                        world,
                        &address,
                        (parent, coord),
                        active,
                    );
                }
            }
            BuiltPiece::CompoundFrontage { building, frontage } => {
                let parent = building_root(commands, building);
                frontage.attach(
                    commands,
                    meshes,
                    assets,
                    (parent, origin),
                    (building, active),
                    lod,
                );
            }
            BuiltPiece::NonGridShell {
                building_id,
                batch,
                lamp_bulbs,
            } => {
                let (batch, lamp_bulbs) = (*batch, *lamp_bulbs);
                if let Some(entity) = batch.spawn(commands, meshes, assets, root) {
                    let initial_vis = if active_non_grid_id == Some(building_id) {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                    commands
                        .entity(entity)
                        .insert((super::NonGridShellPiece(building_id), initial_vis));
                    if lamp_bulbs.has_geometry() {
                        let bulb_mesh = match lamp_bulbs.prebuilt {
                            Some((mesh, _)) => mesh,
                            None => lamp_bulbs.into_mesh(),
                        };
                        commands.spawn((
                            Mesh3d(meshes.add(bulb_mesh)),
                            MeshMaterial3d(assets.lamp_bulb.clone()),
                            bevy::light::NotShadowCaster,
                            ChildOf(entity),
                        ));
                    }
                }
            }
            BuiltPiece::RotatedInteriorCutaway { batch } => {
                if let Some(entity) = batch.spawn(commands, meshes, assets, root) {
                    commands.entity(entity).insert((
                        super::non_grid::RotatedInteriorCutawayPiece,
                        Visibility::Inherited,
                    ));
                }
            }
            BuiltPiece::RotatedInteriorArchViz {
                batch,
                lamp_bulbs,
                light_positions,
            } => {
                let (batch, lamp_bulbs) = (*batch, *lamp_bulbs);
                if let Some(entity) = batch.spawn(commands, meshes, assets, root) {
                    commands.entity(entity).insert((
                        super::non_grid::RotatedInteriorArchVizPiece,
                        Visibility::Hidden,
                    ));
                    if lamp_bulbs.has_geometry() {
                        let bulb_mesh = match lamp_bulbs.prebuilt {
                            Some((mesh, _)) => mesh,
                            None => lamp_bulbs.into_mesh(),
                        };
                        commands.spawn((
                            Mesh3d(meshes.add(bulb_mesh)),
                            MeshMaterial3d(assets.lamp_bulb.clone()),
                            bevy::light::NotShadowCaster,
                            ChildOf(entity),
                        ));
                    }
                    for pos in light_positions {
                        commands.spawn((
                            PointLight {
                                color: Color::srgb(1.0, 0.80, 0.50),
                                intensity: 26_000.0,
                                range: 14.0,
                                radius: 0.18,
                                shadow_maps_enabled: false,
                                ..default()
                            },
                            Transform::from_translation(pos),
                            ChildOf(entity),
                        ));
                    }
                }
            }
        }
    }

    if let WorldSource::Region(region) = world.worldgen() {
        for (_, yard) in region.construction_in_chunk(coord) {
            construction_yard::attach(yard, world, commands, meshes, assets, (root, coord), active);
        }
    }
    let mut extra_decor = Batch::default();
    assets
        .street_vehicles
        .draw(world, coord, commands, root, &mut extra_decor);
    assets
        .emergency
        .draw(world, (coord, root), commands, &mut extra_decor);
    extra_decor.spawn(commands, meshes, assets, root);

    let markets = market_pavilion::ChunkMarkets::new(world, coord);
    let market_receiving = market_receiving::ChunkReceiving::new(world, coord);
    markets.attach_roofs(world, (commands, meshes, assets, root), lod);
    market_receiving.attach(world, (commands, meshes, assets, root), lod);

    built.geom.ground.spawn(commands, meshes, assets, root);
    if built.uses_substrate
        && let Some(material) = assets
            .live
            .as_ref()
            .and_then(|live| live.substrate.as_ref())
    {
        built
            .geom
            .substrate
            .spawn(origin, material, commands, meshes, root);
    }
    built
        .geom
        .ground_surfaces
        .spawn(commands, meshes, assets, root, origin, |_, _, _| {});
    built.geom.cellar_grade.attach(
        commands,
        meshes,
        assets,
        root,
        active,
        built.player_level,
        &built.pad_heights,
    );
    built.geom.foundation.spawn(commands, meshes, assets, root);
    built.geom.decor.spawn(commands, meshes, assets, root);
    if let Some(sku_mesh) = built.geom.q013_sku_batch.build_mesh() {
        commands.spawn((
            Mesh3d(meshes.add(sku_mesh)),
            MeshMaterial3d(assets.sku_atlas_material.clone()),
            ChildOf(root),
        ));
    }
    for (patch, pose, mat_idx) in built.geom.xpbd_cloth_patches {
        let mesh = patch.build_mesh();
        let mat =
            assets.xpbd_awning_materials[mat_idx % assets.xpbd_awning_materials.len()].clone();
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(mat),
            pose,
            Visibility::Inherited,
            patch,
            ChildOf(root),
        ));
    }
    attach_lamps(
        commands,
        meshes,
        assets,
        root,
        built.geom.lamp_bulbs,
        built.geom.lamp_anchors,
        origin,
    );
    attach_imports(commands, root, built.geom.outdoor_imports);
    outdoor_worktop::attach(commands, root, built.geom.outdoor_stock);
    grain_elevator::attach_trucks(commands, root, world, coord);
    feed_mill::attach_trucks(commands, root, world, coord);
    livestock_farm::attach_trucks(commands, root, world, coord);
    let mut static_props = Batch::default();
    for mut placement in built.geom.models {
        if let Some(relief) = &built.geom.relief {
            placement.origin.y +=
                super::terrain_surface_y(relief, placement.origin.x, placement.origin.z);
        }
        if !super::append_static_fixture(&mut static_props, assets, placement, lod) {
            spawn_fixture(commands, meshes, assets, root, placement, lod);
        }
    }
    static_props.spawn(commands, meshes, assets, root);
    root
}

impl ChunkGeometry {
    fn record_floor(&mut self, plan: &BuildingPlan, coord: ChunkCoord, height: f32) {
        self.floor_heights.extend(
            plan.tiles
                .iter()
                .copied()
                .filter(|p| p.chunk() == coord)
                .map(|p| (p, height)),
        );
    }

    pub(super) fn tile(
        &mut self,
        world: &Sandbox,
        point: Point,
        tile: Tile,
        landscape: Option<landscape::Cell<'_>>,
        detail: Option<Lod>,
        kit: &Kit,
    ) {
        let terrain = if tile.terrain == Terrain::Bridge
            && self.bridge_spans.iter().any(|span| span.covers_tile(point))
        {
            Terrain::Water
        } else {
            tile.terrain
        };
        if terrain == Terrain::Floor
            && tile.feature == Some(Feature::Wall)
            && let WorldSource::Region(region) = world.worldgen()
            && region
                .hospital_lift_at(point)
                .is_some_and(|lift| lift.contains(point))
        {
            return;
        }
        let origin = point.chunk().origin();
        let base = ground(point) - ground(origin);
        let style = kit.style(terrain_role(terrain));
        let sample = visual_sample(world.seed(), point);
        let grain = unit(sample >> 5);
        let regional = landscape.is_some();
        let top = match terrain {
            Terrain::Floor => FLOOR,
            Terrain::Pavement => PAVEMENT_HEIGHT,
            Terrain::Bridge => BRIDGE_DECK,
            _ => 0.0,
        };
        let center = base + Vec3::Y * top;
        if terrain == Terrain::Pavement
            && let WorldSource::Region(region) = world.worldgen()
            && let Some(court) = region.farm_work_court_at(point)
        {
            farm_work_court::draw(
                self,
                world,
                court,
                point,
                center,
                detail.unwrap_or(Lod::Far),
            );
            return;
        }
        if terrain == Terrain::Field
            && let WorldSource::Region(region) = world.worldgen()
            && let Some(cell) = region.farm_garden_cell(point)
        {
            farm_garden::draw(self, center, cell, sample, detail.unwrap_or(Lod::Far));
            return;
        }
        let fitted_field = terrain == Terrain::Field && self.fitted_soils;
        let surface = match terrain {
            Terrain::Floor => color(style.color, 0.97 + 0.06 * grain),
            Terrain::Pavement => {
                // Per-block (`12 m`) + per-slab (`2 m`) warm stone tonal variation plus plinth
                // contact AO next to building walls (eliminates sterile flat monochrome grey).
                let block_h = visual_sample(
                    world.seed() ^ 0x4B1D_A55E,
                    Point::new(point.x.div_euclid(12), point.y.div_euclid(12)),
                );
                let slab_h = visual_sample(
                    world.seed() ^ 0x8F2E_71C3,
                    Point::new(point.x.div_euclid(2), point.y.div_euclid(2)),
                );
                let block_warm = (unit(block_h >> 7) - 0.5) * 0.08;
                let slab_luma = 0.94 + unit(slab_h >> 11) * 0.11;
                let plinth_adj = SIDES.into_iter().any(|(dx, dy)| {
                    let nt = world.tile(Point::new(point.x + dx, point.y + dy));
                    nt.terrain == Terrain::Floor || nt.feature == Some(Feature::Wall)
                });
                let ao = if plinth_adj { 0.85 } else { 1.0 };
                let base_rgb = [
                    (0.56 + block_warm).clamp(0.42, 0.72),
                    (0.55 + block_warm * 0.45).clamp(0.42, 0.70),
                    (0.51 - block_warm * 0.55).clamp(0.38, 0.66),
                ];
                let mut tinted = mix_color(style.accent, base_rgb, 0.78);
                for c in &mut tinted[..3] {
                    *c = (*c * slab_luma * ao).min(0.80);
                }
                tinted
            }
            Terrain::Road | Terrain::Bridge if regional => {
                mix_color(style.color, [0.31, 0.32, 0.31], 0.79 + 0.09 * grain)
            }
            Terrain::Field => {
                let field = field_pattern(world.seed(), point);
                let grounded_soil = world.generation_version()
                    >= worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION;
                let soil = if fitted_field {
                    match (grounded_soil, field.crop == 0) {
                        (true, true) => [0.32, 0.285, 0.243],
                        (true, false) => [0.365, 0.316, 0.269],
                        (false, true) => [0.39, 0.325, 0.259],
                        (false, false) => [0.445, 0.367, 0.292],
                    }
                } else if field.crop == 0 {
                    [0.38, 0.30, 0.19]
                } else {
                    [0.50, 0.44, 0.29]
                };
                color(
                    soil,
                    if fitted_field {
                        1.0
                    } else {
                        0.94 + 0.09 * grain
                    },
                )
            }
            Terrain::Rock => color([0.46, 0.45, 0.43], 0.88 + 0.14 * grain),
            Terrain::Grass | Terrain::Forest => {
                let turf_rgb = seasonal_turf_rgb(world.season(), style.color, terrain);
                color(
                    turf_rgb,
                    0.92 + 0.09 * grain + f32::from(tile.elevation) / 2100.0,
                )
            }
            _ => color(
                style.color,
                0.90 + 0.11 * grain + f32::from(tile.elevation) / 2100.0,
            ),
        };
        if terrain == Terrain::Floor
            && let Some(grade) = self.cellar_grade.batch_at(point)
        {
            // Use the ordinary tile finish while separating this slab from
            // adjacent yards, pavements and other building foundations.
            grade.horizontal(center, Vec2::ONE, surface);
            if detail == Some(Lod::Near) {
                floor_detail(grade, center, style, sample);
            }
            return;
        }
        // The shell and the finish are level on the parcel pad. Grading
        // this backing at its corners samples the neighbouring hillside and
        // can lift it through the finish. The existing foundation batch is
        // already in pad space. Cellar cutaways above retain priority.
        if terrain == Terrain::Floor
            && let Some(&pad) = self.floor_heights.get(&point)
        {
            let at = center + Vec3::Y * pad;
            self.foundation.horizontal(at, Vec2::ONE, surface);
            if detail == Some(Lod::Near) {
                floor_detail(&mut self.foundation, at, style, sample);
            }
            return;
        }
        let grade_tint = if fitted_field {
            loam_tint(world.seed(), point, [0, 0], surface)
        } else {
            surface
        };
        let smooth_water = self.habitat_trees
            && landscape.is_some_and(|land| {
                let water_batch = self.ground_surfaces.with(Surface::Water);
                land.draw_smooth_water_contour(
                    water_batch,
                    Some(&mut self.ground),
                    center,
                    terrain,
                    grade_tint,
                )
            });
        let ground_batch = self.ground_surfaces.ground(
            &mut self.ground,
            terrain,
            self.habitat_trees,
            self.fitted_soils,
        );
        let curved = self.relief.is_some()
            && (matches!(terrain, Terrain::Grass | Terrain::Sand | Terrain::Forest)
                || (self.pcg_v2
                    && matches!(
                        terrain,
                        Terrain::Rock
                            | Terrain::Field
                            | Terrain::Water
                            | Terrain::Road
                            | Terrain::Pavement
                    )));
        let natural = !smooth_water
            && landscape
                .is_some_and(|land| land.draw_substrate(&mut self.substrate, center, tile, curved));
        let shore = smooth_water
            || natural
            || landscape.is_some_and(|land| land.draw(ground_batch, center, terrain, grade_tint));
        if !shore && fitted_field {
            let corners = [[-1, -1], [-1, 1], [1, 1], [1, -1]];
            ground_batch.face_colors(
                corners.map(|[x, z]| center + Vec3::new(x as f32 * 0.5, 0.0, z as f32 * 0.5)),
                corners.map(|offset| loam_tint(world.seed(), point, offset, surface)),
            );
        } else if !shore {
            if curved {
                ground_batch.ground_patch(center, [surface; 9]);
            } else {
                ground_batch.horizontal(center, Vec2::ONE, surface);
            }
        }
        // Ground backing for a paved site shares its textures and vertex
        // weights with the verge. Only the dedicated overlay owns details here.
        let Some(lod) = detail else { return };
        let suppress_road_paint = self.suppress_legacy_road_paint
            || worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
                &self.legacy_road_exclusions,
                f64::from(point.x),
                f64::from(point.y),
                0.85,
            )
            || matches!(world.worldgen(), WorldSource::Region(region)
            if region.features().urban_planning_v1
                && region.third_places().iter().any(|s| {
                    point.x >= s.min.x - 1
                        && point.x <= s.max.x + 1
                        && point.y >= s.min.y - 1
                        && point.y <= s.max.y + 1
                }));
        let road_paint = if suppress_road_paint {
            arterial::PaintedTile::default()
        } else {
            self.arterial
                .as_ref()
                .map_or_else(arterial::PaintedTile::default, |surface| {
                    surface.draw_tile(&mut self.decor, point, terrain, lod)
                })
        };
        let natural_details = self.decor.positions.len();
        if let Some(land) = landscape
            && !road_paint.covers_verge
        {
            land.details(&mut self.decor, center, terrain, kit, sample, lod);
        }
        if terrain == Terrain::Floor {
            if lod == Lod::Near {
                floor_detail(&mut self.decor, center, style, sample);
            }
            if !regional && tile.feature == Some(Feature::Supply) {
                supply(&mut self.decor, center, kit.style(Role::Supply), lod);
            }
        } else if terrain == Terrain::Pavement {
            self.pavement(world, point, center, style, lod);
        } else if terrain == Terrain::Field {
            if !road_paint.covers_verge && !landscape.is_some_and(|land| land.riparian()) {
                let pattern = field_pattern(world.seed(), point);
                let ends = landscape.map_or([-0.5, 0.5], |land| {
                    land.row_ends(pattern.across_x, |point| world.tile(point).terrain)
                });
                if self.fitted_soils {
                    let batch = if self.habitat_trees {
                        self.ground_surfaces.with(Surface::FieldLoam)
                    } else {
                        &mut self.ground
                    };
                    loam_ridges(batch, center, grade_tint, pattern, ends, lod);
                } else {
                    field_rows(&mut self.decor, center, style, pattern, ends, lod);
                }
            }
        } else {
            if regional && is_road(terrain) {
                if !suppress_road_paint && !road_paint.replaces_markings {
                    self.regional_road(world, point, center, terrain, lod);
                }
            } else if !road_paint.covers_verge
                && (!regional || terrain != Terrain::Water)
                && !point_inside_rv_pad_world(world, point)
            {
                self.landscape(base, kit, terrain, sample, lod);
            }
            if tile.feature == Some(Feature::Relay) {
                self.models.push(ModelPlacement {
                    role: Role::Relay,
                    origin: center,
                    rotation: Quat::IDENTITY,
                    scale: 1.0,
                });
            }
        }
        if !self.pcg_v2
            && curved
            && let Some(relief) = &self.relief
        {
            self.decor.grade(relief, natural_details);
        }
    }

    fn regional_road(
        &mut self,
        world: &Sandbox,
        point: Point,
        center: Vec3,
        terrain: Terrain,
        lod: Lod,
    ) {
        if terrain == Terrain::Bridge {
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                let adjoining = world.tile(Point::new(point.x + dx, point.y + dy)).terrain;
                if adjoining == Terrain::Bridge {
                    continue;
                }
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                let at = |x, y| center + rotation * Vec3::new(x, y, -0.50);
                let deck = color([0.53, 0.53, 0.48], 1.0);
                self.decor.face(
                    [
                        at(0.5, -BRIDGE_DECK),
                        at(-0.5, -BRIDGE_DECK),
                        at(-0.5, 0.0),
                        at(0.5, 0.0),
                    ],
                    deck,
                );
                if adjoining == Terrain::Water {
                    self.decor.surface_oriented_box(
                        center + rotation * Vec3::new(0.0, 0.24, -0.43),
                        Vec3::new(1.0, 0.48, 0.14),
                        rotation,
                        deck,
                        Surface::Oak,
                    );
                }
            }
        }
        if lod == Lod::Far
            || self.suppress_legacy_road_paint
            || worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
                &self.legacy_road_exclusions,
                f64::from(point.x),
                f64::from(point.y),
                0.85,
            )
            || (point.x.rem_euclid(8) >= 3 && point.y.rem_euclid(8) >= 3)
        {
            return;
        }
        let along_x = point.x.rem_euclid(8) < 3 && lane_center(world, point, true);
        let along_y = point.y.rem_euclid(8) < 3 && lane_center(world, point, false);
        if along_x != along_y {
            self.decor.horizontal(
                center + Vec3::Y * 0.004,
                if along_x {
                    Vec2::new(1.0, 0.085)
                } else {
                    Vec2::new(0.085, 1.0)
                },
                color([0.71, 0.59, 0.30], 1.0),
            );
        }
    }

    fn pavement(&mut self, world: &Sandbox, point: Point, center: Vec3, style: &Style, lod: Lod) {
        // Crisp `mod-90°` architectural paving-slab expansion joints + plinth contact AO
        // (eliminates sub-pixel 16 mm low-contrast lines on sterile flat grey sidewalks).
        let seam = color([0.24, 0.23, 0.21], 0.96);
        let plinth_ao = color([0.28, 0.27, 0.25], 0.92);
        if lod == Lod::Near {
            let mod90 = match world.worldgen() {
                WorldSource::Region(region) if region.features().pcg_v2 => Some(
                    region
                        .urban_ribbon_atlas()
                        .sample_paving_joint_mod90([f64::from(point.x), f64::from(point.y)]),
                ),
                _ => None,
            };
            if let Some(joint) = mod90
                && joint.covered
            {
                let jrot = Quat::from_rotation_y(-joint.angle_mod_90_rad);
                if point.x.rem_euclid(2) == 0 {
                    self.decor.oriented_box(
                        center + Vec3::Y * 0.002,
                        Vec3::new(1.0, 0.004, 0.042),
                        jrot,
                        seam,
                    );
                }
                if point.y.rem_euclid(2) == 0 {
                    self.decor.oriented_box(
                        center + Vec3::Y * 0.002,
                        Vec3::new(0.042, 0.004, 1.0),
                        jrot,
                        seam,
                    );
                }
            } else {
                let is_major_x = point.x.rem_euclid(2) == 0;
                let is_major_z = point.y.rem_euclid(2) == 0;
                if is_major_z {
                    self.decor.horizontal(
                        center + Vec3::new(0.0, 0.0025, 0.48),
                        Vec2::new(1.0, 0.040),
                        seam,
                    );
                }
                if is_major_x {
                    self.decor.horizontal(
                        center + Vec3::new(0.48, 0.0025, 0.0),
                        Vec2::new(0.040, 1.0),
                        seam,
                    );
                }
            }
        }
        let mut road_edge = None;
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let nt = world.tile(Point::new(point.x + dx, point.y + dy));
            let terrain = nt.terrain;
            if terrain == Terrain::Pavement {
                continue;
            }
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let curb = mix_color(style.accent, [0.68, 0.66, 0.60], 0.85);
            pavement_fascia(&mut self.decor, center, rotation, curb);
            if terrain == Terrain::Floor || nt.feature == Some(Feature::Wall) {
                if lod == Lod::Near {
                    // Building plinth contact shadow strip along sidewalk-wall junction.
                    self.decor.horizontal(
                        center + rotation * Vec3::new(0.0, 0.0025, -0.42),
                        if dx == 0 {
                            Vec2::new(1.0, 0.16)
                        } else {
                            Vec2::new(0.16, 1.0)
                        },
                        plinth_ao,
                    );
                }
            } else if is_road(terrain) {
                road_edge = Some((rotation, if dx == 0 { point.x } else { point.y }));
                if lod != Lod::Far {
                    self.decor.horizontal(
                        center + rotation * Vec3::new(0.0, 0.003, -0.43),
                        if dx == 0 {
                            Vec2::new(1.0, 0.14)
                        } else {
                            Vec2::new(0.14, 1.0)
                        },
                        curb,
                    );
                    // Dark granite curb-gutter drainage joint channel along roadway edge.
                    self.decor.horizontal(
                        center + rotation * Vec3::new(0.0, 0.0035, -0.34),
                        if dx == 0 {
                            Vec2::new(1.0, 0.044)
                        } else {
                            Vec2::new(0.044, 1.0)
                        },
                        seam,
                    );
                }
            }
        }
        let blocks_frontage = self.frontage_clear_pts.iter().any(|&[cx, cz]| {
            let dx = f64::from(point.x) - cx;
            let dz = f64::from(point.y) - cz;
            dx * dx + dz * dz < 4.5 * 4.5
        });
        if let Some((rotation, meter)) = road_edge
            && meter.rem_euclid(18) == 6
            && lod != Lod::Far
            && !blocks_frontage
            && !matches!(world.worldgen(),WorldSource::Region(r) if r.rail_reserves_point(point,1.24))
        {
            streetlight(
                &mut self.decor,
                &mut self.lamp_bulbs,
                &mut self.lamp_anchors,
                center,
                rotation,
                style,
            );
        }
    }

    fn landscape(&mut self, base: Vec3, kit: &Kit, terrain: Terrain, sample: u64, lod: Lod) {
        let offset = Vec3::new(unit(sample >> 15) - 0.5, 0.0, unit(sample >> 32) - 0.5) * 0.60;
        let detail = base + offset;
        let style = kit.style(terrain_role(terrain));
        match terrain {
            Terrain::Forest if sample % 11 < 4 && !self.habitat_trees => {
                let scale = 0.72 + 0.38 * unit(sample >> 22);
                let tree_style = kit.style(Role::Tree);
                let placement = ModelPlacement {
                    role: Role::Tree,
                    origin: detail,
                    rotation: Quat::from_rotation_y(-FRAC_PI_2 * (sample % 4) as f32),
                    scale,
                };
                let shadow = color(style.color, 0.68);
                self.decor.horizontal(
                    detail + Vec3::new(0.06, 0.003, -0.06),
                    Vec2::new(0.64, 0.54) * scale,
                    shadow,
                );
                if tree_style.model.is_some() && lod == Lod::Near {
                    self.models.push(placement);
                } else {
                    tree(&mut self.decor, placement, tree_style, lod);
                }
            }
            Terrain::Rock => {
                // In v18 geology_v3, bedrock, alpine headwalls, and sandstone canyon walls are
                // shaded seamlessly by triplanar stratified natural_soil.wesl (zero floating prisms).
                if self.geology_v3 {
                    return;
                }
                let cliff_tint = color([0.44, 0.43, 0.41], 0.84 + 0.18 * unit(sample >> 30));
                let size = Vec3::new(
                    0.82,
                    if self.pcg_v2 { 0.42 } else { 0.18 } + 0.28 * unit(sample >> 55),
                    0.78,
                );
                self.decor
                    .tapered(base + offset * 0.25, size, 0.58, cliff_tint);
                if lod != Lod::Far {
                    self.decor.tapered(
                        base + Vec3::new(0.28, 0.0, -0.22),
                        Vec3::new(0.32, if self.pcg_v2 { 0.26 } else { 0.11 }, 0.34),
                        0.64,
                        color(style.color, 0.92),
                    );
                }
            }
            Terrain::Water if lod == Lod::Near && sample.is_multiple_of(7) => {
                self.decor.horizontal(
                    detail + Vec3::Y * 0.006,
                    Vec2::new(0.21 + 0.24 * unit(sample >> 36), 0.025),
                    mix_color(style.color, style.accent, 0.32),
                );
            }
            Terrain::Grass | Terrain::Forest if lod == Lod::Near && sample % 7 < 2 => {
                let blade = color(style.accent, 0.80 + 0.27 * unit(sample >> 24));
                self.decor
                    .box_at(detail + Vec3::Y * 0.08, Vec3::new(0.035, 0.16, 0.04), blade);
                self.decor.surface_oriented_box(
                    detail + Vec3::new(0.044, 0.053, 0.012),
                    Vec3::new(0.028, 0.13, 0.03),
                    Quat::from_rotation_z(-0.42),
                    blade,
                    Surface::Concrete,
                );
            }
            Terrain::Road | Terrain::Sand if lod == Lod::Near && sample.is_multiple_of(5) => {
                self.decor.horizontal(
                    detail + Vec3::Y * 0.005,
                    Vec2::new(0.13, 0.047),
                    mix_color(style.color, style.accent, 0.30),
                );
            }
            _ => {}
        }
    }
}

fn terrain_role(terrain: Terrain) -> Role {
    match terrain {
        Terrain::Water => Role::Water,
        Terrain::Sand => Role::Sand,
        Terrain::Grass | Terrain::Field => Role::Grass,
        Terrain::Forest => Role::Forest,
        Terrain::Rock => Role::Rock,
        Terrain::Road | Terrain::Pavement | Terrain::Bridge => Role::Road,
        Terrain::Floor => Role::Floor,
    }
}

fn is_road(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Bridge)
}

fn lane_center(world: &Sandbox, point: Point, along_x: bool) -> bool {
    let road = |along, across| {
        let (dx, dy) = if along_x {
            (along, across)
        } else {
            (across, along)
        };
        is_road(world.tile(Point::new(point.x + dx, point.y + dy)).terrain)
    };
    // Mark the centre of straight two-way stretches only. Intersections and
    // bends receive an unpainted approach, independent of streamed neighbours.
    if !road(6, 0) || !road(-6, 0) || road(0, -6) || road(0, 6) {
        return false;
    }
    let left = (1..=6).find(|distance| !road(0, -*distance)).unwrap_or(6);
    let right = (1..=6).find(|distance| !road(0, *distance)).unwrap_or(6);
    left + right >= 5 && (left == right || left + 1 == right)
}

fn streetlight(
    batch: &mut Batch,
    bulbs: &mut Batch,
    anchors: &mut Vec<Vec3>,
    center: Vec3,
    rotation: Quat,
    style: &Style,
) {
    let iron = mix_color(style.color, [0.17, 0.19, 0.22], 0.78);
    // Keep post base >= 0.28 m behind curb (-0.50), luminaire arm z >= -0.32, and y >= 3.25 m
    // so passing buses/shuttles clear every curbside fixture cleanly.
    for (position, size) in [
        (Vec3::new(0.0, 0.09, 0.02), Vec3::new(0.17, 0.18, 0.17)),
        (Vec3::new(0.0, 1.70, 0.02), Vec3::new(0.066, 3.40, 0.066)),
        (Vec3::new(0.0, 3.36, -0.12), Vec3::new(0.066, 0.065, 0.32)),
        (Vec3::new(0.0, 3.34, -0.25), Vec3::new(0.24, 0.055, 0.26)),
        (Vec3::new(0.0, 3.39, -0.25), Vec3::new(0.14, 0.045, 0.16)),
        (Vec3::new(0.0, 3.12, -0.25), Vec3::new(0.18, 0.032, 0.20)),
    ] {
        batch.surface_oriented_box(
            center + rotation * position,
            size,
            rotation,
            iron,
            Surface::Sheet,
        );
    }
    // Corner wrought-iron lantern mullions + warm translucent lantern glass panes (`D15`).
    for (mx, mz) in [
        (-0.085_f32, -0.345_f32),
        (0.085, -0.345),
        (-0.085, -0.155),
        (0.085, -0.155),
    ] {
        batch.surface_oriented_box(
            center + rotation * Vec3::new(mx, 3.23, mz),
            Vec3::new(0.022, 0.20, 0.022),
            rotation,
            iron,
            Surface::Sheet,
        );
    }
    let lantern_glass = center + rotation * Vec3::new(0.0, 3.23, -0.25);
    batch.surface_oriented_box(
        lantern_glass,
        Vec3::new(0.175, 0.18, 0.195),
        rotation,
        color([1.0, 0.92, 0.74], 0.85),
        Surface::Glass,
    );
    let bulb = center + rotation * Vec3::new(0.0, 3.23, -0.25);
    bulbs.oriented_box(
        bulb,
        Vec3::new(0.115, 0.13, 0.13),
        rotation,
        color([1.0, 0.88, 0.54], 1.35),
    );
    anchors.push(bulb - Vec3::Y * 0.08);
}

fn adjacent_grain_vehicle(region: &worldgen::regional::RegionalWorld, point: Point) -> bool {
    for dz in -1..=1 {
        for dx in -1..=1 {
            if let Some((_, role)) =
                region.grain_elevator_at(Point::new(point.x + dx, point.y + dz))
                && matches!(
                    role,
                    worldgen::regional::GrainTile::Vehicle | worldgen::regional::GrainTile::Scale
                )
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn point_inside_rv_pad_region(
    region: &worldgen::regional::RegionalWorld,
    point: Point,
) -> bool {
    let base_c = point.chunk();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let c = ChunkCoord::new(base_c.x + dx, base_c.y + dz);
            for site in region.rv_sites_in_chunk(c) {
                let rel_x = (point.x - site.center.x) as f32;
                let rel_z = (point.y - site.center.y) as f32;
                let fx = site.forward[0] as f32;
                let fz = site.forward[1] as f32;
                let rx = fz;
                let rz = -fx;
                let along = rel_x * fx + rel_z * fz;
                let across = rel_x * rx + rel_z * rz;
                if across.abs() <= 2.9 && along.abs() <= 5.2 {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn point_inside_rv_pad_world(world: &Sandbox, point: Point) -> bool {
    match world.worldgen() {
        WorldSource::Region(region) => point_inside_rv_pad_region(region, point),
        _ => false,
    }
}

pub(super) fn point_inside_megaproject_or_nts_region(
    region: &RegionalWorld,
    point: Point,
    mega_pad_m: f64,
    nts_pad_m: i32,
) -> bool {
    let f = region.features();
    if f.megaprojects && mega_pad_m >= 0.0 {
        let px = f64::from(point.x);
        let pz = f64::from(point.y);
        for m in region.megaprojects() {
            let dx = px - f64::from(m.anchor.x);
            let dz = pz - f64::from(m.anchor.y);
            let sin_y = m.yaw_rad.sin();
            let cos_y = m.yaw_rad.cos();
            let along = dx * sin_y + dz * cos_y;
            let across = dx * cos_y - dz * sin_y;
            if across.abs() <= m.bounds.half_extents[0] + mega_pad_m
                && along.abs() <= m.bounds.half_extents[1] + mega_pad_m
            {
                return true;
            }
        }
    }
    if f.nts_micro && nts_pad_m >= 0 {
        for u in region.nts_micro_units() {
            if point.x >= u.min.x - nts_pad_m
                && point.x < u.max.x + nts_pad_m
                && point.y >= u.min.y - nts_pad_m
                && point.y < u.max.y + nts_pad_m
            {
                return true;
            }
        }
    }
    if f.urban_planning_v1 && nts_pad_m >= 0 {
        for tp in region.third_places() {
            if point.x >= tp.min.x - nts_pad_m
                && point.x < tp.max.x + nts_pad_m
                && point.y >= tp.min.y - nts_pad_m
                && point.y < tp.max.y + nts_pad_m
            {
                return true;
            }
        }
    }
    if f.modular_variants_v1 && nts_pad_m >= 0 {
        for mv in region.modular_variants() {
            if point.x >= mv.min.x - nts_pad_m
                && point.x < mv.max.x + nts_pad_m
                && point.y >= mv.min.y - nts_pad_m
                && point.y < mv.max.y + nts_pad_m
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn non_grid_mask_bitset_padded(
    world: &Sandbox,
    coord: ChunkCoord,
    extra_road_m: f64,
    extra_parcel_m: f64,
) -> Option<[u64; 9]> {
    const _: () = assert!((CHUNK_SIZE as usize) * (CHUNK_SIZE as usize) == 9 * 64);
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let f = region.features();
    if !f.pcg_v2
        && !f.non_grid_towns
        && !f.megaprojects
        && !f.nts_micro
        && !f.urban_planning_v1
        && !f.modular_variants_v1
    {
        return None;
    }
    let roads = if f.non_grid_towns {
        region.non_grid_road_edges_in_chunk(coord)
    } else {
        Vec::new()
    };
    let parcels = if f.non_grid_towns {
        region.non_grid_parcels_in_chunk(coord)
    } else {
        Vec::new()
    };
    let q011_view = f.pcg_v2.then(|| region.chunk_streaming_batch_view(coord));
    let has_q011 = f.pcg_v2
        && (-1..=1).any(|dz| {
            (-1..=1).any(|dx| {
                let nc = ChunkCoord::new(coord.x + dx, coord.y + dz);
                let v = region.chunk_streaming_batch_view(nc);
                !v.rural_interiors.is_empty()
                    || !v.rural_lanes.is_empty()
                    || !v.rotated_interiors.is_empty()
                    || !region.outer_rural_crop_plots_in_chunk(nc).is_empty()
                    || !region.sku_atlas_batches_in_chunk(nc).is_empty()
            })
        });
    let has_mega = f.megaprojects && !region.megaprojects_in_chunk(coord).is_empty();
    let has_nts = (f.nts_micro && !region.nts_micro_units().is_empty())
        || (f.urban_planning_v1 && !region.third_places().is_empty())
        || (f.modular_variants_v1 && !region.modular_variants().is_empty());
    if roads.is_empty() && parcels.is_empty() && !has_mega && !has_nts && !has_q011 {
        return Some([0u64; 9]);
    }
    let origin = coord.origin();
    let mut bits = [0u64; 9];
    for dz in 0..CHUNK_SIZE {
        for dx in 0..CHUNK_SIZE {
            let p = Point::new(origin.x + dx, origin.y + dz);
            if ((!roads.is_empty() || !parcels.is_empty())
                && tile_inside_non_grid_footprint_padded(
                    p,
                    &roads,
                    &parcels,
                    extra_road_m,
                    extra_parcel_m,
                ))
                || (has_q011
                    && (q011_view
                        .as_ref()
                        .is_some_and(|v| super::non_grid::point_inside_q011_rural_footprint(p, v))
                        || super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(
                            p, region, coord,
                        )))
                || ((has_mega || has_nts)
                    && point_inside_megaproject_or_nts_region(
                        region,
                        p,
                        if has_mega { 5.0 } else { -1.0 },
                        if has_nts { 2 } else { -1 },
                    ))
            {
                let idx = (dz * CHUNK_SIZE + dx) as usize;
                bits[idx >> 6] |= 1u64 << (idx & 63);
            }
        }
    }
    Some(bits)
}

#[inline]
pub(super) fn chunk_bitset_contains(bits: &[u64; 9], origin: Point, point: Point) -> bool {
    let dx = point.x - origin.x;
    let dz = point.y - origin.y;
    if !(0..CHUNK_SIZE).contains(&dx) || !(0..CHUNK_SIZE).contains(&dz) {
        return false;
    }
    let idx = (dz * CHUNK_SIZE + dx) as usize;
    (bits[idx >> 6] >> (idx & 63)) & 1 != 0
}

pub(crate) fn tile_inside_non_grid_footprint(
    point: Point,
    roads: &[worldgen::regional::NonGridRoadEdge],
    parcels: &[worldgen::regional::NonGridParcel],
) -> bool {
    tile_inside_non_grid_footprint_padded(point, roads, parcels, 0.0, 0.0)
}

pub(crate) use worldgen::regional::streets::tile_inside_non_grid_footprint_padded;

fn draw_non_grid_town_overlay(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
    pinned_legacy: Option<Point>,
    kit: &Kit,
    season: sandbox_world::Season,
) {
    use worldgen::regional::{
        ParcelUse,
        nav_topology::{NON_GRID_SIDEWALK_SURFACE_OFFSET_M, StreetFixtureKind2D},
    };

    let surface = region.street_surface(coord, pinned_legacy);
    let walk_y = NON_GRID_SIDEWALK_SURFACE_OFFSET_M;
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let curb_tint = color([0.85, 0.83, 0.78], 1.0);
    let mut nearby_buildings = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            nearby_buildings.extend(
                region.non_grid_buildings_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy)),
            );
        }
    }
    let cmin_x = origin.x - 40;
    let cmax_x = origin.x + CHUNK_SIZE + 40;
    let cmin_z = origin.y - 40;
    let cmax_z = origin.y + CHUNK_SIZE + 40;
    let rf = region.features();
    let mut nearby_sites: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut push_site = |min: Point, max: Point| {
        if max.x >= cmin_x && min.x <= cmax_x && max.y >= cmin_z && min.y <= cmax_z {
            nearby_sites.push((
                f64::from(min.x),
                f64::from(min.y),
                f64::from(max.x),
                f64::from(max.y),
            ));
        }
    };
    if rf.urban_planning_v1 {
        for s in region.third_places() {
            push_site(s.min, s.max);
        }
    }
    if rf.modular_variants_v1 {
        for s in region.modular_variants() {
            push_site(s.min, s.max);
        }
    }
    if rf.nts_micro {
        for u in region.nts_micro_units() {
            push_site(u.min, u.max);
        }
    }
    let hits_building = |wx: f64, wz: f64, pad: f64| -> bool {
        nearby_sites.iter().any(|&(x0, z0, x1, z1)| {
            wx >= x0 - pad && wx <= x1 + pad && wz >= z0 - pad && wz <= z1 + pad
        }) || nearby_buildings
            .iter()
            .any(|b| b.contains_padded(wx, wz, pad))
    };
    let hits_any_road = |wx: f64, wz: f64, pad: f64| surface.near_lane(wx, wz, pad);
    {
        let mut interior_cutaway_obbs: Vec<worldgen::OrientedBox> = Vec::new();
        if region.features().pcg_v2 {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let nc = ChunkCoord::new(coord.x + dx, coord.y + dz);
                    let bv = region.chunk_streaming_batch_view(nc);
                    for urb in &bv.rotated_interiors {
                        interior_cutaway_obbs.push(urb.frame.obb);
                        if let Some(p_obb) = urb.patio_obb {
                            interior_cutaway_obbs.push(p_obb);
                        }
                    }
                    for rur in &bv.rural_interiors {
                        interior_cutaway_obbs.push(rur.frame.obb);
                        if let Some(p_obb) = rur.porch_obb {
                            interior_cutaway_obbs.push(p_obb);
                        }
                    }
                    for sb in region.sku_atlas_batches_in_chunk(nc) {
                        if sb.interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
                            && (sb.building_id & 0xFFFF_FFFF) == 0xC171_C001
                        {
                            interior_cutaway_obbs.push(worldgen::OrientedBox {
                                center: [
                                    f64::from(sb.anchor_tile.x) + 0.5,
                                    f64::from(sb.anchor_tile.y) + 0.5,
                                ],
                                half_extents: [7.0, 5.0],
                                angle_rad: 0.0,
                            });
                        }
                    }
                }
            }
        }
        for parcel in region.non_grid_parcels_in_chunk(coord) {
            if super::non_grid::parcel_owner_chunk(&parcel) != coord {
                continue;
            }
            let inflated_parcel = worldgen::OrientedBox {
                half_extents: [
                    parcel.obb.half_extents[0] * 1.10,
                    parcel.obb.half_extents[1] * 1.10,
                ],
                ..parcel.obb
            };
            if interior_cutaway_obbs
                .iter()
                .any(|iobb| worldgen::obb_overlaps_sat(inflated_parcel, *iobb, 3.5))
            {
                continue;
            }
            let cx = (parcel.obb.center[0] - ox) as f32;
            let cz = (parcel.obb.center[1] - oz) as f32;
            let hw = parcel.obb.half_extents[0] as f32;
            let hd = parcel.obb.half_extents[1] as f32;
            if hw < 1.2 || hd < 1.2 {
                continue;
            }
            let rot = Quat::from_rotation_y(-(parcel.obb.angle_rad as f32));
            let grass_rgb = seasonal_turf_rgb(season, kit.style(Role::Grass).color, Terrain::Grass);
            let (yard_ref, park_ref) = match season {
                sandbox_world::Season::Winter => ([0.41, 0.42, 0.31], [0.37, 0.39, 0.29]),
                sandbox_world::Season::Autumn => ([0.44, 0.40, 0.28], [0.40, 0.38, 0.27]),
                _ => ([0.34, 0.46, 0.33], [0.31, 0.45, 0.31]),
            };
            let yard_tint = super::mix_color(grass_rgb, yard_ref, 0.52);
            let park_tint = super::mix_color(grass_rgb, park_ref, 0.64);
            let center = Vec3::new(cx, 0.018, cz);
            let is_civic_plaza = parcel.use_kind == ParcelUse::Civic
                && !hits_building(parcel.obb.center[0], parcel.obb.center[1], 3.2)
                && hw >= 5.2
                && hd >= 5.2;
            if is_civic_plaza {
                // Framed civic square court aligned flush to `NON_GRID_SIDEWALK_SURFACE_OFFSET_M`
                // (`+0.10 m`) with terracotta inlay & aquamarine `PoolWater` fountain.
                let stone_tint = color([0.79, 0.76, 0.70], 1.0);
                let clay_tint = color([0.66, 0.46, 0.35], 1.0);
                let plaza_base = Vec3::new(cx, walk_y, cz);
                geom.decor.surface_oriented_box(
                    Vec3::new(cx, walk_y * 0.5, cz),
                    Vec3::new(hw * 1.56, walk_y, hd * 1.56),
                    rot,
                    stone_tint,
                    Surface::Terrazzo,
                );
                geom.decor.surface_oriented_box(
                    plaza_base + Vec3::Y * 0.004,
                    Vec3::new(hw * 1.04, 0.008, hd * 1.04),
                    rot,
                    clay_tint,
                    Surface::ParkSetts,
                );
                if hw >= 6.4
                    && hd >= 6.4
                    && !hits_any_road(parcel.obb.center[0], parcel.obb.center[1], 4.2)
                {
                    let fr = 2.3_f32;
                    geom.decor.surface_oriented_box(
                        plaza_base + Vec3::Y * 0.15,
                        Vec3::new(fr * 2.0 + 0.55, 0.30, fr * 2.0 + 0.55),
                        rot,
                        curb_tint,
                        Surface::Terrazzo,
                    );
                    let wy = plaza_base.y + 0.28;
                    let wpt =
                        |lx: f32, lz: f32| plaza_base + rot * Vec3::new(lx, wy - plaza_base.y, lz);
                    geom.foundation.surface_face(
                        [wpt(-fr, -fr), wpt(-fr, fr), wpt(fr, fr), wpt(fr, -fr)],
                        color([0.12, 0.84, 0.92], 1.0),
                        Surface::PoolWater,
                    );
                    geom.decor.surface_oriented_box(
                        plaza_base + Vec3::Y * 0.62,
                        Vec3::new(0.76, 0.96, 0.76),
                        rot,
                        curb_tint,
                        Surface::Terrazzo,
                    );
                }
            } else {
                // Seamless overlapping interior courtyard lawn carpet (`v11b` — zero faint parcel seam lines).
                let turf_tint = if parcel.use_kind == ParcelUse::PocketPark {
                    park_tint
                } else {
                    yard_tint
                };
                let y_off = (parcel.id % 5) as f32 * 0.0006;
                // Only emit flat `y = 0.018` `2.10x` turf slabs on flat worlds; when 3D `geom.relief`
                // is active, `TerrainSurface` already renders continuous contoured `CutTurf` without
                // hovering flat `y = 0.018` planes over downhill valley cutaways.
                if geom.relief.is_none() {
                    let turf_batch = if geom.habitat_trees {
                        geom.ground_surfaces.with(Surface::CutTurf)
                    } else {
                        &mut geom.decor
                    };
                    turf_batch.surface_oriented_box(
                        center + Vec3::Y * y_off,
                        Vec3::new(hw * 2.10, 0.016, hd * 2.10),
                        rot,
                        turf_tint,
                        Surface::Grass,
                    );
                }
                // Velora Ep. 9 (`P1`/`P2`) interior central park gravel walkways, pergolas, benches & pond.
                let open_court = lod != Lod::Far
                    && hw >= 5.6
                    && hd >= 5.6
                    && !hits_building(parcel.obb.center[0], parcel.obb.center[1], 4.2)
                    && !hits_any_road(parcel.obb.center[0], parcel.obb.center[1], 3.8);
                if open_court {
                    let gravel = color([0.81, 0.77, 0.70], 1.0);
                    let path_y = center.y + 0.014 + y_off;
                    let med_r = 2.65_f32;
                    let cap_tint = color([0.74, 0.69, 0.61], 1.0);
                    let start_r = med_r * 0.68;
                    // March each cross-path arm independently and stop cleanly before any building
                    // or road curb (`v11c`), finishing dead-end tips with a low stone landing pad.
                    for (dx, dz, max_r, along_x) in [
                        (1.0_f32, 0.0_f32, (hw - 0.55).max(start_r), true),
                        (-1.0, 0.0, (hw - 0.55).max(start_r), true),
                        (0.0, 1.0, (hd - 0.55).max(start_r), false),
                        (0.0, -1.0, (hd - 0.55).max(start_r), false),
                    ] {
                        let mut reach = start_r;
                        while reach + 0.75 <= max_r {
                            let probe_r = reach + 0.75;
                            let pl = center + rot * Vec3::new(dx * probe_r, 0.0, dz * probe_r);
                            let pwx = ox + f64::from(pl.x);
                            let pwz = oz + f64::from(pl.z);
                            if hits_building(pwx, pwz, 1.25) || hits_any_road(pwx, pwz, 1.15) {
                                break;
                            }
                            reach = probe_r;
                        }
                        let arm_len = reach - start_r;
                        if arm_len >= 0.9 {
                            let mid_r = start_r + arm_len * 0.5;
                            let mp = Vec3::new(center.x, path_y, center.z)
                                + rot * Vec3::new(dx * mid_r, 0.0, dz * mid_r);
                            let sz = if along_x {
                                Vec3::new(arm_len, 0.016, 1.85)
                            } else {
                                Vec3::new(1.85, 0.016, arm_len)
                            };
                            if geom.habitat_trees {
                                let gb = geom.ground_surfaces.with(Surface::YardGradedStone);
                                let gt = color([0.74, 0.71, 0.65], 1.0);
                                gb.surface_oriented_box(mp, sz, rot, gt, Surface::Concrete);
                                let phx = sz.x * 0.5;
                                let phz = sz.z * 0.5;
                                let p = |x: f32, z: f32| mp + rot * Vec3::new(x, 0.010, z);
                                gb.projected_surface_face(
                                    [p(-phx, phz), p(phx, phz), p(phx, -phz), p(-phx, -phz)],
                                    gt,
                                    Surface::YardGradedStone,
                                    surfaces::SurfaceProjection {
                                        origin: mp,
                                        u: rot * Vec3::X,
                                        v: rot * Vec3::Z,
                                    },
                                );
                            } else {
                                geom.decor.surface_oriented_box(
                                    mp,
                                    sz,
                                    rot,
                                    gravel,
                                    Surface::Concrete,
                                );
                            }
                            let tip_p = Vec3::new(center.x, path_y + 0.004, center.z)
                                + rot * Vec3::new(dx * (reach - 0.36), 0.0, dz * (reach - 0.36));
                            let cap_sz = if along_x {
                                Vec3::new(0.82, 0.018, 2.28)
                            } else {
                                Vec3::new(2.28, 0.018, 0.82)
                            };
                            if geom.habitat_trees {
                                geom.ground_surfaces
                                    .with(Surface::CornerClaySetts)
                                    .oriented_box(
                                        tip_p,
                                        cap_sz,
                                        rot,
                                        color([0.74, 0.71, 0.66], 1.0),
                                    );
                            } else {
                                geom.decor.surface_oriented_box(
                                    tip_p,
                                    cap_sz,
                                    rot,
                                    cap_tint,
                                    Surface::Concrete,
                                );
                            }
                        }
                    }
                    if geom.habitat_trees {
                        geom.ground_surfaces
                            .with(Surface::CornerClaySetts)
                            .oriented_box(
                                Vec3::new(center.x, path_y + 0.006, center.z),
                                Vec3::new(med_r * 2.0, 0.018, med_r * 2.0),
                                rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
                                color([0.72, 0.69, 0.64], 1.0),
                            );
                    } else {
                        geom.decor.surface_oriented_box(
                            Vec3::new(center.x, path_y + 0.006, center.z),
                            Vec3::new(med_r * 2.0, 0.018, med_r * 2.0),
                            rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
                            cap_tint,
                            Surface::Concrete,
                        );
                    }
                    if parcel.use_kind == ParcelUse::PocketPark || parcel.id.is_multiple_of(3) {
                        // Tranquil limestone-rimmed reflecting `PoolWater` fountain basin (`v12e` PBR).
                        let fr = 1.65_f32;
                        super::non_grid::draw_box_projected(
                            &mut geom.foundation,
                            center + Vec3::Y * 0.14,
                            rot,
                            Vec3::new(fr * 2.0 + 0.44, 0.26, fr * 2.0 + 0.44),
                            curb_tint,
                            Surface::ResidentialLimestone,
                        );
                        let wy = 0.26_f32;
                        let wpt = |lx: f32, lz: f32| center + rot * Vec3::new(lx, wy, lz);
                        geom.foundation.surface_face(
                            [wpt(-fr, -fr), wpt(-fr, fr), wpt(fr, fr), wpt(fr, -fr)],
                            color([0.10, 0.84, 0.92], 1.0),
                            Surface::PoolWater,
                        );
                        super::non_grid::draw_box_projected(
                            &mut geom.foundation,
                            center + Vec3::Y * 0.48,
                            rot,
                            Vec3::new(0.56, 0.68, 0.56),
                            curb_tint,
                            Surface::ResidentialLimestone,
                        );
                    } else if parcel.id % 3 == 1 {
                        // Warm PBR cedar-slat shade pergola crowning the courtyard junction (`v12e`).
                        let ph = 2.65_f32;
                        let pr = 1.85_f32;
                        let pergola_wood = color([0.74, 0.64, 0.54], 1.0);
                        for &(px, pz) in &[(-pr, -pr), (pr, -pr), (-pr, pr), (pr, pr)] {
                            super::non_grid::draw_box_projected(
                                &mut geom.foundation,
                                center + rot * Vec3::new(px, ph * 0.5, pz),
                                rot,
                                Vec3::new(0.18, ph, 0.18),
                                pergola_wood,
                                Surface::DoorTimber,
                            );
                        }
                        for bi in -3..=3 {
                            let off = bi as f32 * 0.62;
                            super::non_grid::draw_box_projected(
                                &mut geom.foundation,
                                center + rot * Vec3::new(0.0, ph + 0.08, off),
                                rot,
                                Vec3::new(pr * 2.25, 0.12, 0.14),
                                pergola_wood,
                                Surface::DoorTimber,
                            );
                        }
                    }
                    // Open-courtyard park benches and litter bins are spawned below from shared
                    // `nav_topology::non_grid_street_fixtures_in_chunk` so they match `sandbox_world::nav` 1:1.
                }
            }
            // Sculpted GLB flowering clumps & GPU-instanced elms/birches spawn in `outdoors.rs` (`v12b`).
            if lod != Lod::Far && !geom.habitat_trees {
                for (oi, &(lx, lz)) in [
                    (-hw * 0.30, -hd * 0.28),
                    (hw * 0.30, hd * 0.28),
                    (-hw * 0.58, hd * 0.52),
                    (hw * 0.58, -hd * 0.52),
                ]
                .iter()
                .enumerate()
                {
                    let wp_local = center + rot * Vec3::new(lx, 0.025, lz);
                    let wx = ox + f64::from(wp_local.x);
                    let wz = oz + f64::from(wp_local.z);
                    if !hits_building(wx, wz, 2.35)
                        && !hits_any_road(wx, wz, 2.65)
                        && (parcel.id + oi).is_multiple_of(2)
                    {
                        super::site_frontage::emit_layered_shrub(&mut geom.decor, wp_local, 0.62);
                    }
                }
            }
        }
    }

    paving::draw(geom, &surface, lod);
    let mut street_trees: Vec<(Vec3, f32)> = Vec::new();
    let mut street_lamps: Vec<(Vec3, Quat)> = Vec::new();
    if lod != Lod::Far {
        let street = region.street_plan(coord, pinned_legacy);
        let wood = color([0.48, 0.34, 0.22], 1.0);
        let iron = color([0.19, 0.21, 0.24], 1.0);
        for fix in &street.fixtures {
            let lx = (fix.center[0] - ox) as f32;
            let lz = (fix.center[1] - oz) as f32;
            let rot = Quat::from_rotation_y(fix.yaw_rad);
            match fix.kind {
                StreetFixtureKind2D::TreePit => {
                    let pit_size = (fix.radius_m as f32 * 2.0).clamp(0.96, 1.24);
                    street_trees.push((Vec3::new(lx, walk_y + 0.004, lz), pit_size));
                }
                StreetFixtureKind2D::StreetLamp => {
                    street_lamps.push((Vec3::new(lx, walk_y, lz), rot));
                }
                StreetFixtureKind2D::ParkBench => {
                    let bp = Vec3::new(lx, walk_y, lz);
                    if geom.habitat_trees {
                        let path = if fix.variant.is_multiple_of(2) {
                            "kits/models/park126-bench-timber.glb"
                        } else {
                            "kits/models/park126-bench-civic.glb"
                        };
                        geom.outdoor_imports.push(ImportedFixture {
                            path,
                            pose: Transform::from_translation(bp).with_rotation(rot),
                        });
                    } else {
                        geom.decor.surface_oriented_box(
                            bp + Vec3::Y * 0.42,
                            Vec3::new(1.55, 0.09, 0.48),
                            rot,
                            wood,
                            Surface::Oak,
                        );
                        geom.decor.surface_oriented_box(
                            bp + rot * Vec3::new(0.0, 0.72, -0.20),
                            Vec3::new(1.55, 0.40, 0.08),
                            rot,
                            wood,
                            Surface::Oak,
                        );
                        for blx in [-0.62_f32, 0.62] {
                            geom.decor.surface_oriented_box(
                                bp + rot * Vec3::new(blx, 0.22, 0.0),
                                Vec3::new(0.09, 0.42, 0.46),
                                rot,
                                iron,
                                Surface::Sheet,
                            );
                        }
                    }
                }
                StreetFixtureKind2D::LitterBin => {
                    if geom.habitat_trees {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/gallery-litter-bin.glb",
                            pose: Transform::from_translation(Vec3::new(lx, walk_y, lz))
                                .with_rotation(rot),
                        });
                    }
                }
            }
        }
    }

    let pit_tint = color([0.27, 0.24, 0.20], 1.0);
    let lamp_iron = color([0.16, 0.18, 0.21], 1.0);
    let lamp_glass = color([1.0, 0.92, 0.74], 0.85);
    let lamp_head = color([1.0, 0.87, 0.52], 1.35);
    let pit_batch = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::GardenMulch)
    } else {
        &mut geom.decor
    };
    for (pos, pit_size) in street_trees {
        pit_batch.surface_oriented_box(
            pos,
            Vec3::new(pit_size, 0.026, pit_size),
            Quat::IDENTITY,
            pit_tint,
            Surface::Concrete,
        );
    }
    for (pos, rot) in street_lamps {
        // Heritage wrought-iron streetlamp post, stepped pagoda hood, 4 corner mullions,
        // translucent `Surface::Glass` outer lantern panes & warm glowing diffuser core (`D15`).
        for (off, sz) in [
            (Vec3::new(0.0, 0.275, 0.0), Vec3::new(0.26, 0.55, 0.26)),
            (Vec3::new(0.0, 2.15, 0.0), Vec3::new(0.11, 3.85, 0.11)),
            (Vec3::new(0.0, 4.02, 0.0), Vec3::new(0.22, 0.08, 0.22)),
            (Vec3::new(0.0, 4.10, 0.0), Vec3::new(0.36, 0.05, 0.36)),
            (Vec3::new(0.0, 4.52, 0.0), Vec3::new(0.46, 0.07, 0.46)),
            (Vec3::new(0.0, 4.59, 0.0), Vec3::new(0.28, 0.07, 0.28)),
            (Vec3::new(0.0, 4.67, 0.0), Vec3::new(0.06, 0.12, 0.06)),
        ] {
            geom.decor
                .surface_oriented_box(pos + off, sz, rot, lamp_iron, Surface::Sheet);
        }
        for (mx, mz) in [
            (-0.145_f32, -0.145_f32),
            (0.145, -0.145),
            (-0.145, 0.145),
            (0.145, 0.145),
        ] {
            geom.decor.surface_oriented_box(
                pos + rot * Vec3::new(mx, 4.31, mz),
                Vec3::new(0.036, 0.38, 0.036),
                rot,
                lamp_iron,
                Surface::Sheet,
            );
        }
        let bulb_pos = pos + Vec3::Y * 4.31;
        geom.decor.surface_oriented_box(
            bulb_pos,
            Vec3::new(0.29, 0.34, 0.29),
            rot,
            lamp_glass,
            Surface::Glass,
        );
        geom.lamp_bulbs
            .oriented_box(bulb_pos, Vec3::new(0.19, 0.24, 0.19), rot, lamp_head);
        geom.lamp_anchors.push(bulb_pos);
    }
}

#[derive(Clone, Copy)]
pub(super) struct FieldPattern {
    crop: u64,
    across_x: bool,
    vigor: f32,
}

fn field_pattern(seed: u64, point: Point) -> FieldPattern {
    let parcel = Point::new(point.x.div_euclid(192), point.y.div_euclid(240));
    let pattern = visual_sample(seed ^ 0x92e2_a1ea_d941_b515, parcel);
    FieldPattern {
        crop: pattern % 3,
        across_x: pattern & 8 == 0,
        vigor: unit(pattern >> 32),
    }
}

fn field_rows(
    batch: &mut Batch,
    center: Vec3,
    style: &Style,
    pattern: FieldPattern,
    [start, end]: [f32; 2],
    lod: Lod,
) {
    let crop = match pattern.crop {
        0 => [0.55, 0.41, 0.22],
        1 => [0.69, 0.56, 0.29],
        _ => [0.43, 0.53, 0.27],
    };
    let offset = |row, y| {
        if pattern.across_x {
            Vec3::new(0.0, y, row)
        } else {
            Vec3::new(row, y, 0.0)
        }
    };
    let width = 0.25 + pattern.vigor * 0.09;
    let along = if pattern.across_x { Vec3::X } else { Vec3::Z };
    let length = end - start;
    let size = if pattern.across_x {
        Vec2::new(length, width)
    } else {
        Vec2::new(width, length)
    };
    let tint = mix_color(crop, style.accent, 0.17);
    for row in [-0.25, 0.25] {
        if lod == Lod::Near && pattern.crop != 0 {
            let height = 0.13 + 0.12 * pattern.vigor;
            let at =
                |distance, across, rise| center + offset(row + across, rise) + along * distance;
            for (inner, outer) in [(-width * 0.5, 0.0), (0.0, width * 0.5)] {
                let rise = |side| if side == 0.0 { height } else { 0.008 };
                let mut face = [
                    at(start, inner, rise(inner)),
                    at(start, outer, rise(outer)),
                    at(end, outer, rise(outer)),
                    at(end, inner, rise(inner)),
                ];
                if !pattern.across_x {
                    face.reverse();
                }
                batch.face(face, tint);
            }
        } else {
            let midpoint = along * ((start + end) * 0.5);
            batch.horizontal(center + offset(row, 0.004) + midpoint, size, tint);
        }
    }
}

fn loam_ridges(
    batch: &mut Batch,
    center: Vec3,
    soil: Tint,
    pattern: FieldPattern,
    [start, end]: [f32; 2],
    lod: Lod,
) {
    if pattern.crop == 0 || lod == Lod::Far {
        return;
    }
    let (along, across) = if pattern.across_x {
        (Vec3::X, Vec3::Z)
    } else {
        (Vec3::Z, Vec3::X)
    };
    let width = 0.32 + 0.06 * pattern.vigor;
    let height = 0.045 + 0.022 * pattern.vigor;
    let cross_section: &[(f32, f32)] = if lod == Lod::Near {
        &[
            (-0.5, 0.002),
            (-0.23, 0.76 * height),
            (0.0, height),
            (0.23, 0.82 * height),
            (0.5, 0.002),
        ]
    } else {
        &[(-0.5, 0.002), (0.0, height), (0.5, 0.002)]
    };
    let lift = |distance: f32| if distance.abs() < 0.49 { 0.25 } else { 1.0 };
    let tint = [soil[0] * 0.93, soil[1] * 0.93, soil[2] * 0.93, soil[3]];
    for ridge in [-0.25, 0.25] {
        let at = |distance: f32, lateral, rise| {
            center
                + along * distance
                + across * (ridge + lateral * width)
                + Vec3::Y * (0.002 + rise * lift(distance))
        };
        for pair in cross_section.windows(2) {
            let [(left, low), (right, high)] = [pair[0], pair[1]];
            let mut face = [
                at(start, left, low),
                at(start, right, high),
                at(end, right, high),
                at(end, left, low),
            ];
            if !pattern.across_x {
                face.reverse();
            }
            batch.face(face, tint);
        }
    }
}

/// Vary the clod colour over whole patches while keeping shared tile vertices identical.
/// Balance ground-tile grass/forest sRGB against yellow Lab `b* > 24` drift and apply
/// season-consistent winter frost-sage / autumn russet tinting matching `outdoors.rs`.
pub(super) fn seasonal_turf_rgb(
    season: sandbox_world::Season,
    base: [f32; 3],
    terrain: Terrain,
) -> [f32; 3] {
    let mut r = base[0];
    let mut g = base[1];
    let mut b = base[2].max(base[1] * 0.72).max(base[0] * 0.78);
    if terrain == Terrain::Forest {
        r *= 0.90;
        g *= 0.92;
        b *= 0.92;
    }
    match season {
        sandbox_world::Season::Winter => {
            // Warm dormant olive/sage-ochre synced 1:1 with `outdoors.rs` & `natural_soil.wesl`.
            let y = (0.299 * r + 0.587 * g + 0.114 * b).max(0.42);
            [
                (r * 0.36 + y * 0.64 * 1.07).min(0.66),
                (g * 0.36 + y * 0.64 * 1.02).min(0.64),
                (b * 0.36 + y * 0.64 * 0.74).min(0.48),
            ]
        }
        sandbox_world::Season::Autumn => [
            (r * 0.72 + 0.14).min(0.62),
            (g * 0.72 + 0.11).min(0.58),
            (b * 0.72 + 0.08).min(0.46),
        ],
        _ => [r, g, b],
    }
}

pub(in crate::assembly_view) fn loam_tint(
    seed: u64,
    point: Point,
    [dx, dz]: [i32; 2],
    tint: Tint,
) -> Tint {
    let [x, z] = [2 * point.x + dx, 2 * point.y + dz];
    let field = |period, salt| {
        let cell = Point::new(x.div_euclid(period), z.div_euclid(period));
        let ease = |offset: i32| {
            let t = offset.rem_euclid(period) as f32 / period as f32;
            t * t * (3.0 - 2.0 * t)
        };
        let blend = |a, b, t| a + (b - a) * t;
        let at = |i, j| {
            unit(visual_sample(
                seed ^ salt,
                Point::new(cell.x + i, cell.y + j),
            ))
        };
        let a = blend(at(0, 0), at(1, 0), ease(x));
        let b = blend(at(0, 1), at(1, 1), ease(x));
        blend(a, b, ease(z))
    };
    let light = 0.75 + 0.37 * field(29, 0x8bf2_be36) + 0.10 * field(11, 0x51f4_7a81);
    [tint[0] * light, tint[1] * light, tint[2] * light, tint[3]]
}

/// Primary mainline track unit tangent `[dir_x, dir_z]` departing `station_id`.
/// Fitted stations use the physical tangent shared by every service.
pub(crate) fn surface_rail_station_tangent(region: &RegionalWorld, station_id: Point) -> [f64; 2] {
    if let Some(access) = region
        .station_accesses()
        .iter()
        .find(|a| a.station.id == station_id)
    {
        return access.station.tangent();
    }
    if let Some(route) = region.passenger_service(station_id) {
        return route.position(0.).tangent;
    }
    let segs = region.surface_rail_showcase_segments();
    if let Some(seg) = segs.iter().find(|s| {
        s.kind == worldgen::RailLineKind::Mainline && (s.from == station_id || s.to == station_id)
    }) {
        let (dx, dz) = if seg.from == station_id {
            (
                f64::from(seg.to.x - seg.from.x),
                f64::from(seg.to.y - seg.from.y),
            )
        } else {
            (
                f64::from(seg.from.x - seg.to.x),
                f64::from(seg.from.y - seg.to.y),
            )
        };
        let len = dx.hypot(dz);
        if len > 0.1 {
            return [dx / len, dz / len];
        }
    }
    [1.0, 0.0]
}

#[allow(clippy::too_many_arguments)]
fn clip_rail_interval(
    ax: f64,
    az: f64,
    dir_x: f64,
    dir_z: f64,
    min_s: f64,
    max_s: f64,
    lo: f64,
    hi: f64,
) -> Option<(f64, f64)> {
    let mut t0 = min_s;
    let mut t1 = max_s;
    for (o, d) in [(ax, dir_x), (az, dir_z)] {
        if d.abs() < 1e-9 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let a = (lo - o) / d;
            let b = (hi - o) / d;
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t1 > t0 + 0.05).then_some((t0, t1))
}

#[allow(clippy::too_many_arguments)]
fn emit_rail_strip(
    decor: &mut Batch,
    ax: f64,
    az: f64,
    dir_x: f64,
    dir_z: f64,
    perp_x: f64,
    perp_z: f64,
    s0: f64,
    s1: f64,
    lat: f64,
    hw: f64,
    y0: f64,
    y1: f64,
    tint: Tint,
    surface: Surface,
) {
    let pt = |s: f64, l: f64, y: f64| {
        Vec3::new(
            (ax + dir_x * s + perp_x * l) as f32,
            y as f32,
            (az + dir_z * s + perp_z * l) as f32,
        )
    };
    // Subdivide strips > 2.0 m along track so `geom.decor.grade(relief)` conforms smoothly over
    // hillside grades instead of spanning rigid multi-metre chords above valleys (`D1`).
    let span = (s1 - s0).abs();
    let subs = ((span / 2.0).ceil() as usize).clamp(1, 32);
    for i in 0..subs {
        let a = s0 + (s1 - s0) * (i as f64 / subs as f64);
        let b = s0 + (s1 - s0) * ((i + 1) as f64 / subs as f64);
        let lower = [
            pt(a, lat - hw, y0),
            pt(a, lat + hw, y0),
            pt(b, lat + hw, y0),
            pt(b, lat - hw, y0),
        ];
        let upper = [
            pt(a, lat - hw, y1),
            pt(a, lat + hw, y1),
            pt(b, lat + hw, y1),
            pt(b, lat - hw, y1),
        ];
        decor.surface_prism(lower, upper, tint, surface);
    }
}

fn draw_surface_rail(decor: &mut Batch, region: &RegionalWorld, coord: ChunkCoord, lod: Lod) {
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let lo = -0.5_f64;
    let hi = f64::from(CHUNK_SIZE) - 0.5;

    let ballast_tint = color([0.42, 0.40, 0.37], 1.0);
    let tie_tint = color([0.33, 0.24, 0.17], 1.0);
    let rail_tint = color([0.52, 0.54, 0.57], 1.0);
    let platform_tint = color([0.58, 0.57, 0.53], 1.0);
    let safety_edge_tint = color([0.82, 0.68, 0.22], 1.0);
    let canopy_tint = color([0.32, 0.37, 0.40], 1.0);

    let stations = region.rail_stations();
    let mainline_segs = region.surface_rail_showcase_segments();

    for station in stations {
        // Quick chunk cull around station platform & tail-track envelope (`[-22..+26 m]`).
        if (station.id.x - (origin.x + CHUNK_SIZE / 2)).abs() > 48
            || (station.id.y - (origin.y + CHUNK_SIZE / 2)).abs() > 48
        {
            continue;
        }
        let [dir_x, dir_z] = surface_rail_station_tangent(region, station.id);
        let perp_x = -dir_z;
        let perp_z = dir_x;
        let ax = f64::from(station.id.x) - ox;
        let az = f64::from(station.id.y) - oz;

        // Place boarding canopy & primary platform on the far side relative to the `(+1, +1, +1)`
        // isometric camera so the roof shelter never occludes the cutaway railcar interior, while
        // keeping `lat ∈ [±1.70, ±4.45]` cleanly clear of the `±1.529 m` Siemens Venture car body.
        let canopy_side = if perp_x + perp_z < 0.0 {
            1.0_f64
        } else {
            -1.0_f64
        };
        let near_side = -canopy_side;

        // 1. Primary boarding platform (`[-4.45..-1.70]` or `[+1.70..+4.45]`) + tactile safety strip.
        let main_lat = canopy_side * 3.075;
        if let Some((s0, s1)) = clip_rail_interval(
            ax + perp_x * main_lat,
            az + perp_z * main_lat,
            dir_x,
            dir_z,
            -20.0,
            24.0,
            lo,
            hi,
        ) {
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                s0,
                s1,
                main_lat,
                1.375,
                0.0,
                0.50,
                platform_tint,
                Surface::Terrazzo,
            );
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                s0,
                s1,
                canopy_side * 1.80,
                0.09,
                0.50,
                0.52,
                safety_edge_tint,
                Surface::Concrete,
            );
        }

        // 2. Opposite-side boarding curb (`[1.70..3.60]` on near side) — cleanly clear of railcar.
        let near_lat = near_side * 2.65;
        if let Some((s0, s1)) = clip_rail_interval(
            ax + perp_x * near_lat,
            az + perp_z * near_lat,
            dir_x,
            dir_z,
            -20.0,
            24.0,
            lo,
            hi,
        ) {
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                s0,
                s1,
                near_lat,
                0.95,
                0.0,
                0.42,
                platform_tint,
                Surface::Terrazzo,
            );
        }

        // 3. Continuous tail track (`[-21.0..0.0]`) behind `station.id` so a terminal mainline
        //    station never leaves the rear half of the 26 m railcar overhanging bare grass.
        let has_tail_mainline = mainline_segs.iter().any(|seg| {
            if seg.kind != worldgen::RailLineKind::Mainline
                || (seg.from != station.id && seg.to != station.id)
            {
                return false;
            }
            let (ox_d, oz_d) = if seg.from == station.id {
                (
                    f64::from(seg.to.x - seg.from.x),
                    f64::from(seg.to.y - seg.from.y),
                )
            } else {
                (
                    f64::from(seg.from.x - seg.to.x),
                    f64::from(seg.from.y - seg.to.y),
                )
            };
            ox_d * dir_x + oz_d * dir_z < -0.5 * ox_d.hypot(oz_d)
        });
        if !has_tail_mainline
            && let Some((t0, t1)) = clip_rail_interval(ax, az, dir_x, dir_z, -21.0, 0.0, lo, hi)
        {
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                t0,
                t1,
                0.0,
                1.45,
                0.0,
                0.07,
                ballast_tint,
                Surface::Concrete,
            );
            for rail_lat in [-0.7175_f64, 0.7175_f64] {
                emit_rail_strip(
                    decor,
                    ax,
                    az,
                    dir_x,
                    dir_z,
                    perp_x,
                    perp_z,
                    t0,
                    t1,
                    rail_lat,
                    0.045,
                    0.11,
                    0.21,
                    rail_tint,
                    Surface::Concrete,
                );
            }
            let tie_step = if lod == Lod::Far { 1.5 } else { 0.75 };
            let first_tie = (t0 / tie_step).ceil() as i64;
            let last_tie = ((t1 - 0.01) / tie_step).floor() as i64;
            for idx in first_tie..=last_tie {
                let s = idx as f64 * tie_step;
                emit_rail_strip(
                    decor,
                    ax,
                    az,
                    dir_x,
                    dir_z,
                    perp_x,
                    perp_z,
                    s - 0.10,
                    s + 0.10,
                    0.0,
                    1.05,
                    0.07,
                    0.12,
                    tie_tint,
                    Surface::Concrete,
                );
            }
        }

        // 4. Tangent-aligned sheltered canopy on the far platform (`lat = canopy_side * 3.35`,
        //    outer edge `2.35 m` from track center -> `82 cm` clear of the `1.53 m` car body!).
        if station.id.chunk() == coord && lod != Lod::Far {
            let canopy_lat = canopy_side * 3.35;
            for post_s in [-3.4_f64, 3.4_f64] {
                emit_rail_strip(
                    decor,
                    ax,
                    az,
                    dir_x,
                    dir_z,
                    perp_x,
                    perp_z,
                    post_s - 0.08,
                    post_s + 0.08,
                    canopy_lat,
                    0.08,
                    0.50,
                    3.05,
                    rail_tint,
                    Surface::Sheet,
                );
            }
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                -4.8,
                4.8,
                canopy_lat,
                1.00,
                3.02,
                3.18,
                canopy_tint,
                Surface::Sheet,
            );
        }
    }

    for seg in region.rail_segments_in_chunk(coord) {
        let ax = f64::from(seg.from.x) - ox;
        let az = f64::from(seg.from.y) - oz;
        let bx = f64::from(seg.to.x) - ox;
        let bz = f64::from(seg.to.y) - oz;
        let dx = bx - ax;
        let dz = bz - az;
        let len = dx.hypot(dz);
        if len < 0.1 {
            continue;
        }
        let dir_x = dx / len;
        let dir_z = dz / len;
        let perp_x = -dir_z;
        let perp_z = dir_x;

        let is_main = seg.kind == worldgen::RailLineKind::Mainline;
        // Keep industrial freight spurs from slicing diagonally across passenger platforms.
        let min_s = if !is_main && stations.iter().any(|st| st.id == seg.from) {
            24.0_f64
        } else {
            0.0_f64
        };
        if min_s >= len {
            continue;
        }

        let Some((t0, t1)) = clip_rail_interval(ax, az, dir_x, dir_z, min_s, len, lo, hi) else {
            continue;
        };

        emit_rail_strip(
            decor,
            ax,
            az,
            dir_x,
            dir_z,
            perp_x,
            perp_z,
            t0,
            t1,
            0.0,
            if is_main { 1.45 } else { 1.25 },
            0.0,
            0.07,
            ballast_tint,
            Surface::Concrete,
        );
        for rail_lat in [-0.7175_f64, 0.7175_f64] {
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                t0,
                t1,
                rail_lat,
                0.045,
                0.11,
                0.21,
                rail_tint,
                Surface::Concrete,
            );
        }
        let tie_step = if lod == Lod::Far { 1.5 } else { 0.75 };
        let first_tie = (t0 / tie_step).ceil() as i64;
        let last_tie = (t1 / tie_step).floor() as i64;
        for idx in first_tie..=last_tie {
            let s = idx as f64 * tie_step;
            emit_rail_strip(
                decor,
                ax,
                az,
                dir_x,
                dir_z,
                perp_x,
                perp_z,
                s - 0.10,
                s + 0.10,
                0.0,
                1.05,
                0.07,
                0.12,
                tie_tint,
                Surface::Concrete,
            );
        }
    }
}

fn draw_street_utilities(decor: &mut Batch, region: &RegionalWorld, coord: ChunkCoord, lod: Lod) {
    use worldgen::UtilityKind;

    let origin = coord.origin();
    let pole_tint = color([0.36, 0.28, 0.20], 1.0);
    let metal_tint = color([0.45, 0.48, 0.50], 1.0);
    let wire_tint = color([0.16, 0.17, 0.19], 1.0);
    let hydrant_tint = color([0.74, 0.18, 0.16], 1.0);
    let iron_tint = color([0.24, 0.25, 0.27], 1.0);
    let concrete_tint = color([0.56, 0.55, 0.51], 1.0);
    let sign_tint = color([0.76, 0.62, 0.18], 1.0);

    let (ng_util_roads, ng_util_parcels, ng_util_bldgs) = if region.features().non_grid_towns {
        (
            region.non_grid_road_edges_in_chunk(coord),
            region.non_grid_parcels_in_chunk(coord),
            region.non_grid_buildings_in_chunk(coord),
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };

    for util in region.utilities_in_chunk(coord) {
        if point_inside_megaproject_or_nts_region(region, util.point, 4.5, 2) {
            continue;
        }
        if ((!ng_util_roads.is_empty() || !ng_util_parcels.is_empty())
            && tile_inside_non_grid_footprint_padded(
                util.point,
                &ng_util_roads,
                &ng_util_parcels,
                0.8,
                0.5,
            ))
            || ng_util_bldgs.iter().any(|b| {
                b.use_kind != worldgen::regional::ParcelUse::PocketPark
                    && b.contains_padded(f64::from(util.point.x), f64::from(util.point.y), 0.65)
            })
        {
            continue;
        }
        let base = ground(util.point) - ground(origin);
        let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(util.facing % 4));
        match util.kind {
            UtilityKind::PowerPole | UtilityKind::Transformer => {
                decor.surface_box(
                    base + Vec3::Y * 2.9,
                    Vec3::new(0.18, 5.8, 0.18),
                    pole_tint,
                    Surface::Concrete,
                );
                decor.surface_oriented_box(
                    base + Vec3::Y * 5.45,
                    Vec3::new(1.35, 0.12, 0.12),
                    rot,
                    pole_tint,
                    Surface::Concrete,
                );
                if util.kind == UtilityKind::Transformer {
                    decor.surface_oriented_box(
                        base + rot * Vec3::new(0.0, 4.45, 0.28),
                        Vec3::new(0.42, 0.68, 0.42),
                        rot,
                        metal_tint,
                        Surface::Sheet,
                    );
                }
                if lod != Lod::Far
                    && let Some(target) = util.connected_to
                {
                    let to = ground(target) - ground(origin);
                    let delta = to - base;
                    let len = delta.xz().length();
                    if len > 0.5 && len <= 48.0 {
                        let mid = base + delta * 0.5 + Vec3::Y * 5.52;
                        let wire_rot = Quat::from_rotation_y(-delta.z.atan2(delta.x));
                        decor.surface_oriented_box(
                            mid,
                            Vec3::new(len, 0.03, 0.03),
                            wire_rot,
                            wire_tint,
                            Surface::Concrete,
                        );
                    }
                }
            }
            UtilityKind::FireHydrant => {
                decor.surface_box(
                    base + Vec3::Y * 0.34,
                    Vec3::new(0.22, 0.68, 0.22),
                    hydrant_tint,
                    Surface::Concrete,
                );
                decor.surface_box(
                    base + Vec3::Y * 0.70,
                    Vec3::new(0.16, 0.10, 0.16),
                    metal_tint,
                    Surface::Sheet,
                );
                if lod == Lod::Near {
                    decor.surface_oriented_box(
                        base + Vec3::Y * 0.50,
                        Vec3::new(0.36, 0.10, 0.10),
                        rot,
                        metal_tint,
                        Surface::Sheet,
                    );
                }
            }
            UtilityKind::StormGrate => {
                decor.surface_box(
                    base + Vec3::Y * 0.012,
                    Vec3::new(0.62, 0.02, 0.42),
                    iron_tint,
                    Surface::Sheet,
                );
            }
            UtilityKind::Manhole => {
                decor.surface_box(
                    base + Vec3::Y * 0.012,
                    Vec3::new(0.64, 0.02, 0.64),
                    iron_tint,
                    Surface::Sheet,
                );
            }
            UtilityKind::Culvert => {
                decor.surface_box(
                    base + Vec3::Y * 0.22,
                    Vec3::new(0.92, 0.44, 0.34),
                    concrete_tint,
                    Surface::Concrete,
                );
                decor.surface_box(
                    base + Vec3::Y * 0.16,
                    Vec3::new(0.42, 0.28, 0.38),
                    iron_tint,
                    Surface::Sheet,
                );
            }
            UtilityKind::RoadSign => {
                decor.surface_box(
                    base + Vec3::Y * 1.05,
                    Vec3::new(0.07, 2.1, 0.07),
                    metal_tint,
                    Surface::Sheet,
                );
                decor.surface_oriented_box(
                    base + Vec3::Y * 1.95,
                    Vec3::new(0.54, 0.54, 0.04),
                    rot,
                    sign_tint,
                    Surface::Concrete,
                );
            }
            UtilityKind::PowerLine => {}
        }
    }
}

fn floor_detail(batch: &mut Batch, center: Vec3, style: &Style, sample: u64) {
    let detail = mix_color(style.color, style.accent, 0.25);
    let (length, spacing) = match style.variant {
        Variant::Planked => (0.99, 0.29),
        Variant::Ribbed => (0.95, 0.42),
        Variant::Plain => return,
    };
    let stagger = if sample & 1 == 0 { 0.045 } else { -0.045 };
    for row in [-spacing, spacing] {
        batch.horizontal(
            center + Vec3::new(0.0, 0.003, row + stagger),
            Vec2::new(length, 0.016),
            detail,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_projection_raised_corner_and_fitted_table_share_the_actual_shop() {
        use worldgen::furnishing::dressing::{DressingKind, room_dressings};
        use worldgen::regional::{PCG_V2_REGION_GENERATOR_VERSION, RegionalWorld};
        let seed = 42;
        let version = PCG_V2_REGION_GENERATOR_VERSION;
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let stand = Point::new(63107, -212307);
        let counter = Point::new(stand.x - 1, stand.y);
        let coord = stand.chunk();
        let plan = region
            .buildings_in_chunk(coord)
            .into_iter()
            .find(|p| p.tiles.contains(&counter))
            .expect("fitted shop");
        let pad = region
            .parcel_pads_in_chunk(coord)
            .into_iter()
            .find(|p| p.building_id == plan.id)
            .unwrap();
        let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let base = room_dressings(seed, version, &plan, floor);
        assert!(
            base.iter()
                .any(|m| m.anchor == counter && m.kind == DressingKind::Bonsai)
        );
        let relief = region.terrain_surface(coord).unwrap();
        let world = Sandbox::from_region_at(region, stand).unwrap();
        let index = dressing::Index::default();
        let display = dressing::Binding::with_index(&index, true, &world, &plan).unwrap();
        assert!(
            display
                .marks()
                .iter()
                .all(|m| m.anchor != counter || m.kind != DressingKind::Bonsai)
        );
        for m in base.iter().filter(|m| m.kind == DressingKind::Painting) {
            assert!(display.marks().contains(m));
        }
        let mut geo = ChunkGeometry::default();
        geo.record_floor(&plan, coord, pad.pad_cm as f32 * 0.01);
        let kit = Kit::default();
        let expected = pad.pad_cm as f32 * 0.01 + FLOOR;
        let mut raised = 0;
        for &p in plan.tiles.iter().filter(|p| p.chunk() == coord) {
            let tile = world.tile(p);
            if tile.terrain != Terrain::Floor {
                continue;
            }
            let start = geo.foundation.positions.len();
            geo.tile(&world, p, tile, None, Some(Lod::Near), &kit);
            let slab = &geo.foundation.positions[start..];
            assert!(slab.len() >= 4);
            for &[x, y, z] in slab {
                if terrain_surface_y(&relief, x, z) + FLOOR > expected + 0.20 {
                    raised += 1;
                }
                assert!((expected - 0.00001..=expected + 0.0031).contains(&y));
            }
        }
        assert_eq!(
            raised, 0,
            "parcel pad perimeter clamp must keep uphill terrain from bleeding above the shop floor"
        );
        assert!(geo.ground.positions.is_empty() && geo.decor.positions.is_empty());
        assert!(
            geo.floor_heights
                .keys()
                .all(|p| p.chunk() == coord && plan.tiles.contains(p))
        );
    }

    #[test]
    fn loam_ridges_fit_the_tile_and_end_below_the_continuous_crest() {
        let color = [0.22, 0.18, 0.12, 1.0];
        for across_x in [true, false] {
            let mut pattern = FieldPattern {
                crop: 0,
                across_x,
                vigor: 1.0,
            };
            let mut batch = Batch::default();
            loam_ridges(
                &mut batch,
                Vec3::ZERO,
                color,
                pattern,
                [-0.30, 0.5],
                Lod::Near,
            );
            assert!(batch.positions.is_empty());
            pattern.crop = 1;
            loam_ridges(
                &mut batch,
                Vec3::ZERO,
                color,
                pattern,
                [-0.30, 0.5],
                Lod::Near,
            );
            assert_eq!(batch.positions.len(), 32);
            assert!(batch.normals.iter().all(|normal| normal[1] > 0.0));
            for [x, y, z] in batch.positions {
                let (along, lateral) = if across_x { (x, z) } else { (z, x) };
                assert!(lateral.abs() < 0.5 && (0.0..0.07).contains(&y));
                if along < 0.0 {
                    assert!(y < 0.02);
                }
            }
        }
    }

    #[test]
    fn loam_ground_tint_is_continuous_at_signed_chunk_edges() {
        let base = [0.22, 0.18, 0.12, 1.0];
        for edge in [-49, -1, 23, 47] {
            assert_eq!(
                loam_tint(76423, Point::new(edge, -25), [1, 1], base),
                loam_tint(76423, Point::new(edge + 1, -24), [-1, -1], base),
            );
        }
        assert_ne!(
            loam_tint(76423, Point::new(-1, -25), [1, 1], base),
            loam_tint(76423, Point::new(44, -9), [1, 1], base),
        );
    }

    #[test]
    fn non_grid_shell_pieces_emit_only_on_near_lod_and_zero_on_mid_far() {
        let region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
        let candidate_chunks: Vec<(ChunkCoord, Point)> = {
            let mut seen = std::collections::HashSet::new();
            region
                .non_grid_towns()
                .iter()
                .flat_map(|town| town.buildings.iter())
                .filter(|b| b.use_kind != worldgen::regional::ParcelUse::PocketPark)
                .filter_map(|b| {
                    let cc = b.owner_chunk();
                    seen.insert(cc).then_some((cc, b.approach_world))
                })
                .take(16)
                .collect()
        };
        let &(_, first_stand) = candidate_chunks
            .first()
            .expect("v400 town must have non-grid buildings");
        let world = Sandbox::from_region_at(region, first_stand).expect("sandbox at town approach");
        let cfg = ChunkBuildConfig {
            kit: Kit::default(),
            live: false,
            uses_native_canopy: false,
            dressing_index: Arc::new(dressing::Index::default()),
        };

        let mut verified_near_chunk = None;
        for &(coord, _) in &candidate_chunks {
            let near = build_chunk_cpu(&world, coord, Lod::Near, &cfg, None);
            let mid = build_chunk_cpu(&world, coord, Lod::Mid, &cfg, None);
            let far = build_chunk_cpu(&world, coord, Lod::Far, &cfg, None);

            let near_shells: Vec<u64> = near
                .pieces
                .iter()
                .filter_map(|p| match p {
                    BuiltPiece::NonGridShell { building_id, .. } => Some(*building_id),
                    _ => None,
                })
                .collect();
            let mid_shells = mid
                .pieces
                .iter()
                .filter(|p| matches!(p, BuiltPiece::NonGridShell { .. }))
                .count();
            let far_shells = far
                .pieces
                .iter()
                .filter(|p| matches!(p, BuiltPiece::NonGridShell { .. }))
                .count();

            assert_eq!(
                mid_shells, 0,
                "Lod::Mid must stay 100% merged in foundation"
            );
            assert_eq!(
                far_shells, 0,
                "Lod::Far must stay 100% merged in foundation"
            );
            if !near_shells.is_empty() && verified_near_chunk.is_none() {
                verified_near_chunk = Some((near, near_shells));
            }
        }
        let (built_near, near_ids) =
            verified_near_chunk.expect("at least one v400 chunk must emit NonGridShell on Near");

        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>();
        let built_slot = std::sync::Mutex::new(Some(built_near));
        app.add_systems(
            Startup,
            move |mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>| {
                let assets = ViewAssets {
                    prints: default(),
                    dressing_index: default(),
                    street_vehicles: Default::default(),
                    emergency: Default::default(),
                    tract_trade: Default::default(),
                    highstreet: Default::default(),
                    works_loading: Default::default(),
                    market_receiving: market_receiving::Models::test_assets(),
                    preserves: Default::default(),
                    gallery_exteriors: Default::default(),
                    panes: Default::default(),
                    hotel_diffuser: Handle::default(),
                    lamp_bulb: Handle::default(),
                    sku_atlas_material: Handle::default(),
                    xpbd_awning_materials: Default::default(),
                    kit: Kit::default(),
                    material: Handle::default(),
                    live: None,
                    models: Vec::new(),
                };
                if let Ok(mut guard) = built_slot.lock()
                    && let Some(built) = guard.take()
                {
                    let _ = commit_built_chunk(&mut commands, &mut meshes, &assets, &world, built);
                }
            },
        );
        app.update();
        let spawned_ids: Vec<u64> = app
            .world_mut()
            .query::<&super::NonGridShellPiece>()
            .iter(app.world())
            .map(|p| p.0)
            .collect();
        assert_eq!(spawned_ids.len(), near_ids.len());
        for id in near_ids {
            assert!(spawned_ids.contains(&id));
        }
    }

    #[test]
    fn non_grid_road_chunk_clipping_keeps_vertices_in_bounds_and_upward_winding() {
        let region =
            RegionalWorld::load_or_build_cached(99173, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
                .unwrap();
        let start = region.non_grid_start_point().chunk();
        let mut geometry = ChunkGeometry::default();
        for x in -1..=1 {
            for z in -1..=1 {
                let surface =
                    region.street_surface(ChunkCoord::new(start.x + x, start.y + z), None);
                paving::draw(&mut geometry, &surface, Lod::Near);
            }
        }
        let batch = geometry.decor;
        assert!(batch.positions.len() >= 3);
        assert!(batch.indices.len().is_multiple_of(3));
        let lo = -0.5_f32 - 1e-4;
        let hi = CHUNK_SIZE as f32 - 0.5 + 1e-4;
        for &[x, y, z] in &batch.positions {
            assert!((lo..=hi).contains(&x), "x={x} escaped chunk clip bounds");
            assert!((lo..=hi).contains(&z), "z={z} escaped chunk clip bounds");
            assert!((-0.005..=0.11).contains(&y));
        }
        for tri in batch.indices.chunks_exact(3) {
            let a = Vec3::from_array(batch.positions[tri[0] as usize]);
            let b = Vec3::from_array(batch.positions[tri[1] as usize]);
            let c = Vec3::from_array(batch.positions[tri[2] as usize]);
            let cross = (b - a).cross(c - a);
            if batch.normals[tri[0] as usize][1].abs() < 1e-5 {
                // The raised outside edge has vertical faces.
                assert!(cross.y.abs() < 1e-5);
                continue;
            }
            assert!(
                cross.y > 0.,
                "clipped pavement must face up, got {cross:?} at {a:?} {b:?} {c:?}"
            );
        }
    }

    #[test]
    fn rail_strip_subdivides_long_spans_for_terrain_conformance() {
        let mut batch = Batch::default();
        emit_rail_strip(
            &mut batch,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            1.0,
            0.0,
            12.0,
            0.0,
            1.0,
            0.0,
            0.1,
            color([0.42, 0.40, 0.37], 1.0),
            Surface::Concrete,
        );
        let verts = &batch.positions;
        // 12 m / 2 m = 6 subdivided prisms (> 1 unsubdivided prism of 20 verts).
        assert!(
            verts.len() >= 100,
            "12 m rail strip must subdivide into >=6 terrain-conforming strips, got {} verts",
            verts.len()
        );
        assert!(
            verts.iter().any(|p| (p[0] - 6.0).abs() < 0.05),
            "subdivided rail strip must place intermediate vertices along span"
        );
    }

    #[test]
    fn streetlight_emits_translucent_lantern_glass_and_warm_emissive_bulb() {
        let mut batch = Batch::default();
        let mut bulbs = Batch::default();
        let mut anchors = Vec::new();
        let kit = Kit::default();
        streetlight(
            &mut batch,
            &mut bulbs,
            &mut anchors,
            Vec3::ZERO,
            Quat::IDENTITY,
            kit.style(Role::Road),
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::Glass),
            "streetlight must emit translucent Surface::Glass lantern panes"
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::Sheet),
            "streetlight must emit wrought-iron frame/hood"
        );
        assert!(
            !batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::Concrete),
            "streetlight must not use opaque gray Concrete housing cube"
        );
        assert!(bulbs.has_geometry() && anchors.len() == 1);
    }

    #[test]
    fn oak_and_brass_tavern_builds_both_iso_cutaway_and_archviz_enclosure_pieces() {
        let region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400");
        // Seed 42 Oak & Brass Tavern (`05_tavern_dining` coordinates).
        let pt = Point::new(55358, -270028);
        let world = Sandbox::from_region_at(region, pt).expect("sandbox at tavern");
        let cfg = ChunkBuildConfig {
            kit: Kit::default(),
            live: true,
            uses_native_canopy: false,
            dressing_index: Arc::new(dressing::Index::default()),
        };
        let c0 = pt.chunk();
        let mut found_cutaway = false;
        let mut found_archviz = false;
        let mut found_lights = 0usize;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let built = build_chunk_cpu(
                    &world,
                    ChunkCoord::new(c0.x + dx, c0.y + dz),
                    Lod::Near,
                    &cfg,
                    None,
                );
                for piece in &built.pieces {
                    match piece {
                        BuiltPiece::RotatedInteriorCutaway { batch } => {
                            if batch.has_any_content() {
                                found_cutaway = true;
                            }
                        }
                        BuiltPiece::RotatedInteriorArchViz {
                            batch,
                            lamp_bulbs,
                            light_positions,
                        } if batch.has_any_content() && lamp_bulbs.has_geometry() => {
                            found_archviz = true;
                            found_lights += light_positions.len();
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(
            found_cutaway,
            "Oak & Brass Tavern must preserve ISO cutaway piece"
        );
        assert!(
            found_archviz && found_lights >= 2,
            "Oak & Brass Tavern must build full ArchViz enclosure piece with warm interior lights"
        );
    }

    #[test]
    fn active_seed42_apartments_building_plan_is_never_suppressed_and_grounds_on_terrain() {
        use crate::{Options, build_ordinary_expedition};

        let opts = Options::parse_args(
            [
                "--seed",
                "42",
                "--visit",
                "apartment",
                "--camera-mode",
                "iso",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("parse v400 apartment visit options");
        let exp = build_ordinary_expedition(&opts).expect("build v400 apartment expedition");
        let world = &exp.world;
        let plan = world
            .active_building_plan()
            .expect("Seed 42 --visit apartment must have active Apartments BuildingPlan");
        assert_eq!(plan.kind, BuildingKind::Apartment);
        assert!(
            world.player_level() > 0,
            "Seed 42 --visit apartment must start on an upper storey"
        );
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        assert!(
            region.is_legacy_building_suppressed(plan.id, None),
            "Seed 42 Apartments sits inside a v400 non-grid town core and requires active protection"
        );

        let cfg = ChunkBuildConfig {
            kit: Kit::default(),
            live: true,
            uses_native_canopy: false,
            dressing_index: Arc::new(dressing::Index::default()),
        };
        let coord = plan.id.chunk();
        let expected_ty = super::terrain_y(world, plan.id, 0.0, 0.0);

        // 1. Live world with `active_building_plan()` (even if `active` arg is `None`).
        let built_live = build_chunk_cpu(world, coord, Lod::Near, &cfg, None);
        assert!(
            built_live.pieces.iter().any(|p| matches!(
                p,
                BuiltPiece::Building { building, .. } if *building == plan.id
            )),
            "active Apartments BuildingPlan must emit BuiltPiece::Building"
        );
        assert!(
            built_live.pieces.iter().any(|p| matches!(
                p,
                BuiltPiece::Floors { building, .. } if *building == plan.id
            )),
            "active Apartments BuildingPlan must emit BuiltPiece::Floors"
        );
        let built_pad = built_live.pad_heights.get(&plan.id).copied().unwrap_or(0.0);
        assert!(
            (built_pad - expected_ty).abs() < 0.05,
            "active Apartments pad_y ({built_pad:.3}) must ground onto hillside terrain ({expected_ty:.3})"
        );

        // 2. Async `scenery_snapshot()` worker (`interior: None`, active ID passed via `active`).
        let snap = world.scenery_snapshot();
        let built_snap = build_chunk_cpu(&snap, coord, Lod::Near, &cfg, Some(plan.id));
        assert!(
            built_snap.pieces.iter().any(|p| matches!(
                p,
                BuiltPiece::Building { building, .. } if *building == plan.id
            )),
            "async scenery_snapshot chunk rebuild must keep active Apartments BuildingPlan"
        );

        // 3. Unpinned world where ONLY `active = Some(plan.id)` identifies the active apartment:
        //    proves `chunk.rs` never suppresses `active_building_plan()` even without `ng_pinned`.
        let outdoor_region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
        let spawn = outdoor_region.spawn();
        let unpinned_world =
            Sandbox::from_region_at(outdoor_region, spawn).expect("unpinned outdoor sandbox");
        assert_eq!(unpinned_world.pinned_legacy_building(), None);
        let built_unpinned =
            build_chunk_cpu(&unpinned_world, coord, Lod::Near, &cfg, Some(plan.id));
        assert!(
            built_unpinned.pieces.iter().any(|p| matches!(
                p,
                BuiltPiece::Building { building, .. } if *building == plan.id
            )),
            "unpinned chunk build with active = Some(plan.id) must never suppress Apartments"
        );
        let unpinned_pad = built_unpinned
            .pad_heights
            .get(&plan.id)
            .copied()
            .unwrap_or(0.0);
        assert!(
            (unpinned_pad - expected_ty).abs() < 0.05,
            "unpinned active Apartments pad_y ({unpinned_pad:.3}) must ground onto terrain ({expected_ty:.3})"
        );
    }
}
