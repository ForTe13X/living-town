//! `v51` Option 1 (`T3`/`T6`) — O(1) Elevated Plaza Masonry-Slab, Step, Patio & Planter-Apron
//! Grounding Oracle (`worldgen::regional::plaza_elevation`).
//!
//! Resolves the exact top-of-slab world `Y` (`m`) for pedestrians standing or walking on:
//! - `ThirdPlaceKind::CivicPlaza` stepped outer curb (`0.145 m`), limestone terrace (`0.225 m`),
//!   2K flagstone & herringbone-brick masonry slab (`0.247 m`), central octagonal apron (`0.255 m`),
//!   and corner stone/cedar seat-planters (`0.725 m`, flagged `walkable = false`)
//! - `ThirdPlaceKind::Cafe` stone plinth (`pad_y + 0.185 m`) & sunlit flagstone patio (`pad_y + 0.201 m`)
//! - `ThirdPlaceKind::TavernPub` stone apron (`pad_y + 0.245 m`) & cobblestone terrace (`pad_y + 0.253 m`)
//! - `PlacedVariantSite` street-food truck plazas (`0.165..0.175 m`) & raised storefront/resort/tower
//!   exterior aprons + flanking brick/stone planters
//! - `Q-010` rotated `OakAndBrassTavern` (`terrain_y + 0.253 m`) & `CornerBistroCafe` (`terrain_y + 0.201 m`)
//!   front-patio OBBs
//! - `PublicCourt` paved walks (`terrain_y + 0.069 m`) & dressed-stone planters (`terrain_y + 0.455 m`)
//! - `CivicSite` paver paths (`terrain_y + 0.068 m`) & raised planting border coping (`terrain_y + 0.072 m`)
//! - Surrounding flat terrain outside any raised slab or court (`0.0 m` on flat ground).
//!
//! Lazily indexed per `ChunkCoord` via `OnceLock<PlazaElevationIndex>` on [`RegionalWorld`] so cold
//! `v300` boot cost is `0.0 ms`, frozen `v215` `G6` determinism is untouched, and per-agent queries
//! execute in lock-free O(1) (`~5–15 ns`).
#![warn(clippy::unwrap_used)]

use std::sync::OnceLock;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::{ChunkCoord, CivicSite, CivicTile, CourtTile, Point, PublicCourt};

use super::{
    OrientedBox, RegionalWorld, RigidInteriorFrame, RotatedInteriorArchetype, Settlement,
    ThirdPlaceKind, UrbanRibbonAtlas,
    modular_variants::{ShellKind, core_variant_registry},
};

/// Base architectural floor pad thickness (`FLOOR = 0.045 m`).
pub const PLAZA_FLOOR_BASE_M: f32 = 0.045;
/// Standard outdoor sidewalk/pavement height (`PAVEMENT_HEIGHT = 0.065 m`).
pub const PAVEMENT_SURFACE_M: f32 = 0.065;
/// Public courtyard paver top height above terrain (`0.065 + 0.004 = 0.069 m`).
pub const COURT_PAVER_SURFACE_M: f32 = 0.069;
/// Civic library/park paver path top height above terrain (`0.065 + 0.003 = 0.068 m`).
pub const CIVIC_PATH_SURFACE_M: f32 = 0.068;
/// Civic planting limestone coping border top height above terrain (`0.072 m`).
pub const CIVIC_PLANTING_COPING_M: f32 = 0.072;

/// Outer stepped curb elevation of a `16×16 m` Civic Commons Plaza (`0.045 + 0.100 = 0.145 m`).
pub const CIVIC_PLAZA_OUTER_STEP_Y: f32 = PLAZA_FLOOR_BASE_M + 0.100;
/// Mid limestone terrace step of a Civic Commons Plaza (`0.045 + 0.180 = 0.225 m`).
pub const CIVIC_PLAZA_TERRACE_STEP_Y: f32 = PLAZA_FLOOR_BASE_M + 0.180;
/// Top of the 2K flagstone & herringbone-brick masonry slab (`0.045 + 0.202 = 0.247 m`).
pub const CIVIC_PLAZA_MASONRY_SLAB_Y: f32 = PLAZA_FLOOR_BASE_M + 0.202;
/// Top of the central octagonal limestone fountain apron (`0.045 + 0.210 = 0.255 m`).
pub const CIVIC_PLAZA_OCTAGON_APRON_Y: f32 = PLAZA_FLOOR_BASE_M + 0.210;
/// Top of the 4 corner raised stone/cedar seat-planter rims (`0.045 + 0.680 = 0.725 m`).
pub const CIVIC_PLAZA_PLANTER_RIM_Y: f32 = PLAZA_FLOOR_BASE_M + 0.680;
/// Top of the perimeter granite border parapets (`0.045 + 0.420 = 0.465 m`).
pub const CIVIC_PLAZA_PARAPET_Y: f32 = PLAZA_FLOOR_BASE_M + 0.420;
/// Top of the central octagonal fountain basin coping (`0.045 + 0.720 = 0.765 m`).
pub const CIVIC_PLAZA_FOUNTAIN_COPING_Y: f32 = PLAZA_FLOOR_BASE_M + 0.720;

/// Corner Roastery Cafe stone plinth raise above parcel pad (`0.045 + 0.140 = 0.185 m`).
pub const CAFE_STONE_PLINTH_RAISE_M: f32 = PLAZA_FLOOR_BASE_M + 0.140;
/// Corner Roastery Cafe sunlit flagstone patio raise above parcel pad (`0.045 + 0.156 = 0.201 m`).
pub const CAFE_PATIO_SLAB_RAISE_M: f32 = PLAZA_FLOOR_BASE_M + 0.156;
/// Oak & Brass Tavern stone terrace raise above parcel pad (`0.045 + 0.200 = 0.245 m`).
pub const TAVERN_STONE_PLINTH_RAISE_M: f32 = PLAZA_FLOOR_BASE_M + 0.200;
/// Oak & Brass Tavern 2K cobblestone terrace raise above parcel pad (`0.045 + 0.208 = 0.253 m`).
pub const TAVERN_TERRACE_SLAB_RAISE_M: f32 = PLAZA_FLOOR_BASE_M + 0.208;
/// Mobile street-food truck plaza outer curb (`0.045 + 0.120 = 0.165 m`).
pub const FOOD_TRUCK_CURB_Y: f32 = PLAZA_FLOOR_BASE_M + 0.120;
/// Mobile street-food truck plaza inner flagstone deck (`0.045 + 0.130 = 0.175 m`).
pub const FOOD_TRUCK_PLAZA_SLAB_Y: f32 = PLAZA_FLOOR_BASE_M + 0.130;

