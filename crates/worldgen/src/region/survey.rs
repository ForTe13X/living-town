//! A point can be queried for siting, farming or a fully resolved tile.
//! Keep water, cover and terrain in that order. In particular, a catchment or a
//! footprint test never needs to survey four slopes for cliff rendering.
use super::*;

enum Column<'a> {
    Pool(u16),
    Ground(Ground<'a>),
}

pub(crate) struct Ground<'a> {
    atlas: &'a RegionAtlas,
    point: Point,
    bin: &'a Bin,
    water: Water,
    reach: Option<usize>,
}

struct Cover {
    land_use: LandUse,
    elevation_m: u16,
    cliff_candidate: bool,
    biome: Option<WhittakerBiome>,
}

impl RegionAtlas {
    #[inline]
    fn pool_elevation(&self, point: Point) -> Option<u16> {
        if let Some(lake) = self.lake_at(point) {
            return Some(lake.surface_elevation_m);
        }
        let body = self.inland_body_at(point)?;
        Some((body.pool_stage_cm / 100).max(0) as u16)
    }

    /// District ownership, including river crossings. A permanent pool
    /// interrupts the district. A river inside its radius does not.
    #[inline]
    pub(crate) fn catchment_at(&self, point: Point) -> Option<Settlement> {
        if !Self::contains(point) {
            return None;
        }
        let town = self.settlement_at(point, self.bin(point))?;
        self.pool_elevation(point).is_none().then_some(town)
    }

    /// Prove that a whole half-open footprint is land in a single district.
    /// A competing catchment, water envelope or unindexed canyon requires
    /// the ordinary per-tile survey. Floodplain alone is allowed by land_at.
    pub(crate) fn owns_land_rect(&self, anchor: Settlement, min: Point, max: Point) -> bool {
        if self.is_geology_v3() || min.x >= max.x || min.y >= max.y {
            return false;
        }
        let last = Point::new(max.x - 1, max.y - 1);
        if !Self::contains(min) || !Self::contains(last) {
            return false;
        }
        let dx = anchor
            .center
            .x
            .abs_diff(min.x)
            .max(anchor.center.x.abs_diff(last.x));
        let dy = anchor
            .center
            .y
            .abs_diff(min.y)
            .max(anchor.center.y.abs_diff(last.y));
        if i64::from(dx).pow(2) + i64::from(dy).pow(2) > i64::from(anchor.radius).pow(2)
            || self.riparian_reserve_near(min, max)
        {
            return false;
        }
        bins_between(min, last, 0).all(|i| {
            let bin = &self.bins[i];
            if !bin.inland_bodies.is_empty() {
                return false;
            }
            let mut found = false;
            for &idx in &bin.settlements {
                let town = self.settlements[idx];
                if town == anchor {
                    found = true;
                    continue;
                }
                let nearest = Point::new(
                    town.center.x.clamp(min.x, last.x),
                    town.center.y.clamp(min.y, last.y),
                );
                if distance_squared(nearest, town.center) <= i64::from(town.radius).pow(2) {
                    return false;
                }
            }
            found
        })
    }

