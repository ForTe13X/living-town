//! Deterministic seed-derived regional landmark catalog for multi-kilometer horizon rendering,
//! `[M]` Regional Atlas pinning, `[T]` horizon reticle sighting, and `HpaGraph` long-horizon routing.
//!
//! Zero hardcoded showcase coordinates (`AGENTS.md`): every landmark, title, silhouette height,
//! arrival portal, and road-connectivity flag is derived purely from the generated `RegionalWorld`.
#![warn(clippy::unwrap_used)]

use std::cmp::Reverse;

use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

use crate::{
    ChunkCoord, Point, Terrain,
    geom::distance_squared,
    region::SettlementKind,
    regional::{AirportTier, DOWNTOWN_RADIUS_METRES, MegaKind, MegaProjectState, RegionalWorld},
    sample,
};

const LANDMARK_ID_SALT: u64 = 0x4c4d_4b34_2026_0001;
const LANDMARK_NAME_SALT: u64 = 0x4c4d_4b34_2026_0002;

/// Stable 64-bit seed-derived regional landmark identifier.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct LandmarkId(pub u64);

/// Major regional landmark classification shared across horizon LOD, map UI, and routing.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    DowntownSkyline,
    AlpineCitadel,
    CableStayedCrossing,
    GrandCentralStation,
    FerryPier,
    SurfaceRailStation,
    AirTerminal,
    SettlementCenter,
}

impl LandmarkKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DowntownSkyline => "Downtown High-Rise Skyline",
            Self::AlpineCitadel => "Alpine Peak Citadel",
            Self::CableStayedCrossing => "Cable-Stayed Crossing",
            Self::GrandCentralStation => "Grand Central Station",
            Self::FerryPier => "Waterfront Ferry Pier",
            Self::SurfaceRailStation => "Surface Rail Station",
            Self::AirTerminal => "Regional Air Terminal",
            Self::SettlementCenter => "Settlement Center",
        }
    }

    /// True for multi-kilometer skyline/summit/pylon landmarks visible in Ring 3 & Ring 4 (`2.88–24 km`).
    pub const fn is_horizon_major(self) -> bool {
        matches!(
            self,
            Self::DowntownSkyline
                | Self::AlpineCitadel
                | Self::CableStayedCrossing
                | Self::GrandCentralStation
        )
    }
}

/// One seed-derived regional landmark with 3D horizon silhouette metadata and ground arrival portal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionalLandmark {
    pub id: LandmarkId,
    pub kind: LandmarkKind,
    pub title: String,
    pub anchor: Point,
    pub elevation_m: f32,
    pub silhouette_height_m: f32,
    pub arrival_portal: Point,
    pub road_connected: bool,
    pub settlement_id: Option<u32>,
}

impl RegionalLandmark {
    /// World elevation (`m`) of the landmark's highest pinnacle / spire / pylon crown.
    #[inline]
    pub fn crown_elevation_m(&self) -> f32 {
        self.elevation_m + self.silhouette_height_m
    }

    /// Exact Euclidean horizontal distance (`m`) from `from` to `self.anchor`, computed in `f64`
    /// from `i64` coordinate deltas so `±300 km` coordinates never lose precision.
    #[inline]
    pub fn horizontal_distance_m(&self, from: Point) -> f64 {
        let dx = f64::from(self.anchor.x) - f64::from(from.x);
        let dy = f64::from(self.anchor.y) - f64::from(from.y);
        dx.hypot(dy)
    }
}

/// Deterministic catalog of all major landmarks generated in a [`RegionalWorld`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RegionalLandmarkCatalog {
    landmarks: Vec<RegionalLandmark>,
}