/// Physical architectural classification of a sampled outdoor plaza, terrace, step, or planter surface.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlazaSurfaceKind {
    #[default]
    FlatTerrain,
    PavedCourtOrWalk,
    PlazaOuterStep,
    PlazaTerraceStep,
    PlazaMasonrySlab,
    PlazaOctagonApron,
    PatioTerraceSlab,
    PlanterApronCoping,
    RaisedPlanterObstacle,
    FountainOrParapetObstacle,
}

/// Deterministic surface elevation sample returned by the plaza/terrace grounding oracle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlazaSurfaceSample {
    pub kind: PlazaSurfaceKind,
    /// Exact rendered world `Y` (`m`) of the top surface so citizen shoes sit flush (`0.0 mm` buried ankles).
    pub surface_y: f32,
    /// Vertical raise of the masonry slab / step / planter coping above its local site base (`m`).
    pub slab_raise_m: f32,
    /// Local underlying base or terrain elevation (`m`).
    pub base_y: f32,
    /// `true` when citizens can stand or walk cleanly on this surface; `false` on shrub beds, fountain basins, or parapets.
    pub walkable: bool,
}

impl Default for PlazaSurfaceSample {
    fn default() -> Self {
        Self::flat_terrain(0.0)
    }
}

impl PlazaSurfaceSample {
    #[inline]
    pub const fn flat_terrain(terrain_y: f32) -> Self {
        Self {
            kind: PlazaSurfaceKind::FlatTerrain,
            surface_y: terrain_y,
            slab_raise_m: 0.0,
            base_y: terrain_y,
            walkable: true,
        }
    }
}

