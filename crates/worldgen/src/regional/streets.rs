//! Immutable regional street plans shared by discovery, vehicle and pedestrian
//! movement, clearance fields and rendering. Live occupancy belongs to the
//! simulation. A plan does not depend on a camera or a currently loaded chunk.
mod cars;
mod frontage;
mod gateways;
mod ground;
pub mod paving;
mod planting;
pub use planting::{PlantBed, TownPlanting, TownTree, TreeSite};
mod tangent;
#[cfg(test)]
mod tests;
mod thresholds;
pub use cars::PlannedCar;
pub use frontage::{Entrance, FrontageBlocker, FrontagePlan, facing_dir};
pub(super) use gateways::GatewayIndex;
pub use gateways::TownGateway;
pub use ground::StreetFootprint;

use super::nav_topology::{self, CrosswalkZone2D, StreetFixture2D};
use super::{
    ParkingBay, RegionalWorld, RvSite, block_cache::SharedPlanCache, point_to_seg_dist_sq_2d,
};
use crate::OrientedBox;
use crate::{ChunkCoord, Point, Terrain, Tile};
use std::sync::{Arc, OnceLock};

/// Only the chunk containing an anchor owns the object. Clearance samples
/// also cover adjacent plans so all users see the same rights of way.
#[derive(Default, Debug, PartialEq)]
pub struct StreetPlan {
    pub frontages: Vec<Arc<FrontagePlan>>,
    pub clearance: Vec<[f64; 2]>,
    pub crossings: Vec<CrosswalkZone2D>,
    pub fixtures: Vec<StreetFixture2D>,
    pub bays: Vec<ParkingBay>,
    pub cars: Vec<PlannedCar>,
    pub rv_sites: Vec<RvSite>,
}

type PlanKey = (ChunkCoord, Option<Point>);

pub(super) struct StreetCache {
    pub(super) gateways: GatewayIndex,
    pub(super) rail_lots: SharedPlanCache<Point, bool>,
    footprints: SharedPlanCache<ChunkCoord, StreetFootprint>,
    pub(super) shells: SharedPlanCache<PlanKey, [nav_topology::shells::Shell]>,
    thresholds: SharedPlanCache<PlanKey, [OrientedBox]>,
    entrances: OnceLock<frontage::FrontageIndex>,
    plans: SharedPlanCache<PlanKey, StreetPlan>,
    plant_candidates: SharedPlanCache<PlanKey, TownPlanting>,
    planting: SharedPlanCache<PlanKey, TownPlanting>,
    surfaces: SharedPlanCache<PlanKey, paving::StreetSurface>,
    pub(super) owned_crossings: SharedPlanCache<PlanKey, [CrosswalkZone2D]>,
    exclusions: SharedPlanCache<PlanKey, [OrientedBox]>,
}

impl Default for StreetCache {
    fn default() -> Self {
        Self {
            gateways: GatewayIndex::default(),
            rail_lots: SharedPlanCache::new(4096),
            footprints: SharedPlanCache::new(768),
            shells: SharedPlanCache::new(768),
            thresholds: SharedPlanCache::new(768),
            entrances: OnceLock::new(),
            plans: SharedPlanCache::new(512),
            planting: SharedPlanCache::new(512),
            plant_candidates: SharedPlanCache::new(512),
            surfaces: SharedPlanCache::new(256),
            owned_crossings: SharedPlanCache::new(768),
            exclusions: SharedPlanCache::new(512),
        }
    }
}