/// Cartographic and horizon data before a visitor asks for directions.
/// A distant bearing must never require a walkable portal
/// search or grading at every settlement.
#[derive(Debug)]
pub struct LandmarkSite {
    pub id: LandmarkId,
    pub kind: LandmarkKind,
    pub title: String,
    pub anchor: Point,
    pub silhouette_height_m: f32,
    pub settlement_id: Option<u32>,
    fixed_base_m: Option<f32>,
    access: Access,
    destination: std::sync::OnceLock<RegionalLandmark>,
}

#[derive(Debug)]
enum Access {
    Fixed {
        portal: Point,
        connected: bool,
    },
    Search {
        hint: Point,
        radius: i32,
        linked: bool,
        road_radius: i32,
        junction: Option<Point>,
    },
}

impl Access {
    fn survey(&self, world: &RegionalWorld) -> (Point, bool) {
        match *self {
            Self::Fixed { portal, connected } => (portal, connected),
            Self::Search {
                hint,
                radius,
                linked,
                road_radius,
                junction,
            } => {
                let portal = find_walkable_portal_near(world, hint, radius);
                (
                    portal,
                    linked || has_road_near(world, junction.unwrap_or(portal), road_radius),
                )
            }
        }
    }
}

impl LandmarkSite {
    /// Sample the actual foundation only after the caller has selected a site.
    pub fn elevation_m(&self, world: &RegionalWorld) -> f32 {
        self.fixed_base_m
            .unwrap_or_else(|| world.height_cm(self.anchor) as f32 * 0.01)
    }

    fn resolve(&self, world: &RegionalWorld) -> &RegionalLandmark {
        self.destination.get_or_init(|| {
            let elevation_m = self.elevation_m(world);
            let (arrival_portal, road_connected) = self.access.survey(world);
            RegionalLandmark {
                id: self.id,
                kind: self.kind,
                title: self.title.clone(),
                anchor: self.anchor,
                elevation_m,
                silhouette_height_m: self.silhouette_height_m,
                arrival_portal,
                road_connected,
                settlement_id: self.settlement_id,
            }
        })
    }