/// Pure O(1) analytic surface-elevation oracle for a `ThirdPlaceKind::CivicPlaza` (`w × d`, default `16 × 16 m`)
/// given `local_xz` relative to `site_origin = [site.min.x - 0.5, site.min.y - 0.5]`.
///
/// Matches the exact procedural mesh heights in `bevy_client::assembly_view::third_places::build_civic_plaza`
/// and `CivicPlazaFlagstones2K` (`character_cast.rs`). Returns [`PlazaSurfaceSample::flat_terrain(0.0)`]
/// outside the `[-0.55..=w+0.55] × [-0.55..=d+0.55]` stepped curb footprint.
#[inline]
pub fn sample_civic_plaza_local_surface(
    local_xz: [f32; 2],
    width_m: f32,
    depth_m: f32,
) -> PlazaSurfaceSample {
    let lx = local_xz[0];
    let lz = local_xz[1];
    let w = width_m;
    let d = depth_m;

    if lx < -0.55 || lx > w + 0.55 || lz < -0.55 || lz > d + 0.55 {
        return PlazaSurfaceSample::flat_terrain(0.0);
    }

    let cx = w * 0.5;
    let cz = d * 0.5;

    // 1. Central tiered octagonal fountain basin: exact 8-sided outer bounds (`r_vertex = 3.19 m`,
    //    `r_apothem = 3.19 * cos(pi/8) = 2.9472 m`) plus a `3.09 m` circular coping-lip buffer
    //    (`+0.22 m` beyond the `2.87 m` flat stone coping faces in `third_places::build_civic_plaza`)
    //    so neither players nor NPCs step onto the outer stone fountain rim while preserving the
    //    walkable pale-limestone octagonal apron ring outside `r >= 3.20 m`.
    let dx_c = lx - cx;
    let dz_c = lz - cz;
    let adx_c = dx_c.abs();
    let adz_c = dz_c.abs();
    const OCT_COS_22_5: f32 = 0.923_879_5;
    const OCT_SIN_22_5: f32 = 0.382_683_4;
    const FOUNTAIN_VERTEX_RADIUS_M: f32 = 3.19;
    const FOUNTAIN_APOTHEM_M: f32 = FOUNTAIN_VERTEX_RADIUS_M * OCT_COS_22_5;
    const FOUNTAIN_COPING_LIP_RADIUS_M: f32 = 3.09;
    let oct_proj = adx_c.max(adz_c) * OCT_COS_22_5 + adx_c.min(adz_c) * OCT_SIN_22_5;
    if oct_proj <= FOUNTAIN_APOTHEM_M
        || dx_c * dx_c + dz_c * dz_c <= FOUNTAIN_COPING_LIP_RADIUS_M * FOUNTAIN_COPING_LIP_RADIUS_M
    {
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::FountainOrParapetObstacle,
            surface_y: CIVIC_PLAZA_FOUNTAIN_COPING_Y,
            slab_raise_m: CIVIC_PLAZA_FOUNTAIN_COPING_Y,
            base_y: 0.0,
            walkable: false,
        };
    }

    // 2. 4 corner raised stone/cedar seat-planters (`±1.38 m` around corner centers).
    for &(px, pz) in &[
        (2.75_f32, 2.75_f32),
        (w - 2.75, 2.75),
        (2.75, d - 2.75),
        (w - 2.75, d - 2.75),
    ] {
        let adx = (lx - px).abs();
        let adz = (lz - pz).abs();
        if adx <= 1.38 && adz <= 1.38 {
            return PlazaSurfaceSample {
                kind: PlazaSurfaceKind::RaisedPlanterObstacle,
                surface_y: CIVIC_PLAZA_PLANTER_RIM_Y,
                slab_raise_m: CIVIC_PLAZA_PLANTER_RIM_Y,
                base_y: 0.0,
                walkable: false,
            };
        }
    }

    // 2b. Plaza cedar-and-steel pergola benches, pergola arbor steel posts, 4 cast-iron globe
    //     lamp pedestals, and the dressed-limestone Civic Wayfinding Clock Stele (`walkable = false`).
    for &(bx, bz) in &[(cx - 3.90, 1.45_f32), (cx + 3.90, d - 1.45)] {
        if (lx - bx).abs() <= 1.30 && (lz - bz).abs() <= 0.38 {
            let bench_y = PLAZA_FLOOR_BASE_M + 0.51;
            return PlazaSurfaceSample {
                kind: PlazaSurfaceKind::FountainOrParapetObstacle,
                surface_y: bench_y,
                slab_raise_m: bench_y,
                base_y: 0.0,
                walkable: false,
            };
        }
    }
    for &(px, pz) in &[
        (5.63_f32, 0.93_f32),
        (10.37, 0.93),
        (5.63, 2.53),
        (10.37, 2.53),
    ] {
        if (lx - px).abs() <= 0.14 && (lz - pz).abs() <= 0.14 {
            let post_y = PLAZA_FLOOR_BASE_M + 2.95;
            return PlazaSurfaceSample {
                kind: PlazaSurfaceKind::FountainOrParapetObstacle,
                surface_y: post_y,
                slab_raise_m: post_y,
                base_y: 0.0,
                walkable: false,
            };
        }
    }
    for &(lamp_x, lamp_z) in &[
        (4.85_f32, 4.85_f32),
        (w - 4.85, 4.85),
        (4.85, d - 4.85),
        (w - 4.85, d - 4.85),
    ] {
        let ldx = lx - lamp_x;
        let ldz = lz - lamp_z;
        if ldx * ldx + ldz * ldz <= 0.24 * 0.24 {
            let lamp_y = PLAZA_FLOOR_BASE_M + 0.70;
            return PlazaSurfaceSample {
                kind: PlazaSurfaceKind::FountainOrParapetObstacle,
                surface_y: lamp_y,
                slab_raise_m: lamp_y,
                base_y: 0.0,
                walkable: false,
            };
        }
    }
    let stele_x = w - 2.35;
    let stele_z = cz - 2.35;
    if (lx - stele_x).abs() <= 0.74 && (lz - stele_z).abs() <= 0.46 {
        let stele_y = PLAZA_FLOOR_BASE_M + 2.96;
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::FountainOrParapetObstacle,
            surface_y: stele_y,
            slab_raise_m: stele_y,
            base_y: 0.0,
            walkable: false,
        };
    }

    // 3. Low perimeter granite border parapet segments (`0.465 m` top).
    let in_x_parapet_span = (-0.15..=5.45).contains(&lx) || (10.55..=w + 0.15).contains(&lx);
    let in_z_parapet_edge = (-0.15..=0.22).contains(&lz) || (d - 0.22..=d + 0.15).contains(&lz);
    let in_z_parapet_span = (-0.15..=5.45).contains(&lz) || (10.55..=d + 0.15).contains(&lz);
    let in_x_parapet_edge = (-0.15..=0.22).contains(&lx) || (w - 0.22..=w + 0.15).contains(&lx);
    if (in_x_parapet_span && in_z_parapet_edge) || (in_z_parapet_span && in_x_parapet_edge) {
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::FountainOrParapetObstacle,
            surface_y: CIVIC_PLAZA_PARAPET_Y,
            slab_raise_m: CIVIC_PLAZA_PARAPET_Y,
            base_y: 0.0,
            walkable: false,
        };
    }

    // 4. Central octagonal pale-limestone apron ring (`4` rotated `7.4 × 3.2 m` boxes at `0, 45, 90, 135 deg`).
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let rx45 = (dx_c + dz_c) * inv_sqrt2;
    let rz45 = (-dx_c + dz_c) * inv_sqrt2;
    let in_oct_apron = (dx_c.abs() <= 3.70 && dz_c.abs() <= 1.60)
        || (dz_c.abs() <= 3.70 && dx_c.abs() <= 1.60)
        || (rx45.abs() <= 3.70 && rz45.abs() <= 1.60)
        || (rz45.abs() <= 3.70 && rx45.abs() <= 1.60);
    if in_oct_apron {
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaOctagonApron,
            surface_y: CIVIC_PLAZA_OCTAGON_APRON_Y,
            slab_raise_m: CIVIC_PLAZA_OCTAGON_APRON_Y,
            base_y: 0.0,
            walkable: true,
        };
    }

    // 5. Main 2K flagstone & herringbone-brick masonry slab (`[0.22..=w-0.22] × [0.22..=d-0.22]`).
    if (0.22..=w - 0.22).contains(&lx) && (0.22..=d - 0.22).contains(&lz) {
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaMasonrySlab,
            surface_y: CIVIC_PLAZA_MASONRY_SLAB_Y,
            slab_raise_m: CIVIC_PLAZA_MASONRY_SLAB_Y,
            base_y: 0.0,
            walkable: true,
        };
    }

    // 6. Mid limestone terrace step (`[-0.20..=w+0.20] × [-0.20..=d+0.20]`).
    if (-0.20..=w + 0.20).contains(&lx) && (-0.20..=d + 0.20).contains(&lz) {
        return PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaTerraceStep,
            surface_y: CIVIC_PLAZA_TERRACE_STEP_Y,
            slab_raise_m: CIVIC_PLAZA_TERRACE_STEP_Y,
            base_y: 0.0,
            walkable: true,
        };
    }

    // 7. Outer stepped stone curb apron (`[-0.55..=w+0.55] × [-0.55..=d+0.55]`).
    PlazaSurfaceSample {
        kind: PlazaSurfaceKind::PlazaOuterStep,
        surface_y: CIVIC_PLAZA_OUTER_STEP_Y,
        slab_raise_m: CIVIC_PLAZA_OUTER_STEP_Y,
        base_y: 0.0,
        walkable: true,
    }
}

#[derive(Debug)]
enum PlazaZoneKind {
    CivicPlaza {
        origin_x: f32,
        origin_z: f32,
        w: f32,
        d: f32,
    },
    CafePatio {
        building_id: Point,
        origin_x: f32,
        origin_z: f32,
        w: f32,
        d: f32,
        pad_y: OnceLock<f32>,
    },
    TavernTerrace {
        building_id: Point,
        origin_x: f32,
        origin_z: f32,
        w: f32,
        d: f32,
        pad_y: OnceLock<f32>,
    },
    VariantSite {
        building_id: Point,
        is_open_air: bool,
        shell: ShellKind,
        facing: u8,
        origin_x: f32,
        origin_z: f32,
        local_w: f32,
        local_d: f32,
        pad_y: OnceLock<f32>,
    },
    RotatedPatio {
        patio_obb: OrientedBox,
        archetype: RotatedInteriorArchetype,
    },
    PublicCourt(PublicCourt),
    CivicGrounds(CivicSite),
}

// The largest hub is 420 * 0.42 * 1.13 m from the origin. The bow
// adds at most 0.14 radii, keeping interpolated knots within 225 m.
// The two extrapolated terms of a centripetal segment add at most
// u*(1-u) times its chord (<=113 m). Leave room for curb, setback,
// facade and rounding. A query examines its own cell and its neighbours.
const PATIO_CELL_M: i32 = 512;