    #[inline]
    fn column(&self, point: Point) -> Option<Column<'_>> {
        if !Self::contains(point) {
            return None;
        }
        if let Some(level) = self.pool_elevation(point) {
            return Some(Column::Pool(level));
        }
        let bin = self.bin(point);
        let (water, reach) = self.water_reach_at(point, bin);
        Some(Column::Ground(Ground {
            atlas: self,
            point,
            bin,
            water,
            reach,
        }))
    }

    /// The non-water subset of `sample`. Floodplains and banks still count as
    /// land. Some uses, including runways, need the stronger dry-ground test.
    #[inline]
    pub(crate) fn land_at(&self, point: Point) -> Option<Ground<'_>> {
        match self.column(point)? {
            Column::Ground(g) if g.water != Water::Channel => Some(g),
            _ => None,
        }
    }

    /// Surface height including permanent pools and river channels. Street
    /// and floor surveys need the full height, not the u8 display value.
    pub(crate) fn elevation_at(&self, point: Point) -> Option<u16> {
        Some(match self.column(point)? {
            Column::Pool(height) => height,
            Column::Ground(g) => g.elevation_m(),
        })
    }

    pub fn sample(&self, point: Point) -> Option<RegionSample> {
        Some(match self.column(point)? {
            Column::Pool(elevation_m) => RegionSample {
                terrain: Terrain::Water,
                land_use: LandUse::Water,
                settlement: None,
                road: None,
                water: true,
                elevation_m,
            },
            Column::Ground(g) => g.sample(),
        })
    }

    /// Dry terrain outside river floodplains and lake banks, even in settlements.
    pub fn is_dry_ground(&self, point: Point) -> bool {
        self.land_at(point).is_some_and(|g| g.is_dry())
    }

    /// A frontage needs the crop or pasture even on a road. Omit the
    /// road class and cliff test, which affect the terrain material only.
    pub(crate) fn farm_surface(&self, point: Point) -> Option<(LandUse, u16)> {
        let ground = self.land_at(point)?;
        let c = ground.cover(ground.settlement());
        matches!(c.land_use, LandUse::Cropland | LandUse::Pasture)
            .then_some((c.land_use, c.elevation_m))
    }

    /// Only grade and wetland exclusion matter under a stamped farm.
    /// Outside the banks and floodplain, the original countryside and
    /// v300 climate models cannot assign wetlands. Other models and
    /// marginal ground still use their full cover rules.
    pub(crate) fn farm_grade(&self, point: Point) -> Option<u16> {
        let ground = self.land_at(point)?;
        if ground.settlement().is_some() {
            return None;
        }
        if !self.is_macro_v2() && ground.is_dry() {
            return Some(ground.elevation_m());
        }
        let c = ground.cover(None);
        (c.land_use != LandUse::Wetland).then_some(c.elevation_m)
    }

    /// Pasture or cropland, clear of roads, water, floodplains and settlements.
    pub(crate) fn sample_pasture_elevation(&self, point: Point) -> Option<u16> {
        let site = self.land_at(point)?;
        if site.settlement().is_some() || !site.is_dry() || !site.off_road() {
            return None;
        }
        let c = site.cover(None);
        matches!(c.land_use, LandUse::Cropland | LandUse::Pasture).then_some(c.elevation_m)
    }

    /// Guarantee the entire inclusive footprint is unsettled upland, and
    /// bound its grade. A water or settlement candidate, another terrain
    /// model or a crossing between noise cells needs the per-tile survey.
    pub(crate) fn rural_grade_bounds(&self, lo: Point, hi: Point) -> Option<[u16; 2]> {
        use crate::landscape::noise_bounds;
        if self.is_macro_v2()
            || lo.x > hi.x
            || lo.y > hi.y
            || !Self::contains(lo)
            || !Self::contains(hi)
            || self.lakes.iter().any(|lake| lake.may_affect_grade(lo, hi))
            || bins_between(lo, hi, 0).any(|i| {
                let bin = &self.bins[i];
                !bin.inland_bodies.is_empty()
                    || bin.settlements.iter().any(|&id| {
                        let town = self.settlements[id];
                        let nearest = Point::new(
                            town.center.x.clamp(lo.x, hi.x),
                            town.center.y.clamp(lo.y, hi.y),
                        );
                        distance_squared(nearest, town.center) <= i64::from(town.radius).pow(2)
                    })
                    || bin.rivers.iter().any(|&id| {
                        // Include both the floodplain and the entire incised valley.
                        let r = self.rivers[id];
                        let margin = self
                            .river_reaches_v2
                            .get(id)
                            .map_or(hydrology::FLOOD_MARGIN, |reach| reach.floodplain_margin_m);
                        let pad = (r.half_width_metres() + margin).max(16) + 4;
                        lo.x <= r.from.x.max(r.to.x) + pad
                            && hi.x >= r.from.x.min(r.to.x) - pad
                            && lo.y <= r.from.y.max(r.to.y) + pad
                            && hi.y >= r.from.y.min(r.to.y) - pad
                    })
            })
        {
            return None;
        }
        if self.is_pcg_v2() {
            return smooth_grade(self.seed, lo, hi);
        }
        if upland_band(lo.y) != upland_band(hi.y) {
            return None;
        }
        let [a, b] = noise_bounds(self.seed, RELIEF, lo, hi, RELIEF_SCALE)?;
        let [c, d] = noise_bounds(self.seed, RIDGELINE, lo, hi, RIDGELINE_SCALE)?;
        Some([upland_elevation(lo.y, a, c), upland_elevation(lo.y, b, d)])
    }

    /// Unsettled land including floodplain. Farm access can cross a county
    /// shoulder, and the parcel checks the individual road reservations.
    pub(crate) fn rural_cover(&self, point: Point) -> Option<(LandUse, u16)> {
        let ground = self.land_at(point)?;
        if ground.settlement().is_some() {
            return None;
        }
        let c = ground.cover(None);
        Some((c.land_use, c.elevation_m))
    }
}