    pub(super) fn plan(world: &RegionalWorld) -> Vec<Self> {
        let mut landmarks = Vec::new();
        let mut used_ids = FxHashSet::default();
        let seed = world.seed();

        let mut alloc_id = |kind: LandmarkKind, pt: Point, ordinal: u32| -> LandmarkId {
            let mut salt = LANDMARK_ID_SALT
                ^ ((kind as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15))
                ^ u64::from(ordinal);
            loop {
                let raw = sample(seed, salt, pt.x, pt.y);
                let id = LandmarkId(if raw == 0 { 1 } else { raw });
                if used_ids.insert(id) {
                    return id;
                }
                salt = salt.wrapping_add(0xbf58_476d_1ce4_e5b9);
            }
        };

        // Precompute which settlement IDs participate in at least one regional road link.
        let mut road_linked_settlements = FxHashSet::default();
        for link in world.atlas().roads() {
            road_linked_settlements.insert(link.from);
            road_linked_settlements.insert(link.to);
        }

        // 1. Downtown High-Rise Skyline (Metro core flagship tower + non-grid high-rise anchor if higher).
        if let Some(metro) = world
            .atlas()
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .copied()
        {
            let (anchor, hint, radius, height_m) = downtown_tower(world, metro.center, metro.id);
            let title = format!(
                "{} Spire District",
                regional_place_name(seed, metro.center, metro.id)
            );
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::DowntownSkyline, anchor, 0),
                kind: LandmarkKind::DowntownSkyline,
                title,
                anchor,
                fixed_base_m: None,
                silhouette_height_m: height_m,
                destination: Default::default(),
                access: Access::Search {
                    hint,
                    radius,
                    linked: road_linked_settlements.contains(&metro.id),
                    road_radius: 36,
                    junction: None,
                },
                settlement_id: Some(metro.id),
            });
        }

        // 2. Alpine Peak Castle Citadel (active when `--geology-v3` is enabled in `RegionalWorld`).
        if let Some(citadel) = world.citadel() {
            let road_ok = !world.citadel_approach_road().is_empty();
            let height_m = (citadel.keep_crown_elevation_m - citadel.base_elevation_m).max(40.5);
            let title = format!("{} Peak Citadel", alpine_summit_name(seed, citadel.anchor));
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::AlpineCitadel, citadel.anchor, 0),
                kind: LandmarkKind::AlpineCitadel,
                title,
                anchor: citadel.anchor,
                fixed_base_m: Some(citadel.base_elevation_m),
                silhouette_height_m: height_m,
                destination: Default::default(),
                access: Access::Fixed {
                    portal: citadel.motor_court_center,
                    connected: road_ok,
                },
                settlement_id: None,
            });
        }

        // 3. Tier-L0 Megaprojects (`CableStayedCrossing` & `GrandCentralStation`).
        let mut crossing_ord = 0u32;
        let mut station_ord = 0u32;
        for mp in world.megaprojects() {
            if !matches!(mp.state, MegaProjectState::Operational) {
                continue;
            }
            match mp.kind {
                MegaKind::CableStayedCrossing => {
                    let title = format!(
                        "{} Cable-Stayed Crossing",
                        regional_place_name(seed, mp.anchor, 10_000 + crossing_ord)
                    );
                    landmarks.push(Self {
                        id: alloc_id(LandmarkKind::CableStayedCrossing, mp.anchor, crossing_ord),
                        kind: LandmarkKind::CableStayedCrossing,
                        title,
                        anchor: mp.anchor,
                        fixed_base_m: Some(mp.water_level_m),
                        silhouette_height_m: mp.pylon_height_m.max(38.0),
                        destination: Default::default(),
                        access: Access::Search {
                            hint: mp.portals[0].point,
                            radius: 18,
                            linked: !mp.connector_legs.is_empty(),
                            road_radius: 32,
                            junction: None,
                        },
                        settlement_id: nearest_settlement_id(world, mp.anchor),
                    });
                    crossing_ord += 1;
                }
                MegaKind::GrandCentralStation => {
                    let title = format!(
                        "{} Grand Central",
                        regional_place_name(seed, mp.anchor, 20_000 + station_ord)
                    );
                    landmarks.push(Self {
                        id: alloc_id(LandmarkKind::GrandCentralStation, mp.anchor, station_ord),
                        kind: LandmarkKind::GrandCentralStation,
                        title,
                        anchor: mp.anchor,
                        fixed_base_m: Some(mp.water_level_m),
                        silhouette_height_m: mp.pylon_height_m.max(20.5),
                        destination: Default::default(),
                        access: Access::Search {
                            hint: mp.portals[0].point,
                            radius: 20,
                            linked: !mp.connector_legs.is_empty(),
                            road_radius: 40,
                            junction: None,
                        },
                        settlement_id: nearest_settlement_id(world, mp.anchor),
                    });
                    station_ord += 1;
                }
                MegaKind::CathedralCistern => {}
            }
        }

        // 4. Regional & Municipal Air Terminals.
        for (ord, airport) in world.airports().iter().enumerate() {
            let height_m = match airport.tier {
                AirportTier::Regional => 19.5,
                AirportTier::Municipal => 13.5,
            };
            let tier_label = match airport.tier {
                AirportTier::Regional => "Regional Airfield",
                AirportTier::Municipal => "Municipal Airfield",
            };
            let title = format!(
                "{} {}",
                regional_place_name(seed, airport.id, airport.municipality),
                tier_label
            );
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::AirTerminal, airport.id, ord as u32),
                kind: LandmarkKind::AirTerminal,
                title,
                anchor: airport.id,
                fixed_base_m: None,
                silhouette_height_m: height_m,
                destination: Default::default(),
                access: Access::Search {
                    hint: airport.arrival,
                    radius: 16,
                    linked: road_linked_settlements.contains(&airport.municipality),
                    road_radius: 24,
                    junction: Some(airport.road_join),
                },
                settlement_id: Some(airport.municipality),
            });
        }

        // 5. Surface Rail Stations.
        for (ord, station) in world.surface_rail_stops().iter().enumerate() {
            let title = format!(
                "{} Rail Depot",
                regional_place_name(seed, station.id, station.settlement_id)
            );
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::SurfaceRailStation, station.id, ord as u32),
                kind: LandmarkKind::SurfaceRailStation,
                title,
                anchor: station.id,
                fixed_base_m: None,
                silhouette_height_m: 11.5,
                destination: Default::default(),
                access: Access::Search {
                    hint: Point::new(station.id.x, station.platform_max.y + 1),
                    radius: 20,
                    linked: road_linked_settlements.contains(&station.settlement_id),
                    road_radius: 48,
                    junction: None,
                },
                settlement_id: Some(station.settlement_id),
            });
        }

        // 6. Waterfront Ferry Piers.
        for (ord, route) in world.ferry_routes().iter().enumerate() {
            let title = format!(
                "{} Ferry Landing",
                regional_place_name(seed, route.pier_a, 30_000 + ord as u32)
            );
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::FerryPier, route.pier_a, ord as u32),
                kind: LandmarkKind::FerryPier,
                title,
                anchor: route.pier_a,
                fixed_base_m: None,
                silhouette_height_m: 8.5,
                destination: Default::default(),
                access: Access::Search {
                    hint: route.pier_a,
                    radius: 18,
                    linked: route.settlement_id != 0
                        && road_linked_settlements.contains(&route.settlement_id),
                    road_radius: 64,
                    junction: None,
                },
                settlement_id: (route.settlement_id != 0).then_some(route.settlement_id),
            });
        }

        // 7. Major Settlement Centers (Metro + all Regional hubs + top 32 Towns by radius).
        let mut hubs: Vec<_> = world
            .atlas()
            .settlements()
            .iter()
            .filter(|s| s.kind >= SettlementKind::Town)
            .copied()
            .collect();
        hubs.sort_unstable_by_key(|s| (Reverse(s.kind), Reverse(s.radius), s.id));
        let mut town_count = 0usize;
        for (ord, s) in hubs.into_iter().enumerate() {
            if s.kind == SettlementKind::Town {
                if town_count >= 32 {
                    continue;
                }
                town_count += 1;
            }
            let silhouette_height_m = match s.kind {
                SettlementKind::Metro => 28.0,
                SettlementKind::Regional => 18.0,
                SettlementKind::Town => 12.5,
                SettlementKind::Village => 8.5,
            };
            let suffix = match s.kind {
                SettlementKind::Metro => "Metro Center",
                SettlementKind::Regional => "Civic Center",
                SettlementKind::Town => "Town Square",
                SettlementKind::Village => "Commons",
            };
            let title = format!("{} {}", regional_place_name(seed, s.center, s.id), suffix);
            landmarks.push(Self {
                id: alloc_id(LandmarkKind::SettlementCenter, s.center, ord as u32),
                kind: LandmarkKind::SettlementCenter,
                title,
                anchor: s.center,
                fixed_base_m: None,
                silhouette_height_m,
                destination: Default::default(),
                access: Access::Search {
                    hint: s.center,
                    radius: 28,
                    linked: road_linked_settlements.contains(&s.id),
                    road_radius: 36,
                    junction: None,
                },
                settlement_id: Some(s.id),
            });
        }

        landmarks
    }
}