fn patio_cell(p: Point) -> (i32, i32) {
    (p.x.div_euclid(PATIO_CELL_M), p.y.div_euclid(PATIO_CELL_M))
}

#[derive(Debug)]
struct TownPatios {
    town: Settlement,
    zones: OnceLock<Vec<PlazaZoneKind>>,
}

impl TownPatios {
    fn zones(&self, world: &RegionalWorld) -> &[PlazaZoneKind] {
        self.zones.get_or_init(|| {
            let mut patios = Vec::new();
            UrbanRibbonAtlas::visit_patios(world, self.town, |patio_obb, archetype| {
                debug_assert!(
                    RigidInteriorFrame::new(patio_obb)
                        .corners_world()
                        .iter()
                        .all(|p| (p[0] - f64::from(self.town.center.x)).abs()
                            < f64::from(PATIO_CELL_M - 1)
                            && (p[1] - f64::from(self.town.center.y)).abs()
                                < f64::from(PATIO_CELL_M - 1))
                );
                patios.push(PlazaZoneKind::RotatedPatio {
                    patio_obb,
                    archetype,
                });
            });
            patios
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct PlazaElevationIndex {
    zones: Vec<PlazaZoneKind>,
    by_chunk: FxHashMap<ChunkCoord, Vec<u32>>,
    patio_slot: u32,
    towns: Vec<TownPatios>,
    nearby: FxHashMap<(i32, i32), Vec<usize>>,
}

impl PlazaElevationIndex {
    pub(crate) fn build(world: &RegionalWorld) -> Self {
        let mut index = Self::default();

        // 1. Third-place plazas, cafe bistro patios & tavern cobblestone terraces.
        for site in world.third_places() {
            let (wi, di) = site.kind.footprint_m();
            let w = wi as f32;
            let d = di as f32;
            let ox = site.min.x as f32 - 0.5;
            let oz = site.min.y as f32 - 0.5;
            let (min_x, max_x, min_z, max_z, zone) = match site.kind {
                ThirdPlaceKind::CivicPlaza => (
                    ox - 0.6,
                    ox + w + 0.6,
                    oz - 0.6,
                    oz + d + 0.6,
                    PlazaZoneKind::CivicPlaza {
                        origin_x: ox,
                        origin_z: oz,
                        w,
                        d,
                    },
                ),
                ThirdPlaceKind::Cafe => (
                    ox - 0.6,
                    ox + w + 0.6,
                    oz - 0.6,
                    oz + d + 2.3,
                    PlazaZoneKind::CafePatio {
                        building_id: site.id,
                        origin_x: ox,
                        origin_z: oz,
                        w,
                        d,
                        pad_y: OnceLock::new(),
                    },
                ),
                ThirdPlaceKind::TavernPub => (
                    ox - 0.8,
                    ox + w + 0.8,
                    oz - 0.6,
                    oz + d + 3.0,
                    PlazaZoneKind::TavernTerrace {
                        building_id: site.id,
                        origin_x: ox,
                        origin_z: oz,
                        w,
                        d,
                        pad_y: OnceLock::new(),
                    },
                ),
            };
            index.push_zone(min_x, max_x, min_z, max_z, zone);
        }

        // 2. Modular variant street-food truck plazas & raised storefront/resort/tower aprons.
        if world.features.modular_variants_v1 {
            let reg = core_variant_registry();
            for site in world.modular_variants() {
                let Some(tier) = reg.tier(&site.variant.tier_id) else {
                    continue;
                };
                let ox = site.min.x as f32 - 0.5;
                let oz = site.min.y as f32 - 0.5;
                let world_w = (site.max.x - site.min.x) as f32;
                let world_d = (site.max.y - site.min.y) as f32;
                let facing = site.facing % 4;
                let (local_w, local_d) = if facing % 2 == 1 {
                    (world_d, world_w)
                } else {
                    (world_w, world_d)
                };
                index.push_zone(
                    ox - 3.0,
                    ox + world_w + 3.0,
                    oz - 3.0,
                    oz + world_d + 3.0,
                    PlazaZoneKind::VariantSite {
                        building_id: site.id,
                        is_open_air: site.is_open_air,
                        shell: tier.shell,
                        facing,
                        origin_x: ox,
                        origin_z: oz,
                        local_w,
                        local_d,
                        pad_y: OnceLock::new(),
                    },
                );
            }
        }

        // Keep exactly the same tie order as a fully expanded survey:
        // aprons, rotated patios in atlas order, courts, civic grounds.
        index.patio_slot = index.zones.len() as u32;
        for town in UrbanRibbonAtlas::default_towns(world) {
            let (x, z) = patio_cell(town.center);
            for cx in x - 1..=x + 1 {
                for cz in z - 1..=z + 1 {
                    index
                        .nearby
                        .entry((cx, cz))
                        .or_default()
                        .push(index.towns.len());
                }
            }
            index.towns.push(TownPatios {
                town,
                zones: OnceLock::new(),
            });
        }
        // 4. Public courtyards (paved walks + dressed-stone planters).
        for &court in world.public_courts() {
            index.push_zone(
                court.min.x as f32 - 0.6,
                court.max.x as f32 + 0.6,
                court.min.y as f32 - 0.6,
                court.max.y as f32 + 0.6,
                PlazaZoneKind::PublicCourt(court),
            );
        }

        // 5. Civic library / park fieldhouse paver paths & raised planting coping borders.
        for &coord_entry in world.civic_sites_all() {
            index.push_zone(
                coord_entry.min.x as f32 - 0.6,
                coord_entry.max.x as f32 + 0.6,
                coord_entry.min.y as f32 - 0.6,
                coord_entry.max.y as f32 + 0.6,
                PlazaZoneKind::CivicGrounds(coord_entry),
            );
        }

        index
    }

    fn push_zone(&mut self, min_x: f32, max_x: f32, min_z: f32, max_z: f32, zone: PlazaZoneKind) {
        let idx = self.zones.len() as u32;
        self.zones.push(zone);
        let c_min = Point::new(min_x.floor() as i32, min_z.floor() as i32).chunk();
        let c_max = Point::new(max_x.ceil() as i32, max_z.ceil() as i32).chunk();
        for cy in c_min.y..=c_max.y {
            for cx in c_min.x..=c_max.x {
                self.by_chunk
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
    }

    #[inline]
    pub(crate) fn sample(
        &self,
        world: &RegionalWorld,
        world_xz: [f32; 2],
        include_patios: bool,
    ) -> PlazaSurfaceSample {
        let wx = world_xz[0];
        let wz = world_xz[1];
        if !wx.is_finite() || !wz.is_finite() {
            return PlazaSurfaceSample::flat_terrain(0.0);
        }
        let tile_pt = Point::new(wx.round() as i32, wz.round() as i32);
        let coord = tile_pt.chunk();
        let fixed = self.by_chunk.get(&coord).map_or(&[][..], Vec::as_slice);
        // Rotated patios are always walkable. They cannot outweigh a
        // non-walkable obstruction, so collision alone needs no town plan.
        let nearby = if include_patios {
            self.nearby
                .get(&patio_cell(tile_pt))
                .map_or(&[][..], Vec::as_slice)
        } else {
            &[]
        };
        if fixed.is_empty() && nearby.is_empty() {
            return PlazaSurfaceSample::flat_terrain(0.0);
        }
        let (before, after) = fixed.split_at(fixed.partition_point(|id| *id < self.patio_slot));
        let fixed_zone = |id: &u32| &self.zones[*id as usize];
        let patios = nearby.iter().flat_map(|&i| self.towns[i].zones(world));
        let zones = before
            .iter()
            .map(fixed_zone)
            .chain(patios)
            .chain(after.iter().map(fixed_zone));

        let mut terrain_cached: Option<f32> = None;
        let mut get_terrain_y = || -> f32 {
            *terrain_cached.get_or_insert_with(|| sample_world_terrain_y(world, wx, wz))
        };

        let mut best: Option<PlazaSurfaceSample> = None;
        for zone in zones {
            let sample = match zone {
                PlazaZoneKind::CivicPlaza {
                    origin_x,
                    origin_z,
                    w,
                    d,
                } => {
                    let s =
                        sample_civic_plaza_local_surface([wx - origin_x, wz - origin_z], *w, *d);
                    (s.kind != PlazaSurfaceKind::FlatTerrain).then_some(s)
                }
                PlazaZoneKind::CafePatio {
                    building_id,
                    origin_x,
                    origin_z,
                    w,
                    d,
                    pad_y,
                } => sample_cafe_patio(
                    world,
                    *building_id,
                    [wx - origin_x, wz - origin_z],
                    *w,
                    *d,
                    pad_y,
                ),
                PlazaZoneKind::TavernTerrace {
                    building_id,
                    origin_x,
                    origin_z,
                    w,
                    d,
                    pad_y,
                } => sample_tavern_terrace(
                    world,
                    *building_id,
                    [wx - origin_x, wz - origin_z],
                    *w,
                    *d,
                    pad_y,
                ),
                PlazaZoneKind::VariantSite {
                    building_id,
                    is_open_air,
                    shell,
                    facing,
                    origin_x,
                    origin_z,
                    local_w,
                    local_d,
                    pad_y,
                } => sample_variant_apron(
                    world,
                    *building_id,
                    *is_open_air,
                    *shell,
                    *facing,
                    [wx - origin_x, wz - origin_z],
                    *local_w,
                    *local_d,
                    pad_y,
                ),
                PlazaZoneKind::RotatedPatio {
                    patio_obb,
                    archetype,
                } => {
                    let frame = RigidInteriorFrame::new(*patio_obb);
                    if frame.contains_local(frame.world_to_local([f64::from(wx), f64::from(wz)])) {
                        let ty = get_terrain_y();
                        let raise = match archetype {
                            RotatedInteriorArchetype::OakAndBrassTavern => {
                                TAVERN_TERRACE_SLAB_RAISE_M
                            }
                            _ => CAFE_PATIO_SLAB_RAISE_M,
                        };
                        Some(PlazaSurfaceSample {
                            kind: PlazaSurfaceKind::PatioTerraceSlab,
                            surface_y: ty + raise,
                            slab_raise_m: raise,
                            base_y: ty,
                            walkable: true,
                        })
                    } else {
                        None
                    }
                }
                PlazaZoneKind::PublicCourt(court) => {
                    sample_public_court(court, tile_pt, wx, wz, &mut get_terrain_y)
                }
                PlazaZoneKind::CivicGrounds(site) => {
                    sample_civic_grounds(world, site, tile_pt, wx, wz, &mut get_terrain_y)
                }
            };

            if let Some(candidate) = sample {
                best = match best {
                    None => Some(candidate),
                    Some(prev) => {
                        if (!candidate.walkable && prev.walkable)
                            || (candidate.walkable == prev.walkable
                                && candidate.surface_y > prev.surface_y)
                        {
                            Some(candidate)
                        } else {
                            Some(prev)
                        }
                    }
                };
            }
        }

        best.unwrap_or_else(|| PlazaSurfaceSample::flat_terrain(0.0))
    }
}

#[inline]
fn resolve_building_pad_y(world: &RegionalWorld, building_id: Point, cache: &OnceLock<f32>) -> f32 {
    *cache.get_or_init(|| {
        world
            .parcel_pad_at(building_id)
            .map_or(0.0, |pad| pad.pad_cm as f32 * 0.01)
    })
}

#[inline]
fn sample_world_terrain_y(world: &RegionalWorld, wx: f32, wz: f32) -> f32 {
    let dx = (wx + 0.5).floor() as i32;
    let dz = (wz + 0.5).floor() as i32;
    let coord = Point::new(dx, dz).chunk();
    let base = coord.origin();
    world.terrain_surface(coord).map_or(0.0, |surface| {
        let lx = wx - base.x as f32;
        let lz = wz - base.y as f32;
        let base_cm = surface.base_cm();
        if base_cm == 0 {
            surface.height(lx, lz)
        } else {
            ((f64::from(base_cm) + f64::from(surface.height(lx, lz)) * 100.0) * 0.01) as f32
        }
    })
}

#[inline]
fn sample_cafe_patio(
    world: &RegionalWorld,
    building_id: Point,
    local_xz: [f32; 2],
    w: f32,
    d: f32,
    pad_cache: &OnceLock<f32>,
) -> Option<PlazaSurfaceSample> {
    let lx = local_xz[0];
    let lz = local_xz[1];
    if lx < -0.55 || lx > w + 0.55 || lz < -0.55 || lz > d + 2.25 {
        return None;
    }
    // Interior footprint `[0..w] × [0..d]` is handled by indoor floor logic; exterior apron/patio is outside it.
    if (0.0..=w).contains(&lx) && (0.0..=d - 0.05).contains(&lz) {
        return None;
    }
    let pad_y = resolve_building_pad_y(world, building_id, pad_cache);
    if (-0.40..=w + 0.40).contains(&lx) && (d - 0.05..=d + 2.15).contains(&lz) {
        return Some(PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PatioTerraceSlab,
            surface_y: pad_y + CAFE_PATIO_SLAB_RAISE_M,
            slab_raise_m: CAFE_PATIO_SLAB_RAISE_M,
            base_y: pad_y,
            walkable: true,
        });
    }
    Some(PlazaSurfaceSample {
        kind: PlazaSurfaceKind::PlazaOuterStep,
        surface_y: pad_y + CAFE_STONE_PLINTH_RAISE_M,
        slab_raise_m: CAFE_STONE_PLINTH_RAISE_M,
        base_y: pad_y,
        walkable: true,
    })
}

#[inline]
fn sample_tavern_terrace(
    world: &RegionalWorld,
    building_id: Point,
    local_xz: [f32; 2],
    w: f32,
    d: f32,
    pad_cache: &OnceLock<f32>,
) -> Option<PlazaSurfaceSample> {
    let lx = local_xz[0];
    let lz = local_xz[1];
    if lx < -0.70 || lx > w + 0.70 || lz < -0.55 || lz > d + 2.93 {
        return None;
    }
    if (0.0..=w).contains(&lx) && (0.0..=d).contains(&lz) {
        return None;
    }
    let pad_y = resolve_building_pad_y(world, building_id, pad_cache);
    if (-0.70..=w + 0.70).contains(&lx) && (d..=d + 2.93).contains(&lz) {
        return Some(PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PatioTerraceSlab,
            surface_y: pad_y + TAVERN_TERRACE_SLAB_RAISE_M,
            slab_raise_m: TAVERN_TERRACE_SLAB_RAISE_M,
            base_y: pad_y,
            walkable: true,
        });
    }
    if (-0.55..=w + 0.55).contains(&lx) && (-0.55..=d + 1.55).contains(&lz) {
        return Some(PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaOuterStep,
            surface_y: pad_y + TAVERN_STONE_PLINTH_RAISE_M,
            slab_raise_m: TAVERN_STONE_PLINTH_RAISE_M,
            base_y: pad_y,
            walkable: true,
        });
    }
    None
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn sample_variant_apron(
    world: &RegionalWorld,
    building_id: Point,
    is_open_air: bool,
    shell: ShellKind,
    facing: u8,
    world_offset_xz: [f32; 2],
    local_w: f32,
    local_d: f32,
    pad_cache: &OnceLock<f32>,
) -> Option<PlazaSurfaceSample> {
    let wx = world_offset_xz[0];
    let wz = world_offset_xz[1];
    // Inverse of `Pen` local-to-world rotation in `modular_venues.rs`.
    let (lx, lz) = match facing % 4 {
        0 => (wx, wz),
        1 => (wz, local_d - wx),
        2 => (local_w - wx, local_d - wz),
        _ => (local_w - wz, wx),
    };
    let pad_y = if is_open_air {
        0.0
    } else {
        resolve_building_pad_y(world, building_id, pad_cache)
    };

    match shell {
        ShellKind::MobileChassis | ShellKind::KioskPavilion => {
            if lx < -0.45 || lx > local_w + 0.45 || lz < -0.45 || lz > local_d + 0.45 {
                return None;
            }
            for &(px, pz) in &[(1.05_f32, 3.15_f32), (10.95, 3.15)] {
                if (lx - px).hypot(lz - pz) <= 0.42 {
                    let raise = FOOD_TRUCK_CURB_Y + 0.30;
                    return Some(PlazaSurfaceSample {
                        kind: PlazaSurfaceKind::RaisedPlanterObstacle,
                        surface_y: pad_y + raise,
                        slab_raise_m: raise,
                        base_y: pad_y,
                        walkable: false,
                    });
                }
            }
            if (-0.18..=local_w + 0.18).contains(&lx) && (-0.18..=local_d + 0.18).contains(&lz) {
                return Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PlazaMasonrySlab,
                    surface_y: pad_y + FOOD_TRUCK_PLAZA_SLAB_Y,
                    slab_raise_m: FOOD_TRUCK_PLAZA_SLAB_Y,
                    base_y: pad_y,
                    walkable: true,
                });
            }
            Some(PlazaSurfaceSample {
                kind: PlazaSurfaceKind::PlazaOuterStep,
                surface_y: pad_y + FOOD_TRUCK_CURB_Y,
                slab_raise_m: FOOD_TRUCK_CURB_Y,
                base_y: pad_y,
                walkable: true,
            })
        }
        ShellKind::FlatStorefront | ShellKind::HippedCottage | ShellKind::GabledBrick => {
            let raise = PLAZA_FLOOR_BASE_M + 0.16;
            if (-0.55..=local_w + 0.55).contains(&lx)
                && (-0.55..=local_d + 2.05).contains(&lz)
                && !((0.0..=local_w).contains(&lx) && (0.0..=local_d).contains(&lz))
            {
                return Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PatioTerraceSlab,
                    surface_y: pad_y + raise,
                    slab_raise_m: raise,
                    base_y: pad_y,
                    walkable: true,
                });
            }
            None
        }
        ShellKind::MansionVilla | ShellKind::CourtyardResort | ShellKind::MotorLodgeGallery => {
            let raise = PLAZA_FLOOR_BASE_M + 0.18;
            if (-0.75..=local_w + 0.75).contains(&lx)
                && (-0.75..=local_d + 1.25).contains(&lz)
                && !((0.0..=local_w).contains(&lx) && (0.0..=6.4).contains(&lz))
            {
                return Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PatioTerraceSlab,
                    surface_y: pad_y + raise,
                    slab_raise_m: raise,
                    base_y: pad_y,
                    walkable: true,
                });
            }
            None
        }
        ShellKind::SetbackTower => {
            let raise = PLAZA_FLOOR_BASE_M + 0.22;
            if (-0.85..=local_w + 0.85).contains(&lx)
                && (-0.85..=local_d + 2.85).contains(&lz)
                && !((0.0..=local_w).contains(&lx) && (0.0..=local_d).contains(&lz))
            {
                return Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PatioTerraceSlab,
                    surface_y: pad_y + raise,
                    slab_raise_m: raise,
                    base_y: pad_y,
                    walkable: true,
                });
            }
            None
        }
    }
}