/// Maximum smooth grade in the v300 terrain, before the optional bluff.
/// A quintic fade has derivative at most 1.875. The squared, folded
/// ridge has slope at most four times the input. Together the four
/// octaves and the latitude term move less than 9 cm per axial metre:
/// 1.875 * (28/48000 + 4*62/9500 + 14/2200 + 4/320) + 102/600000.
/// The same bound applies across lattice seams (the slopes vanish there).
fn smooth_grade(seed: u64, lo: Point, hi: Point) -> Option<[u16; 2]> {
    let mid = Point::new((lo.x + hi.x).div_euclid(2), (lo.y + hi.y).div_euclid(2));
    let reach = hi.x - mid.x + hi.y - mid.y;
    // A centre ridge at most 0.24 cannot reach the bluff threshold
    // of 0.30 in 75 steps: 75 * 4 * 1.875 / 9500 < 0.06.
    if reach > 75 {
        return None;
    }
    let (cm, cliff) = raw_dem_cm_cliff_hint(seed, mid);
    let pad = 9 * reach + 1; // include the rounding at both ends
    (!cliff).then_some([(cm - pad).max(0) as u16 / 100, (cm + pad) as u16 / 100])
}

impl Ground<'_> {
    #[inline]
    pub(crate) fn settlement(&self) -> Option<Settlement> {
        self.atlas.settlement_at(self.point, self.bin)
    }

    #[inline]
    pub(crate) fn road(&self) -> Option<RoadClass> {
        self.bin
            .roads
            .iter()
            .filter_map(|&index| {
                let (from, to, class) = self.atlas.road_segments[index];
                in_corridor(self.point, from, to, class.half_width_metres()).then_some(class)
            })
            .max()
    }

    /// Road transects need the height of the surveyed land even when
    /// the stitched lane is far from its original sketch. Neither cover
    /// nor slope changes its elevation.
    pub(crate) fn elevation_m(&self) -> u16 {
        if self.atlas.is_pcg_v2() {
            (self.atlas.base_height_cm_with_cliff_hint(self.point).0 / 100).max(0) as u16
        } else {
            self.historical_cover(None).elevation_m
        }
    }

    pub(crate) fn dry_rural_sample(&self) -> Option<RegionSample> {
        (self.settlement().is_none() && self.is_dry()).then(|| self.resolve(self.road(), None))
    }

    #[inline]
    fn on_bank(&self) -> bool {
        self.atlas.lakes.iter().any(|lake| lake.bank_at(self.point))
            || self.atlas.inland_body_bank_at(self.point).is_some()
    }

    fn is_dry(&self) -> bool {
        self.water == Water::Dry && !self.on_bank()
    }

    fn off_road(&self) -> bool {
        self.road().is_none() && !county::covers(self.atlas, self.point)
    }

    /// Same tile as a full sample, with the venue exclusion tests applied
    /// before asking for the height and surface material.
    pub(crate) fn dry_off_road_sample(&self) -> Option<RegionSample> {
        (self.is_dry() && self.off_road()).then(|| self.finish(None))
    }

    fn cover(&self, settlement: Option<Settlement>) -> Cover {
        let a = self.atlas;
        let point = self.point;
        let water = self.water;
        if !a.is_pcg_v2() {
            return self.historical_cover(settlement);
        }
        let (cm, cliff_possible) = a.base_height_cm_with_cliff_hint(point);
        let elevation_m = (cm / 100).max(0) as u16;
        let mut biome = None;
        let land_use = if water == Water::Channel {
            LandUse::Water
        } else if let Some(town) = settlement
            && (!a.is_macro_v2()
                || distance_squared(point, town.center)
                    <= i64::from(warped_settlement_radius_m(a.seed, town, point)).pow(2))
        {
            settlement_land_macro(a.seed, a.is_macro_v2(), point, town)
        } else if self.on_bank() {
            LandUse::Wetland
        } else if a.is_geology_v3() {
            use WhittakerBiome::*;
            let b = geology::sample_geology(a.seed, point).biome;
            biome = Some(b);
            match b {
                AlpineGlacier | AridSteppe | PrairieSavanna => LandUse::Pasture,
                SubalpineConifer | MontanePine | TemperateBroadleaf => LandUse::Woodland,
                RiparianBottomland | CoastalHeath | SandDesert | RedrockBadlands => {
                    LandUse::Wetland
                }
            }
        } else {
            let climate = a.climate_grid().sample(point);
            if a.is_macro_v2() {
                countryside_macro_v2(a.seed, point, elevation_m, water, &climate)
            } else {
                countryside_with_climate(a.seed, point, elevation_m, water, &climate)
            }
        };
        let cutoff = if a.is_geology_v3() {
            26_000
        } else if a.is_macro_v2() {
            19_000
        } else {
            3_800
        };
        Cover {
            land_use,
            elevation_m,
            cliff_candidate: cliff_possible && cm > cutoff,
            biome,
        }
    }

    fn historical_cover(&self, settlement: Option<Settlement>) -> Cover {
        let a = self.atlas;
        let point = self.point;
        let water = self.water;
        let reach = self.reach;

        let base_elevation = elevation(a.seed, point, water != Water::Dry);
        let elevation_m = a.lake_drainage.as_ref().map_or(base_elevation, |drainage| {
            let connected = reach.is_some_and(|index| drainage.connects(index));
            if water == Water::Channel {
                return if connected {
                    drainage.stage(point.y)
                } else {
                    base_elevation
                };
            }
            let bank = if connected && drainage.adjusts(point.y) {
                drainage.stage(point.y) + 1
            } else {
                base_elevation
            };
            a.lakes[0].grade_shore(point, bank)
        });
        let land_use = if water == Water::Channel {
            LandUse::Water
        } else if let Some(settlement) = settlement {
            settlement_land(point, settlement)
        } else if a.lakes.iter().any(|lake| lake.bank_at(point)) {
            LandUse::Wetland
        } else {
            countryside(a.seed, point, base_elevation, water)
        };
        Cover {
            land_use,
            elevation_m,
            cliff_candidate: false,
            biome: None,
        }
    }

    fn sample(&self) -> RegionSample {
        self.finish(self.road())
    }

    fn finish(&self, road: Option<RoadClass>) -> RegionSample {
        self.resolve(road, self.settlement())
    }

    fn resolve(&self, road: Option<RoadClass>, settlement: Option<Settlement>) -> RegionSample {
        let cover = self.cover(settlement);
        let open = self.water == Water::Dry && settlement.is_none();
        let terrain = if road.is_some() {
            Terrain::Road
        } else if open
            && cover.cliff_candidate
            && self.atlas.terrain_slope_permille(self.point) >= ROCK_CLIFF_SLOPE_PERMILLE
        {
            Terrain::Rock
        } else if open
            && self.atlas.is_geology_v3()
            && matches!(
                cover
                    .biome
                    .unwrap_or_else(|| geology::sample_geology(self.atlas.seed, self.point).biome),
                WhittakerBiome::AlpineGlacier
                    | WhittakerBiome::RedrockBadlands
                    | WhittakerBiome::SandDesert
            )
        {
            Terrain::Sand
        } else {
            match cover.land_use {
                LandUse::Water => Terrain::Water,
                LandUse::Woodland => Terrain::Forest,
                LandUse::Wetland => Terrain::Sand,
                _ => Terrain::Grass,
            }
        };
        RegionSample {
            terrain,
            land_use: cover.land_use,
            settlement,
            road,
            water: self.water == Water::Channel,
            elevation_m: cover.elevation_m,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siting_queries_equal_their_full_surface_predicates_on_edges_and_interiors() {
        for (seed, make) in [
            (
                42,
                RegionAtlas::with_connected_lakes as fn(u64) -> RegionAtlas,
            ),
            (573114, RegionAtlas::new_v2),
            (99173, RegionAtlas::new_macro_v2),
            (42, RegionAtlas::new_geology_v3),
        ] {
            let atlas = make(seed);
            // Exercise the cached representation on the same rivers, lake
            // banks and settlement boundaries without building a second atlas.
            let loaded = RegionAtlas::decode_binary(&atlas.encode_binary(), seed, atlas.mode)
                .expect("restore atlas");
            if atlas.is_geology_v3() {
                assert!(loaded.is_macro_v2());
            }
            let mut observations = [0; 5];
            let mut check = |p: Point| {
                let s = atlas.sample(p);
                assert_eq!(loaded.sample(p), s, "restored surface {seed} {p:?}");
                assert_eq!(
                    atlas.elevation_at(p),
                    s.map(|v| v.elevation_m),
                    "grade {seed} {p:?}"
                );
                assert_eq!(
                    loaded.base_height_cm(p),
                    atlas.base_height_cm(p),
                    "restored height {seed} {p:?}"
                );
                assert_eq!(
                    atlas.catchment_at(p),
                    s.and_then(|s| s.settlement),
                    "{seed} {p:?}"
                );
                let land = s.filter(|sample| !sample.water);
                let dry = atlas.is_dry_ground(p);
                let away = land.filter(|s| dry && s.road.is_none() && !atlas.county_road(p));
                let rural = land.filter(|s| s.settlement.is_none());
                let pasture = away.filter(|s| {
                    s.settlement.is_none()
                        && matches!(s.land_use, LandUse::Pasture | LandUse::Cropland)
                });
                let point = atlas.land_at(p);
                assert_eq!(point.is_some(), land.is_some(), "{seed} {p:?}");
                if let Some(ground) = point.as_ref() {
                    let full = land.unwrap();
                    assert_eq!(ground.settlement(), full.settlement);
                    assert_eq!(ground.road(), full.road);
                    assert_eq!(ground.elevation_m(), full.elevation_m);
                    assert_eq!(ground.dry_rural_sample(), rural.filter(|_| dry));
                }
                assert_eq!(
                    point.and_then(|g| g.dry_off_road_sample()),
                    away,
                    "{seed} {p:?}"
                );
                assert_eq!(
                    atlas.rural_cover(p),
                    rural.map(|s| (s.land_use, s.elevation_m)),
                    "{seed} {p:?}"
                );
                assert_eq!(
                    atlas.farm_surface(p),
                    land.filter(|s| matches!(s.land_use, LandUse::Pasture | LandUse::Cropland))
                        .map(|s| (s.land_use, s.elevation_m)),
                    "field at {p:?} {seed}"
                );
                assert_eq!(
                    atlas.farm_grade(p),
                    rural
                        .filter(|s| s.land_use != LandUse::Wetland)
                        .map(|s| s.elevation_m),
                    "grade at {p:?} {seed}"
                );
                assert_eq!(
                    atlas.sample_pasture_elevation(p),
                    pasture.map(|s| s.elevation_m),
                    "{seed} {p:?}"
                );
                for (n, b) in observations.iter_mut().zip([
                    s.is_none(),
                    s.is_some_and(|s| s.water),
                    s.is_some_and(|s| s.road.is_some()),
                    land.is_some_and(|s| s.settlement.is_some()),
                    pasture.is_some(),
                ]) {
                    *n += usize::from(b);
                }
            };
            check(Point::new(REGION_MIN_X - 1, REGION_MIN_Y));
            check(Point::new(REGION_MIN_X, REGION_MIN_Y + REGION_HEIGHT));
            let mut proven = 0;
            for &town in atlas.settlements().iter().take(64) {
                for off in [
                    -town.radius,
                    -town.radius / 3,
                    0,
                    town.radius / 2,
                    town.radius - 3,
                ] {
                    let lo = Point::new(town.center.x + off, town.center.y - 5);
                    let hi = Point::new(lo.x + 17, lo.y + 13);
                    let owns = atlas.owns_land_rect(town, lo, hi);
                    assert_eq!(owns, loaded.owns_land_rect(town, lo, hi));
                    if owns {
                        proven += 1;
                        for y in lo.y..hi.y {
                            for x in lo.x..hi.x {
                                let p = Point::new(x, y);
                                assert_eq!(
                                    atlas.land_at(p).and_then(|g| g.settlement()),
                                    Some(town),
                                    "{seed} {p:?}"
                                );
                            }
                        }
                    }
                }
            }
            if !atlas.is_geology_v3() {
                assert!(proven > 0);
            }
            for town in atlas.settlements().iter().take(48) {
                for offset in [-1, 0, 1, town.radius - 1, town.radius, town.radius + 1] {
                    check(Point::new(town.center.x + offset, town.center.y));
                }
            }
            for r in atlas.rivers().iter().take(80) {
                for dx in [0, r.half_width_metres(), r.half_width_metres() + 1, 160] {
                    check(Point::new(r.from.x + dx, r.from.y));
                }
            }
            for b in atlas.inland_water_bodies().iter().take(64) {
                for dx in [0, b.radius_m, b.radius_m + 10, b.radius_m + 180] {
                    check(Point::new(b.center.x + dx, b.center.y));
                }
            }
            for road in atlas.roads().iter().take(64) {
                for &p in &road.points {
                    check(p);
                }
            }
            let mut bounded = 0;
            for i in 0..2048 {
                let h = sample(seed, 0x4103, i, 0);
                let p = Point::new(
                    REGION_MIN_X + (h % REGION_WIDTH as u64) as i32,
                    REGION_MIN_Y + ((h >> 24) % REGION_HEIGHT as u64) as i32,
                );
                check(p);
                let end = Point::new(p.x + 17, p.y + 23);
                if let Some([low, high]) = atlas.rural_grade_bounds(p, end) {
                    bounded += 1;
                    for y in p.y..=end.y {
                        for x in p.x..=end.x {
                            let ground = atlas.sample(Point::new(x, y)).unwrap();
                            assert!(ground.settlement.is_none() && !ground.water);
                            assert_ne!(ground.land_use, LandUse::Wetland);
                            assert!((low..=high).contains(&ground.elevation_m));
                        }
                    }
                }
            }
            if !atlas.is_macro_v2() {
                assert!(bounded > 0);
            }
            assert!(
                observations.into_iter().all(|n| n > 0),
                "{seed}: {observations:?}"
            );
        }
    }
}