impl RegionalLandmarkCatalog {
    pub(super) fn build(world: &RegionalWorld) -> Self {
        Self {
            landmarks: world
                .landmark_sites()
                .iter()
                .map(|s| s.resolve(world).clone())
                .collect(),
        }
    }

    #[inline]
    pub fn all(&self) -> &[RegionalLandmark] {
        &self.landmarks
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.landmarks.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.landmarks.is_empty()
    }

    pub fn get(&self, id: LandmarkId) -> Option<&RegionalLandmark> {
        self.landmarks.iter().find(|l| l.id == id)
    }

    pub fn by_kind(&self, kind: LandmarkKind) -> impl Iterator<Item = &RegionalLandmark> + '_ {
        self.landmarks.iter().filter(move |l| l.kind == kind)
    }

    pub fn first_of_kind(&self, kind: LandmarkKind) -> Option<&RegionalLandmark> {
        self.by_kind(kind).next()
    }

    pub fn road_connected(&self) -> impl Iterator<Item = &RegionalLandmark> + '_ {
        self.landmarks.iter().filter(|l| l.road_connected)
    }

    pub fn horizon_majors(&self) -> impl Iterator<Item = &RegionalLandmark> + '_ {
        self.landmarks.iter().filter(|l| l.kind.is_horizon_major())
    }

    pub fn nearest(&self, from: Point, kind: Option<LandmarkKind>) -> Option<&RegionalLandmark> {
        self.landmarks
            .iter()
            .filter(|l| kind.is_none_or(|k| l.kind == k))
            .min_by_key(|l| (distance_squared(l.anchor, from), l.id))
    }

    /// Return all landmarks whose horizontal distance from `from` lies within `[min_m, max_m]`,
    /// sorted nearest-first.
    pub fn in_distance_band(&self, from: Point, min_m: f64, max_m: f64) -> Vec<&RegionalLandmark> {
        let mut hits: Vec<(f64, &RegionalLandmark)> = self
            .landmarks
            .iter()
            .filter_map(|l| {
                let d = l.horizontal_distance_m(from);
                (d >= min_m && d <= max_m).then_some((d, l))
            })
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        hits.into_iter().map(|(_, l)| l).collect()
    }

    /// `[T]` Horizon Reticle Sighting: select the best landmark along `dir_xz` within `max_dist_m`
    /// whose horizontal bearing cosine `>= min_cos`, favoring tight angular alignment and tall
    /// horizon silhouettes.
    pub fn sight_along_ray(
        &self,
        origin: Point,
        dir_xz: [f32; 2],
        max_dist_m: f32,
        min_cos: f32,
    ) -> Option<&RegionalLandmark> {
        let id = sight_id(
            self.landmarks
                .iter()
                .map(|l| (l.id, l.anchor, l.kind, l.silhouette_height_m)),
            origin,
            dir_xz,
            max_dist_m,
            min_cos,
        )?;
        self.get(id)
    }
}