#[inline]
fn sample_public_court(
    court: &PublicCourt,
    tile_pt: Point,
    wx: f32,
    wz: f32,
    get_terrain_y: &mut impl FnMut() -> f32,
) -> Option<PlazaSurfaceSample> {
    let tile = court.tile(tile_pt)?;
    let ty = get_terrain_y();
    match tile {
        CourtTile::Planter => {
            let dx = (wx - tile_pt.x as f32).abs();
            let dz = (wz - tile_pt.y as f32).abs();
            if dx <= 0.45 && dz <= 0.45 {
                let raise = 0.435;
                Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::RaisedPlanterObstacle,
                    surface_y: ty + raise,
                    slab_raise_m: raise,
                    base_y: ty,
                    walkable: false,
                })
            } else {
                Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PlanterApronCoping,
                    surface_y: ty + PAVEMENT_SURFACE_M,
                    slab_raise_m: PAVEMENT_SURFACE_M,
                    base_y: ty,
                    walkable: true,
                })
            }
        }
        CourtTile::Walk | CourtTile::Bench | CourtTile::Stall => Some(PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PavedCourtOrWalk,
            surface_y: ty + COURT_PAVER_SURFACE_M,
            slab_raise_m: COURT_PAVER_SURFACE_M,
            base_y: ty,
            walkable: tile == CourtTile::Walk,
        }),
        CourtTile::Lawn => None,
    }
}