impl RegionalWorld {
    /// Ground that belongs to active buildings, porches and cellar stairs.
    pub fn street_exclusions(
        &self,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> Arc<[OrientedBox]> {
        self.street_cache
            .exclusions
            .get_or_init((coord, pinned), || {
                nav_topology::non_grid_road_exclusion_obbs_in_chunk(self, coord, pinned).into()
            })
    }

    /// Project a raw regional tile into the active town layer. The pinned
    /// building is present during play, including on neighboring chunks.
    /// Suppressed legacy floors expose the same open ground to all callers.
    pub fn project_ground(
        &self,
        point: Point,
        raw: Tile,
        pinned: Option<Point>,
    ) -> (Tile, Option<Point>) {
        self.project_ground_from(point, Some(raw), pinned)
    }

    /// Resolve a distant cell without fitting walks that the active town
    /// removes. The same overlay handles a streamed tile and a single query.
    pub fn projected_ground_at(&self, point: Point, pinned: Option<Point>) -> Tile {
        self.project_ground_from(point, None, pinned).0
    }

    fn project_ground_from(
        &self,
        point: Point,
        streamed: Option<Tile>,
        pinned: Option<Point>,
    ) -> (Tile, Option<Point>) {
        // An open venue is intentionally ownerless. Its paving still
        // belongs to the active plan and survives removal of old roads.
        if let Some(ground) = self.venue_ground(point) {
            return (streamed.unwrap_or_else(|| self.tile(point)), ground.owner());
        }
        let id = self.unreserved_building_id(point);
        let suppressed = id.is_some_and(|id| self.is_legacy_building_suppressed(id, pinned));
        let replaces_paving = || {
            id.is_none()
                && self.features().non_grid_towns
                && self
                    .street_footprint(point.chunk())
                    .covers(point, Terrain::Pavement)
        };
        let raw = streamed.unwrap_or_else(|| {
            if suppressed || replaces_paving() {
                self.resolve_unfitted_corner_tile(
                    point,
                    &mut super::TileScratch::for_point(),
                    super::DistrictPaving::Replaced,
                )
            } else {
                self.tile(point)
            }
        });
        // The active surface is shared by frontage fitting, streaming
        // and travel. Terrain and habitat keep the original ground below.
        if (suppressed || (id.is_none() && raw.terrain != Terrain::Floor))
            && self.fitted_deck_at(point).is_some()
        {
            return (
                Tile {
                    terrain: Terrain::Bridge,
                    feature: raw.feature.filter(|f| *f == crate::Feature::Relay),
                    elevation: raw.elevation,
                },
                None,
            );
        }
        if (suppressed || id.is_none())
            && self.features().non_grid_towns
            && !matches!(
                raw.feature,
                Some(crate::Feature::Relay | crate::Feature::Supply)
            )
            && let Some(tile) = self.rail_ground_tile(point, u16::from(raw.elevation))
        {
            return (tile, None);
        }
        if suppressed
            || (matches!(raw.terrain, Terrain::Road | Terrain::Pavement) && replaces_paving())
        {
            return (
                Tile {
                    terrain: Terrain::Grass,
                    feature: None,
                    elevation: raw.elevation,
                },
                None,
            );
        }
        (raw, id)
    }

    pub fn street_plan(&self, coord: ChunkCoord, pinned: Option<Point>) -> Arc<StreetPlan> {
        // Dependencies only point downwards from streets to entrance paths,
        // road exclusions, structural shells, then raw building plans.
        self.street_cache.plans.get_or_init((coord, pinned), || {
            Arc::new(StreetPlan::build(self, coord, pinned))
        })
    }

    /// Tracks admit legal road crossings. Other non-road reservations,
    /// platform edges and airside pavement never host ground traffic.
    pub fn is_restricted_vehicle_zone(&self, point: Point) -> bool {
        let region = self;
        if region.street_reserved_by_megaproject(f64::from(point.x), f64::from(point.y)) {
            return true;
        }
        if region
            .airports()
            .iter()
            .any(|site| site.terminal_bounds().contains(point))
        {
            return true;
        }
        if matches!(
            region.airport_at(point),
            Some((
                _,
                super::AirportSurface::Terminal(_)
                    | super::AirportSurface::Runway
                    | super::AirportSurface::Apron
                    | super::AirportSurface::Taxiway
            ))
        ) {
            return true;
        }
        // Reject all surface rail station concourses, glass canopies, and raised platforms
        // (+1 m wall/fascia clearance) so vehicles never clip station walls or merge into trains.
        if region.surface_rail_stations().iter().any(|st| {
            st.contains(point, 1) || (region.features().non_grid_towns && st.on_stairs(point))
        }) {
            return true;
        }
        if let Some(role) = region.surface_rail_role_at(point) {
            if role == super::RailTileKind::Platform {
                return true;
            }
            if self.features().non_grid_towns {
                return !self.road_beneath_rail(point);
            }
            let on_true_road = region.atlas().sample(point).is_some_and(|s| {
                if region.stitched.is_some() {
                    region.regional_road(point, s)
                } else {
                    s.road.is_some()
                }
            }) || region.is_citadel_graded_surface(point);
            if !on_true_road {
                return true;
            }
        }
        false
    }

    pub fn is_citadel_graded_surface(&self, point: Point) -> bool {
        let Some(citadel) = self.citadel() else {
            return false;
        };
        for anchor in [
            citadel.motor_court_center,
            citadel.approach_bridge_start,
            citadel.courtyard_center,
        ] {
            if point.x.abs_diff(anchor.x) <= 14 && point.y.abs_diff(anchor.y) <= 14 {
                return true;
            }
        }
        self.citadel_approach_road()
            .iter()
            .any(|&rp| point.x.abs_diff(rp.x) <= 5 && point.y.abs_diff(rp.y) <= 5)
    }
}

impl StreetPlan {
    fn build(region: &RegionalWorld, coord: ChunkCoord, pinned: Option<Point>) -> Self {
        let mut plan = Self::default();
        let entrances = region
            .street_cache
            .entrances
            .get_or_init(|| frontage::FrontageIndex::build(region));
        entrances.append(region, coord, pinned, &mut plan);
        let ng = region.features().non_grid_towns;
        if ng {
            // Include crossings on the other side of an owner edge. The
            // longest car envelope can extend 3 m beyond its rounded tile.
            plan.crossings = nav_topology::crosswalks_with_margin(region, coord, pinned, 4.);
            plan.fixtures = nav_topology::non_grid_street_fixtures_in_chunk(region, coord);
            if !plan.fixtures.is_empty() {
                let mask = region.street_exclusions(coord, pinned);
                let clear = |[x, z]: [f64; 2], pad: f64| {
                    !nav_topology::point_in_non_grid_road_exclusion(&mask, x, z, pad)
                };
                plan.fixtures.retain(|fixture| {
                    let [x, z] = fixture.center;
                    clear(fixture.center, fixture.radius_m + 0.45)
                        && !region.rail_space_reserved(
                            fixture.center,
                            if fixture.kind == nav_topology::StreetFixtureKind2D::TreePit {
                                3.7
                            } else {
                                fixture.radius_m + 0.55
                            },
                        )
                        && !plan
                            .clearance
                            .iter()
                            .any(|p| (p[0] - x).hypot(p[1] - z) < 4.5)
                        && !plan
                            .crossings
                            .iter()
                            .any(|cw| cw.contains(x, z, fixture.radius_m + 0.35))
                });
            }
        }
        let clear = |x: f64, z: f64| {
            !plan
                .clearance
                .iter()
                .any(|p| (p[0] - x).hypot(p[1] - z) < 6.0)
        };
        let mut used = rustc_hash::FxHashSet::default();
        if ng {
            for slot in super::nav_topology::non_grid_curb_car_slots_in_chunk(region, coord) {
                let [wx, wz] = slot.center;
                if !clear(wx, wz)
                    || region.is_restricted_vehicle_zone(slot.cell)
                    || region.rail_space_reserved(slot.center, 2.8)
                    || region.obstructs_entrance(slot.obb(), pinned)
                    || plan
                        .crossings
                        .iter()
                        .any(|cw| cw.overlaps_vehicle(slot.obb(), 0.55))
                {
                    continue;
                }
                let hits_building = [-2., 0., 2.].into_iter().any(|d| {
                    let p = Point::new(
                        (wx + slot.forward[0] * d).round() as i32,
                        (wz + slot.forward[1] * d).round() as i32,
                    );
                    region
                        .building_id_at(p)
                        .is_some_and(|id| !region.is_legacy_building_suppressed(id, pinned))
                });
                if !hits_building && used.insert(slot.cell) {
                    plan.cars.push(slot.into());
                }
            }
        }
        if !ng || !region.chunk_inside_non_grid_town_core(coord) {
            let mask = ng.then(|| {
                (
                    region.non_grid_road_edges_arc_in_chunk(coord),
                    region.non_grid_parcels_in_chunk(coord),
                )
            });
            let mut eligible = |p: Point| {
                p.chunk() == coord
                    && !region.is_restricted_vehicle_zone(p)
                    && !region.rail_reserves_point(p, 4.1)
                    && !mask.as_ref().is_some_and(|(roads, parcels)| {
                        tile_inside_non_grid_footprint_padded(p, roads, parcels, 0., 0.)
                    })
                    && clear(f64::from(p.x), f64::from(p.y))
                    && !plan
                        .crossings
                        .iter()
                        .any(|cw| cw.contains(f64::from(p.x), f64::from(p.y), 3.))
                    && used.insert(p)
            };
            plan.bays = region
                .parking_bays_in_chunk(coord)
                .into_iter()
                .filter(|b| {
                    eligible(b.center)
                        && !region.obstructs_entrance(
                            OrientedBox {
                                center: [f64::from(b.center.x), f64::from(b.center.y)],
                                half_extents: [2.5, 1.2],
                                angle_rad: f64::from(b.forward[1]).atan2(f64::from(b.forward[0])),
                            },
                            pinned,
                        )
                })
                .collect();
            plan.cars
                .extend(plan.bays.iter().filter_map(PlannedCar::at_bay));
            plan.rv_sites = region
                .rv_sites_in_chunk(coord)
                .into_iter()
                .filter(|b| eligible(b.center))
                .collect();
        }
        plan
    }
}

impl CrosswalkZone2D {
    /// Test the full vehicle envelope against the zebra band on both axes.
    pub fn overlaps_vehicle(self, car: OrientedBox, padding: f64) -> bool {
        let crossing = OrientedBox {
            center: self.center,
            half_extents: [self.half_depth_along_m, self.half_width_across_m],
            angle_rad: self.along_dir[1].atan2(self.along_dir[0]),
        };
        crate::obb_overlaps_sat(car, crossing, padding)
    }
}

pub fn tile_inside_non_grid_footprint_padded(
    point: Point,
    roads: &[super::NonGridRoadEdge],
    parcels: &[super::NonGridParcel],
    extra_road_m: f64,
    extra_parcel_m: f64,
) -> bool {
    let px = f64::from(point.x);
    let pz = f64::from(point.y);
    for edge in roads {
        let sidewalk_pad = if edge.tier == super::RoadTier::Alley {
            0.9
        } else {
            2.15
        };
        let r = f64::from(edge.tier.half_width_m()) + sidewalk_pad + extra_road_m;
        let r_sq = r * r;
        for seg in edge.points.windows(2) {
            if point_to_seg_dist_sq_2d(px, pz, seg[0][0], seg[0][1], seg[1][0], seg[1][1]) <= r_sq {
                return true;
            }
        }
    }
    for parcel in parcels {
        let dx = px - parcel.obb.center[0];
        let dz = pz - parcel.obb.center[1];
        let c = parcel.obb.angle_rad.cos();
        let s = parcel.obb.angle_rad.sin();
        let lx = dx * c + dz * s;
        let lz = -dx * s + dz * c;
        if lx.abs() <= parcel.obb.half_extents[0] + 0.75 + extra_parcel_m
            && lz.abs() <= parcel.obb.half_extents[1] + 0.75 + extra_parcel_m
        {
            return true;
        }
    }
    false
}