impl RegionalWorld {
    pub fn horizon_sites(&self) -> impl Iterator<Item = &LandmarkSite> {
        self.landmark_sites()
            .iter()
            .filter(|site| site.kind.is_horizon_major())
    }

    /// The unpinned bearing ignores nearby buildings. Pinning can include them.
    pub fn nearest_horizon_site(&self, from: Point, min_metres: u32) -> Option<&LandmarkSite> {
        let minimum = u64::from(min_metres).pow(2);
        self.horizon_sites()
            .map(|site| (distance_squared(site.anchor, from) as u64, site))
            .filter(|&(d, _)| d >= minimum)
            .min_by_key(|&(d, _)| d)
            .map(|(_, site)| site)
    }

    /// Survey only the selected site. The complete catalogue uses the same cached result.
    pub fn landmark_destination(&self, id: LandmarkId) -> Option<&RegionalLandmark> {
        self.landmark_sites()
            .iter()
            .find(|site| site.id == id)
            .map(|site| site.resolve(self))
    }

    /// Score the same silhouettes as the complete catalogue, then resolve the winner.
    pub fn sight_landmark(
        &self,
        origin: Point,
        dir_xz: [f32; 2],
        max_dist_m: f32,
        min_cos: f32,
    ) -> Option<&RegionalLandmark> {
        let id = sight_id(
            self.landmark_sites()
                .iter()
                .map(|l| (l.id, l.anchor, l.kind, l.silhouette_height_m)),
            origin,
            dir_xz,
            max_dist_m,
            min_cos,
        )?;
        self.landmark_destination(id)
    }
}