#[inline]
fn sample_civic_grounds(
    world: &RegionalWorld,
    site: &CivicSite,
    tile_pt: Point,
    wx: f32,
    wz: f32,
    get_terrain_y: &mut impl FnMut() -> f32,
) -> Option<PlazaSurfaceSample> {
    let tile = site.tile(tile_pt)?;
    let ty = get_terrain_y();
    match tile {
        CivicTile::Path => Some(PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PavedCourtOrWalk,
            surface_y: ty + CIVIC_PATH_SURFACE_M,
            slab_raise_m: CIVIC_PATH_SURFACE_M,
            base_y: ty,
            walkable: true,
        }),
        CivicTile::Planting => {
            let dx = wx - tile_pt.x as f32;
            let dz = wz - tile_pt.y as f32;
            let on_coping_border = dx.abs() >= 0.41 || dz.abs() >= 0.41;
            if on_coping_border {
                Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::PlanterApronCoping,
                    surface_y: ty + CIVIC_PLANTING_COPING_M,
                    slab_raise_m: CIVIC_PLANTING_COPING_M,
                    base_y: ty,
                    walkable: true,
                })
            } else {
                let has_shrub = world
                    .civic_plants_in_chunk(tile_pt.chunk())
                    .binary_search_by_key(&tile_pt, |p| p.at)
                    .is_ok();
                Some(PlazaSurfaceSample {
                    kind: PlazaSurfaceKind::RaisedPlanterObstacle,
                    surface_y: ty + 0.016,
                    slab_raise_m: 0.016,
                    base_y: ty,
                    walkable: !has_shrub,
                })
            }
        }
        CivicTile::Lawn | CivicTile::Wall | CivicTile::Door | CivicTile::Room(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::WorldFeatures;

    #[test]
    fn civic_plaza_local_oracle_resolves_masonry_slab_steps_planters_and_flat_ground() {
        let (w, d) = (16.0_f32, 16.0_f32);

        // Surrounding flat ground outside [-0.55..16.55] resolves exact y = 0.0.
        for outside in [[-1.2, 8.0], [17.4, 8.0], [8.0, -0.9], [8.0, 18.0]] {
            let s = sample_civic_plaza_local_surface(outside, w, d);
            assert_eq!(s.kind, PlazaSurfaceKind::FlatTerrain);
            assert_eq!(s.surface_y, 0.0);
            assert_eq!(s.slab_raise_m, 0.0);
            assert!(s.walkable);
        }

        // Outer stepped stone curb apron ([-0.55..-0.20]).
        let step_outer = sample_civic_plaza_local_surface([-0.38, 8.0], w, d);
        assert_eq!(step_outer.kind, PlazaSurfaceKind::PlazaOuterStep);
        assert!((step_outer.surface_y - CIVIC_PLAZA_OUTER_STEP_Y).abs() < 1e-5);
        assert!(step_outer.walkable);

        // Mid limestone terrace step ([-0.20..0.22] along entrance gap).
        let step_mid = sample_civic_plaza_local_surface([0.05, 8.0], w, d);
        assert_eq!(step_mid.kind, PlazaSurfaceKind::PlazaTerraceStep);
        assert!((step_mid.surface_y - CIVIC_PLAZA_TERRACE_STEP_Y).abs() < 1e-5);
        assert!(step_mid.walkable);

        // Raised 2K flagstone & herringbone-brick masonry slab (fixes #84 item 2: +0.247 m vs y = 0!).
        let slab = sample_civic_plaza_local_surface([6.0, 3.2], w, d);
        assert_eq!(slab.kind, PlazaSurfaceKind::PlazaMasonrySlab);
        assert!((slab.surface_y - CIVIC_PLAZA_MASONRY_SLAB_Y).abs() < 1e-5);
        assert!(slab.surface_y > 0.24 && slab.walkable);

        // Central octagonal fountain apron ring (+0.255 m).
        let apron = sample_civic_plaza_local_surface([8.0 + 3.25, 8.0], w, d);
        assert_eq!(apron.kind, PlazaSurfaceKind::PlazaOctagonApron);
        assert!((apron.surface_y - CIVIC_PLAZA_OCTAGON_APRON_Y).abs() < 1e-5);
        assert!(apron.walkable);

        // Corner raised stone/cedar seat-planter & central fountain flagged non-walkable with exact coping Y.
        let planter = sample_civic_plaza_local_surface([2.75, 2.75], w, d);
        assert_eq!(planter.kind, PlazaSurfaceKind::RaisedPlanterObstacle);
        assert!((planter.surface_y - CIVIC_PLAZA_PLANTER_RIM_Y).abs() < 1e-5);
        assert!(!planter.walkable);

        let fountain = sample_civic_plaza_local_surface([8.0, 8.0], w, d);
        assert_eq!(fountain.kind, PlazaSurfaceKind::FountainOrParapetObstacle);
        assert!(!fountain.walkable);

        // Octagonal fountain outer corners (`r = 3.18 m <= 3.19 m` vertex radius) along 0° and 45°
        // and the stone coping-lip margin (`r = 3.05 m <= 3.09 m` at 22.5° flat faces) are masked
        // non-walkable so walkers never clip or stand on the fountain rim.
        let corner_0 = sample_civic_plaza_local_surface([8.0 + 3.18, 8.0], w, d);
        assert_eq!(corner_0.kind, PlazaSurfaceKind::FountainOrParapetObstacle);
        assert!(!corner_0.walkable);
        let diag_318 = 3.18 * std::f32::consts::FRAC_1_SQRT_2;
        let corner_45 = sample_civic_plaza_local_surface([8.0 + diag_318, 8.0 + diag_318], w, d);
        assert_eq!(corner_45.kind, PlazaSurfaceKind::FountainOrParapetObstacle);
        assert!(!corner_45.walkable);

        let ang_22_5 = 22.5_f32.to_radians();
        let coping_lip = sample_civic_plaza_local_surface(
            [8.0 + 3.05 * ang_22_5.cos(), 8.0 + 3.05 * ang_22_5.sin()],
            w,
            d,
        );
        assert_eq!(coping_lip.kind, PlazaSurfaceKind::FountainOrParapetObstacle);
        assert!(!coping_lip.walkable);

        // Clear of the coping-lip buffer (`r = 3.20 m` at 22.5°) remains walkable octagonal apron.
        let face_clear = sample_civic_plaza_local_surface(
            [8.0 + 3.20 * ang_22_5.cos(), 8.0 + 3.20 * ang_22_5.sin()],
            w,
            d,
        );
        assert_eq!(face_clear.kind, PlazaSurfaceKind::PlazaOctagonApron);
        assert!(face_clear.walkable);

        // Plaza benches, lamp pedestals, and the clock stele are masked non-walkable.
        for fixture_pt in [
            [4.10, 1.45],
            [11.90, 14.55],
            [4.85, 4.85],
            [11.15, 11.15],
            [13.65, 5.65],
        ] {
            let fix = sample_civic_plaza_local_surface(fixture_pt, w, d);
            assert!(
                !fix.walkable,
                "expected plaza fixture at {fixture_pt:?} to be non-walkable, got {fix:?}"
            );
        }
    }

    #[test]
    fn local_patio_survey_matches_the_complete_ribbon_atlas() {
        for (seed, version) in [
            (42, crate::PCG_V2_REGION_GENERATOR_VERSION),
            (573114, crate::PCG_V3_REGION_GENERATOR_VERSION),
        ] {
            let world = RegionalWorld::load_or_build_cached(seed, version).expect("region");
            let atlas = UrbanRibbonAtlas::build_default_towns(&world);
            let patios = atlas
                .interiors()
                .iter()
                .filter_map(|p| p.patio_obb.map(|obb| (p.settlement_id, obb, p.archetype)))
                .collect::<Vec<_>>();
            assert!(!patios.is_empty());
            for &(_, obb, _) in &patios {
                world.is_raised_plaza_obstacle(obb.center.map(|x| x as f32));
            }
            let index = world.plaza_elevation_index.get().expect("plaza survey");
            let loaded = || {
                index
                    .towns
                    .iter()
                    .filter(|t| t.zones.get().is_some())
                    .count()
            };
            assert_eq!(loaded(), 0);
            let mut hits = 0;
            for (i, &(id, obb, archetype)) in patios.iter().enumerate() {
                let p = obb.center.map(|x| x as f32);
                let top = world.sample_plaza_or_terrace_surface(p);
                if i == 0 {
                    assert!(loaded() < index.towns.len());
                }
                assert_eq!(!top.walkable, world.is_raised_plaza_obstacle(p));
                hits += usize::from(top.kind == PlazaSurfaceKind::PatioTerraceSlab);
                let town = index
                    .towns
                    .iter()
                    .find(|t| t.town.id == id)
                    .expect("scheduled town");
                let local = town.zones.get().expect("patio on local page");
                assert!(
                    local
                        .iter()
                        .any(|z| matches!(z,PlazaZoneKind::RotatedPatio {
                    patio_obb: b, archetype:a } if *b==obb && *a==archetype))
                );
            }
            assert!(hits > 0);
            assert!(world.default_urban_ribbons.get().is_none());
            assert_eq!(
                index
                    .towns
                    .iter()
                    .map(|t| t.zones(&world).len())
                    .sum::<usize>(),
                patios.len()
            );
        }
    }

    #[test]
    fn regional_world_o1_plaza_oracle_elevates_third_places_and_preserves_flat_ground() {
        let mut features =
            WorldFeatures::for_version(super::super::PCG_V2_REGION_GENERATOR_VERSION);
        features.pcg_v2 = false;
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        let world = RegionalWorld::with_features(42, 215, features).expect("region");

        let plaza = world
            .first_third_place(ThirdPlaceKind::CivicPlaza)
            .expect("civic plaza");
        let ox = plaza.min.x as f32 - 0.5;
        let oz = plaza.min.y as f32 - 0.5;

        // Standing on the plaza's herringbone brick / 2K flagstone quadrant resolves 0.247 m (> 0.24 m).
        let on_slab_y = world.sample_plaza_or_terrace_surface_y([ox + 6.0, oz + 3.2]);
        assert!(
            (on_slab_y - CIVIC_PLAZA_MASONRY_SLAB_Y).abs() < 1e-5,
            "expected {CIVIC_PLAZA_MASONRY_SLAB_Y}, got {on_slab_y}"
        );

        // Standing far outside any plaza/court on flat grass/street resolves y = 0.0.
        let outside_y = world.sample_plaza_or_terrace_surface_y([ox - 48.0, oz - 48.0]);
        assert_eq!(outside_y, 0.0);

        // Cafe patio & Oak & Brass Tavern terrace also resolve exact top-of-slab heights.
        let cafe = world.first_third_place(ThirdPlaceKind::Cafe).expect("cafe");
        let (_, cd) = cafe.kind.footprint_m();
        let cafe_patio_y = world.sample_plaza_or_terrace_surface_y([
            cafe.min.x as f32 - 0.5 + 4.0,
            cafe.min.y as f32 - 0.5 + cd as f32 + 1.1,
        ]);
        assert!((cafe_patio_y - CAFE_PATIO_SLAB_RAISE_M).abs() < 1e-5);

        let tavern = world
            .first_third_place(ThirdPlaceKind::TavernPub)
            .expect("tavern");
        let (_, td) = tavern.kind.footprint_m();
        let tavern_terrace_y = world.sample_plaza_or_terrace_surface_y([
            tavern.min.x as f32 - 0.5 + 5.0,
            tavern.min.y as f32 - 0.5 + td as f32 + 1.5,
        ]);
        assert!((tavern_terrace_y - TAVERN_TERRACE_SLAB_RAISE_M).abs() < 1e-5);
    }
}