fn sight_id(
    candidates: impl Iterator<Item = (LandmarkId, Point, LandmarkKind, f32)>,
    origin: Point,
    dir_xz: [f32; 2],
    max_dist_m: f32,
    min_cos: f32,
) -> Option<LandmarkId> {
    let dir_len = f64::from(dir_xz[0]).hypot(f64::from(dir_xz[1]));
    if dir_len <= 1e-6 {
        return None;
    }
    let ux = f64::from(dir_xz[0]) / dir_len;
    let uz = f64::from(dir_xz[1]) / dir_len;
    let max_d = f64::from(max_dist_m.max(1.0));
    let min_c = f64::from(min_cos);

    let mut best: Option<(f64, LandmarkId)> = None;
    for (id, anchor, kind, height) in candidates {
        let dx = f64::from(anchor.x) - f64::from(origin.x);
        let dz = f64::from(anchor.y) - f64::from(origin.y);
        let dist = dx.hypot(dz);
        if !(24.0..=max_d).contains(&dist) {
            continue;
        }
        let cos_ang = (dx * ux + dz * uz) / dist;
        if cos_ang < min_c {
            continue;
        }
        let major_bonus = if kind.is_horizon_major() { 0.045 } else { 0.0 };
        let prominence = (f64::from(height) / 60.0).clamp(0.0, 0.04);
        let score = cos_ang + major_bonus + prominence - (dist / max_d) * 0.025;
        if best.is_none_or(|(bs, bl)| score > bs || ((score - bs).abs() <= 1e-9 && id < bl)) {
            best = Some((score, id));
        }
    }
    best.map(|(_, id)| id)
}

fn downtown_tower(
    world: &RegionalWorld,
    metro_center: Point,
    metro_id: u32,
) -> (Point, Point, i32, f32) {
    let mut best_tower: Option<(u8, usize, Point, Point, f32)> = None;

    if world.features().non_grid_towns
        && let Some(town) = world.non_grid_town_for(metro_id)
    {
        for b in &town.buildings {
            let center = Point::new(
                b.obb.center[0].round() as i32,
                b.obb.center[1].round() as i32,
            );
            if distance_squared(center, metro_center)
                > i64::from(DOWNTOWN_RADIUS_METRES + 240).pow(2)
            {
                continue;
            }
            let area = (4.0 * b.obb.half_extents[0] * b.obb.half_extents[1]).round() as usize;
            let h_m = f32::from(b.storeys.max(1)) * 3.15 + 4.2;
            let cand = (b.storeys, area, center, b.approach_world, h_m);
            if best_tower.is_none_or(|prev| {
                (cand.0, cand.1, Reverse(cand.2)) > (prev.0, prev.1, Reverse(prev.2))
            }) {
                best_tower = Some(cand);
            }
        }
    }

    if best_tower.is_none() {
        let center_chunk = metro_center.chunk();
        let chunk_span = (DOWNTOWN_RADIUS_METRES / crate::CHUNK_SIZE).clamp(4, 14);
        for cy in (center_chunk.y - chunk_span)..=(center_chunk.y + chunk_span) {
            for cx in (center_chunk.x - chunk_span)..=(center_chunk.x + chunk_span) {
                let cc = ChunkCoord::new(cx, cy);
                let co = cc.origin();
                if distance_squared(co, metro_center) > i64::from(DOWNTOWN_RADIUS_METRES).pow(2) {
                    continue;
                }
                for plan in world.building_envelopes_in_chunk(cc) {
                    if world.is_legacy_building_suppressed(plan.id, None) {
                        continue;
                    }
                    let h_m = tower_height_m(&plan);
                    let cand = (plan.storeys, plan.tiles.len(), plan.id, plan.door, h_m);
                    if best_tower.is_none_or(|prev| {
                        (cand.0, cand.1, Reverse(cand.2)) > (prev.0, prev.1, Reverse(prev.2))
                    }) {
                        best_tower = Some(cand);
                    }
                }
            }
        }
    }

    if let Some((_, _, anchor, door_hint, h_m)) = best_tower {
        (anchor, door_hint, 20, h_m.max(24.0))
    } else {
        (metro_center, metro_center, 24, 32.0)
    }
}

fn tower_height_m(plan: &super::BuildingEnvelope) -> f32 {
    let st = f32::from(plan.storeys.max(1));
    let base = st * 3.1 + 1.2;
    if plan.storeys >= 7 { base + 4.8 } else { base }
}

fn find_walkable_portal_near(world: &RegionalWorld, hint: Point, max_r: i32) -> Point {
    let mut fallback_walkable = None;
    for r in 0..=max_r {
        for dy in -r..=r {
            for dx in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let pt = Point::new(hint.x + dx, hint.y + dy);
                if !crate::region::RegionAtlas::contains(pt) {
                    continue;
                }
                let t = world.tile(pt);
                if !t.walkable()
                    || world.building_id_at(pt).is_some()
                    || world.point_blocked_by_non_grid_building(pt, None)
                {
                    continue;
                }
                if matches!(
                    t.terrain,
                    Terrain::Road | Terrain::Pavement | Terrain::Bridge
                ) {
                    return pt;
                }
                if fallback_walkable.is_none() {
                    fallback_walkable = Some(pt);
                }
            }
        }
    }
    fallback_walkable.unwrap_or(hint)
}

fn has_road_near(world: &RegionalWorld, center: Point, max_r: i32) -> bool {
    for r in (0..=max_r).step_by(2) {
        let step = (r as usize).max(2);
        for dy in (-r..=r).step_by(step) {
            for dx in (-r..=r).step_by(step) {
                let pt = Point::new(center.x + dx, center.y + dy);
                if !crate::region::RegionAtlas::contains(pt) {
                    continue;
                }
                if matches!(world.tile(pt).terrain, Terrain::Road | Terrain::Bridge)
                    || world.point_inside_non_grid_vehicle_lane(pt)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn nearest_settlement_id(world: &RegionalWorld, pt: Point) -> Option<u32> {
    world
        .atlas()
        .settlements()
        .iter()
        .min_by_key(|s| (distance_squared(s.center, pt), s.id))
        .map(|s| s.id)
}

fn regional_place_name(seed: u64, pt: Point, salt_id: u32) -> String {
    const PREFIXES: [&str; 16] = [
        "Alder", "Barrow", "Calder", "Dover", "Eldon", "Farrow", "Glen", "Harbor", "Iron",
        "Juniper", "Kestrel", "Linden", "Mariner", "North", "Oak", "Shawnee",
    ];
    const SUFFIXES: [&str; 16] = [
        "ford", "haven", "ridge", "vale", "port", "crest", "wick", "bridge", "field", "dale",
        "gate", "mere", "brook", "stead", "cross", "point",
    ];
    let h = sample(
        seed,
        LANDMARK_NAME_SALT ^ u64::from(salt_id),
        pt.x.div_euclid(64),
        pt.y.div_euclid(64),
    );
    let p = PREFIXES[(h & 0x0f) as usize];
    let s = SUFFIXES[((h >> 8) & 0x0f) as usize];
    format!("{p}{s}")
}

fn alpine_summit_name(seed: u64, pt: Point) -> &'static str {
    const PEAKS: [&str; 8] = [
        "Stormveil",
        "Aurelian",
        "Cordillera",
        "Valenhorn",
        "Glacier",
        "Highwatch",
        "Granite Crest",
        "Sovereign",
    ];
    let h = sample(seed, LANDMARK_NAME_SALT ^ 0xa191_0001, pt.x, pt.y);
    PEAKS[(h & 7) as usize]
}
