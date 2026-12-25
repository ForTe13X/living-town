//! P3.6 Data-driven civic archetypes & R2 ordinary-life venues placed from `assets/worldgen/archetypes.ron`.

use rustc_hash::FxHashMap;

use crate::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    Tile,
    config::{
        ArchitecturalEra, CivicArchetypeKind, CivicArchetypeSpec, FixtureKind, FixtureSlot,
        R2VenueKind, R2VenueSpec, WorldgenSpecs,
    },
    geom::{LocalFrame, distance_squared},
    sample,
    storeys::{
        BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
        StairFlight, StoreyPosition,
    },
};

use super::RegionalWorld;

const VENUE_SITING: u64 = 0x61b2_e8c4_992f_4401;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum VenueCategory {
    Civic(CivicArchetypeKind),
    R2(R2VenueKind),
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PlacedVenueV2 {
    pub id: Point,
    pub spec_id: String,
    pub category: VenueCategory,
    pub era: ArchitecturalEra,
    pub min: Point,
    pub max: Point,
    pub plan: BuildingPlan,
    pub fixtures: Vec<FixtureSlot>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct VenuesV2Atlas {
    sites: Vec<PlacedVenueV2>,
    by_id: FxHashMap<Point, usize>,
    chunks: FxHashMap<ChunkCoord, Vec<usize>>,
}

impl VenuesV2Atlas {
    pub(crate) fn plan(world: &RegionalWorld, specs: &WorldgenSpecs) -> Self {
        let mut atlas = Self::default();
        if !world.features.venues_v2 {
            return atlas;
        }
        let planned = world.features.urban_planning_v1;
        let max_settlements = if planned { 160 } else { 80 };
        let slots_per_settlement = if planned { 24 } else { 16 };
        let mut candidates: Vec<(i64, Point)> = Vec::new();
        for settlement in world
            .atlas
            .settlements()
            .iter()
            .filter(|s| s.kind >= crate::region::SettlementKind::Town)
            .take(max_settlements)
        {
            let r = (settlement.radius / 2).clamp(160, if planned { 1_050 } else { 800 });
            for slot in 0..slots_per_settlement {
                let k = sample(
                    world.seed,
                    VENUE_SITING,
                    settlement.center.x + slot,
                    settlement.center.y + slot * 31,
                );
                let dx = ((k % (2 * r as u64 + 1)) as i32) - r;
                let dy = (((k >> 16) % (2 * r as u64 + 1)) as i32) - r;
                let p = Point::new(settlement.center.x + dx, settlement.center.y + dy);
                candidates.push((distance_squared(settlement.center, p), p));
            }
        }
        candidates.sort_unstable();

        struct SpecEntry {
            id: String,
            width_m: i32,
            depth_m: i32,
            storeys: u8,
            era: ArchitecturalEra,
            rooms: Vec<RoomKind>,
            fixtures: Vec<FixtureKind>,
            category: VenueCategory,
            target_count: usize,
        }
        let budget = &specs.density.per_1000_km2;
        let area_scale = (crate::region::REGION_AREA_KM2 as f32 / 1000.0) / 36.0;
        let settlement_count = world.atlas.settlements().len();
        let target_for = |per_1000: f32| -> usize {
            if planned {
                super::urban_planning::regional_venue_target_v8a(per_1000, settlement_count)
            } else {
                ((per_1000 * area_scale).round() as usize).clamp(1, 10)
            }
        };
        let mut spec_entries: Vec<SpecEntry> = Vec::new();
        for c in &specs.archetypes.civic_archetypes {
            let density = match c.kind {
                CivicArchetypeKind::School => budget.schools,
                CivicArchetypeKind::Church => budget.churches,
                CivicArchetypeKind::GasStation => budget.gas_stations,
                CivicArchetypeKind::FireStation => budget.fire_stations,
                CivicArchetypeKind::Supermarket => budget.supermarkets,
                CivicArchetypeKind::Cemetery => budget.cemeteries,
                CivicArchetypeKind::Substation => budget.substations,
            };
            spec_entries.push(SpecEntry {
                id: c.id.clone(),
                width_m: c.width_m,
                depth_m: c.depth_m,
                storeys: c.storeys,
                era: c.default_era,
                rooms: c.rooms.iter().copied().map(RoomKind::from).collect(),
                fixtures: c.fixtures.clone(),
                category: VenueCategory::Civic(c.kind),
                target_count: target_for(density),
            });
        }
        for v in &specs.archetypes.r2_venues {
            let density = match v.kind {
                R2VenueKind::Gym => budget.gyms,
                R2VenueKind::SportsCourt => budget.sports_courts,
                R2VenueKind::KaraokeLounge => budget.karaoke_lounges,
                R2VenueKind::Restaurant => budget.restaurants,
                R2VenueKind::PartyHall => budget.party_halls,
            };
            spec_entries.push(SpecEntry {
                id: v.id.clone(),
                width_m: v.width_m,
                depth_m: v.depth_m,
                storeys: v.storeys,
                era: v.default_era,
                rooms: v.rooms.iter().copied().map(RoomKind::from).collect(),
                fixtures: v.fixtures.clone(),
                category: VenueCategory::R2(v.kind),
                target_count: target_for(density),
            });
        }

        if spec_entries.is_empty() {
            return atlas;
        }

        let max_target = spec_entries
            .iter()
            .map(|e| e.target_count)
            .max()
            .unwrap_or(1);
        let mut placed_per_kind = vec![0usize; spec_entries.len()];
        let mut cand_idx = 0usize;
        // Guarantee >= 1 placement per kind in round 0, then fill up to per_1000_km2 targets.
        use rayon::prelude::*;
        for round in 0..max_target {
            for (s_idx, entry) in spec_entries.iter().enumerate() {
                if round > 0 && placed_per_kind[s_idx] >= entry.target_count {
                    continue;
                }
                // Adaptive parallel batching (1 -> 4 -> 16 -> 64) with zero-OnceLock eager
                // prefilter first: avoids speculative OnceLock wakeups when an early candidate fits,
                // while saturating all cores when scanning dense urban candidates (100% bit-exact).
                let mut batch_len = 1usize;
                while cand_idx < candidates.len() {
                    if batch_len == 1 {
                        let (_, pt) = candidates[cand_idx];
                        cand_idx += 1;
                        if Self::passes_eager_prefilter(
                            world,
                            &atlas,
                            pt,
                            entry.width_m,
                            entry.depth_m,
                        ) && let Some(placed) = Self::try_place_after_prefilter(
                            world,
                            pt,
                            &entry.id,
                            entry.width_m,
                            entry.depth_m,
                            entry.storeys,
                            entry.era,
                            &entry.rooms,
                            &entry.fixtures,
                            entry.category.clone(),
                        ) {
                            atlas.insert(placed);
                            placed_per_kind[s_idx] += 1;
                            break;
                        }
                        batch_len = 4;
                        continue;
                    }
                    let batch_end = (cand_idx + batch_len).min(candidates.len());
                    let batch = &candidates[cand_idx..batch_end];
                    let found = batch
                        .par_iter()
                        .enumerate()
                        .find_map_first(|(rel_i, &(_, pt))| {
                            if !Self::passes_eager_prefilter(
                                world,
                                &atlas,
                                pt,
                                entry.width_m,
                                entry.depth_m,
                            ) {
                                return None;
                            }
                            Self::try_place_after_prefilter(
                                world,
                                pt,
                                &entry.id,
                                entry.width_m,
                                entry.depth_m,
                                entry.storeys,
                                entry.era,
                                &entry.rooms,
                                &entry.fixtures,
                                entry.category.clone(),
                            )
                            .map(|placed| (rel_i, placed))
                        });
                    if let Some((rel_i, placed)) = found {
                        cand_idx += rel_i + 1;
                        atlas.insert(placed);
                        placed_per_kind[s_idx] += 1;
                        break;
                    }
                    cand_idx = batch_end;
                    batch_len = (batch_len * 4).min(64);
                }
            }
        }
        atlas
    }

    /// Zero-OnceLock pure prefilter (100% bit-exact subset of `try_place` rejection checks).
    fn passes_eager_prefilter(
        world: &RegionalWorld,
        existing: &Self,
        anchor: Point,
        width_m: i32,
        depth_m: i32,
    ) -> bool {
        let min = Point::new(anchor.x - width_m / 2, anchor.y);
        let max = Point::new(min.x + width_m, min.y + depth_m);
        if existing.sites.iter().any(|s| {
            min.x - 4 < s.max.x && max.x + 4 > s.min.x && min.y - 4 < s.max.y && max.y + 4 > s.min.y
        }) {
            return false;
        }
        let check_stage0 = |p: Point| -> bool {
            let Some(sample) = world.atlas.sample(p) else {
                return false;
            };
            if sample.road.is_some()
                || sample.water
                || !world.atlas.is_dry_ground(p)
                || world.atlas.county_road(p)
                || world.site_tile(p, sample.elevation_m).is_some()
            {
                return false;
            }
            match sample.settlement {
                None => {
                    let t = world.unfitted_base_tile_with_sample(p, sample);
                    t.feature.is_none()
                        && matches!(t.terrain, Terrain::Grass | Terrain::Field | Terrain::Forest)
                }
                Some(anchor) => {
                    if world.district_ground_fast(p, anchor) != crate::district::Ground::Yard {
                        let t = world.unfitted_base_tile_with_sample(p, sample);
                        t.feature.is_none()
                            && matches!(
                                t.terrain,
                                Terrain::Grass | Terrain::Field | Terrain::Forest
                            )
                    } else {
                        true
                    }
                }
            }
        };
        let probe_pts = [
            min,
            Point::new(max.x - 1, min.y),
            Point::new(min.x, max.y - 1),
            Point::new(max.x - 1, max.y - 1),
            Point::new((min.x + max.x) / 2, (min.y + max.y) / 2),
        ];
        if !probe_pts.into_iter().all(check_stage0) {
            return false;
        }
        for y in min.y..max.y {
            for x in min.x..max.x {
                if !check_stage0(Point::new(x, y)) {
                    return false;
                }
            }
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn try_place_after_prefilter(
        world: &RegionalWorld,
        anchor: Point,
        spec_id: &str,
        width_m: i32,
        depth_m: i32,
        storeys: u8,
        era: ArchitecturalEra,
        rooms: &[RoomKind],
        fixtures_spec: &[FixtureKind],
        category: VenueCategory,
    ) -> Option<PlacedVenueV2> {
        let min = Point::new(anchor.x - width_m / 2, anchor.y);
        let max = Point::new(min.x + width_m, min.y + depth_m);
        let check_yard_base = |p: Point| -> bool {
            let Some(sample) = world.atlas.sample(p) else {
                return false;
            };
            let Some(anchor) = sample.settlement else {
                return true;
            };
            if world.district_ground_fast(p, anchor) != crate::district::Ground::Yard {
                return true;
            }
            let t = world.unfitted_base_tile_with_sample(p, sample);
            t.feature.is_none()
                && matches!(t.terrain, Terrain::Grass | Terrain::Field | Terrain::Forest)
        };
        let check_projected = |p: Point| -> bool {
            let Some(sample) = world.atlas.sample(p) else {
                return false;
            };
            world.projected_site_tile(p, sample.elevation_m).is_none()
        };
        let check_studio = |p: Point| -> bool { world.studio_at_envelope(p).is_none() };
        let probe_pts = [
            min,
            Point::new(max.x - 1, min.y),
            Point::new(min.x, max.y - 1),
            Point::new(max.x - 1, max.y - 1),
            Point::new((min.x + max.x) / 2, (min.y + max.y) / 2),
        ];
        if !probe_pts.into_iter().all(check_yard_base) {
            return None;
        }
        for y in min.y..max.y {
            for x in min.x..max.x {
                if !check_yard_base(Point::new(x, y)) {
                    return None;
                }
            }
        }
        if !probe_pts.into_iter().all(check_projected) {
            return None;
        }
        for y in min.y..max.y {
            for x in min.x..max.x {
                if !check_projected(Point::new(x, y)) {
                    return None;
                }
            }
        }
        if !probe_pts.into_iter().all(check_studio) {
            return None;
        }
        for y in min.y..max.y {
            for x in min.x..max.x {
                if !check_studio(Point::new(x, y)) {
                    return None;
                }
            }
        }
        let door = Point::new((min.x + max.x) / 2, min.y);
        let supply = Point::new(door.x + 1, door.y + 1);
        let has_bath = rooms.contains(&RoomKind::Bath) && width_m >= 10 && depth_m >= 10;
        let bath_min_x = max.x - 5;
        let bath_min_y = max.y - 5;
        let bath_door_y = max.y - 3;
        let in_bath = |x: i32, y: i32| has_bath && x >= bath_min_x && y >= bath_min_y;
        let main_rooms: Vec<RoomKind> = rooms
            .iter()
            .copied()
            .filter(|&r| r != RoomKind::Bath)
            .collect();
        let non_bath_rooms: &[RoomKind] = if main_rooms.is_empty() {
            rooms
        } else {
            &main_rooms
        };
        let mut tiles = Vec::with_capacity((width_m * depth_m) as usize);
        let mut room_tiles = Vec::new();
        let mut cells = Vec::new();
        let mut edges = Vec::new();

        for y in min.y..max.y {
            for x in min.x..max.x {
                let p = Point::new(x, y);
                tiles.push(p);
                let kind = if p == door {
                    FloorCellKind::Door
                } else if in_bath(x, y) {
                    FloorCellKind::Room(RoomKind::Bath)
                } else {
                    // Thin FloorEdge-only topology: NO FloorCellKind::Wall cells!
                    // Keep the primary public hall generous and avoid cramming the whole venue
                    // behind a 3-row reception corridor.
                    let kind_room = if matches!(
                        category,
                        VenueCategory::Civic(CivicArchetypeKind::Supermarket)
                    ) {
                        if x < min.x + (width_m - 7) {
                            RoomKind::Retail
                        } else {
                            RoomKind::Storage
                        }
                    } else {
                        let room_idx = if y < min.y + 2 {
                            0
                        } else if x < min.x + (width_m * 2) / 3 {
                            1 % non_bath_rooms.len()
                        } else {
                            2 % non_bath_rooms.len()
                        };
                        non_bath_rooms[room_idx]
                    };
                    FloorCellKind::Room(kind_room)
                };
                if let FloorCellKind::Room(r) = kind {
                    room_tiles.push((p, r));
                } else {
                    room_tiles.push((p, RoomKind::Circulation));
                }
                cells.push(FloorCell { point: p, kind });
            }
        }
        cells.sort_unstable_by_key(|c| c.point);

        // Exterior perimeter & interior partition FloorEdges:
        for y in min.y..max.y {
            for x in min.x..max.x {
                let p = Point::new(x, y);
                if y == min.y {
                    let north = Point::new(x, min.y - 1);
                    let kind = if p == door {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, north, kind));
                }
                if y + 1 == max.y {
                    edges.push(FloorEdge::new(p, Point::new(x, max.y), FloorEdgeKind::Wall));
                }
                if x == min.x {
                    edges.push(FloorEdge::new(
                        p,
                        Point::new(min.x - 1, y),
                        FloorEdgeKind::Wall,
                    ));
                }
                if x + 1 == max.x {
                    edges.push(FloorEdge::new(p, Point::new(max.x, y), FloorEdgeKind::Wall));
                }
                // Dedicated walled accessible restroom partition whenever the venue includes Bath.
                if has_bath {
                    if x + 1 == bath_min_x && y >= bath_min_y {
                        let right = Point::new(x + 1, y);
                        let ek = if y == bath_door_y {
                            FloorEdgeKind::Door { anchor: right }
                        } else {
                            FloorEdgeKind::Wall
                        };
                        edges.push(FloorEdge::new(p, right, ek));
                    }
                    if y + 1 == bath_min_y && x >= bath_min_x {
                        edges.push(FloorEdge::new(p, Point::new(x, y + 1), FloorEdgeKind::Wall));
                    }
                }
                // Leave wide open public archways so the main floor reads as one spacious venue
                // while preserving subtle room-edge framing along outer wing walls.
                if x + 1 < max.x
                    && x + 1 == min.x + (width_m * 2) / 3
                    && y >= min.y + 3
                    && (!has_bath || y < bath_min_y - 1 || x + 1 < bath_min_x - 1)
                {
                    let mid_y = min.y + depth_m / 2;
                    if (y - mid_y).abs() > 2 {
                        let right = Point::new(x + 1, y);
                        edges.push(FloorEdge::new(p, right, FloorEdgeKind::Wall));
                    }
                }
                if y + 1 < max.y
                    && y + 1 == min.y + 2
                    && (x - door.x).abs() > 3
                    && x > min.x + 6
                    && (!has_bath || y + 1 < bath_min_y)
                {
                    let south = Point::new(x, y + 1);
                    edges.push(FloorEdge::new(p, south, FloorEdgeKind::Wall));
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();

        // Reserve entry landing, restroom doorway approach, and optional stairwell strip.
        let center_pt = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
        let stair_reserved =
            |pt: Point| storeys > 1 && pt.y <= min.y + 2 && pt.x > min.x && pt.x <= min.x + 7;
        let entry_reserved = |pt: Point| {
            (pt.x.abs_diff(door.x) <= 1 && pt.y <= min.y + 2)
                || pt == center_pt
                || (has_bath
                    && pt.y == bath_door_y
                    && (pt.x == bath_min_x - 1 || pt.x == bath_min_x || pt.x == bath_min_x + 1))
        };
        let mut fixtures = Vec::new();
        let mut props = Vec::new();
        let mut push_fixture = |pt: Point, fk: FixtureKind, facing: u8| {
            let is_bath_fixture = matches!(
                fk,
                FixtureKind::Toilet | FixtureKind::Vanity | FixtureKind::Shower
            );
            if pt.x <= min.x
                || pt.x >= max.x - 1
                || pt.y <= min.y
                || pt.y >= max.y - 1
                || stair_reserved(pt)
                || entry_reserved(pt)
                || (has_bath && !is_bath_fixture && in_bath(pt.x, pt.y))
                || props.iter().any(|p: &PropSlot| p.point == pt)
            {
                return false;
            }
            let room = room_tiles
                .iter()
                .find(|&&(p, _)| p == pt)
                .map_or(RoomKind::Service, |&(_, r)| r);
            fixtures.push(FixtureSlot {
                point: pt,
                kind: fk,
                facing,
                room,
            });
            props.push(PropSlot {
                point: pt,
                role: prop_role_for_fixture(fk),
                facing,
            });
            true
        };

        let r2_kind = match &category {
            VenueCategory::R2(k) => Some(*k),
            _ => None,
        };
        let mut placed_spec = Vec::new();
        // Place accessible restroom fixtures inside the dedicated walled Bath corner first.
        if has_bath {
            if push_fixture(Point::new(max.x - 2, max.y - 2), FixtureKind::Toilet, 3) {
                placed_spec.push(FixtureKind::Toilet);
            }
            if push_fixture(Point::new(max.x - 4, max.y - 2), FixtureKind::Vanity, 0) {
                placed_spec.push(FixtureKind::Vanity);
            }
            if fixtures_spec.contains(&FixtureKind::Shower)
                && push_fixture(Point::new(max.x - 2, max.y - 4), FixtureKind::Shower, 3)
            {
                placed_spec.push(FixtureKind::Shower);
            }
        }
        let mut extra_raw_props: Vec<PropSlot> = Vec::new();
        match r2_kind {
            Some(R2VenueKind::Restaurant) => {
                for row_y in [min.y + 4, min.y + 7, min.y + 10] {
                    for col_x in [min.x + 3, min.x + 6, min.x + 9] {
                        if push_fixture(Point::new(col_x, row_y), FixtureKind::DiningTable, 0) {
                            placed_spec.push(FixtureKind::DiningTable);
                        }
                    }
                }
                for (i, fk) in [
                    FixtureKind::BarCounter,
                    FixtureKind::CoffeeMachine,
                    FixtureKind::Stove,
                    FixtureKind::Toaster,
                    FixtureKind::Fridge,
                    FixtureKind::Radio,
                ]
                .into_iter()
                .enumerate()
                {
                    if push_fixture(Point::new(max.x - 3, min.y + 3 + (i as i32) * 2), fk, 3) {
                        placed_spec.push(fk);
                    }
                }
            }
            Some(R2VenueKind::Gym) => {
                for row_y in [min.y + 4, min.y + 7, min.y + 10] {
                    for col_x in [min.x + 3, min.x + 7, min.x + 11] {
                        if push_fixture(Point::new(col_x, row_y), FixtureKind::GymEquipment, 0) {
                            placed_spec.push(FixtureKind::GymEquipment);
                        }
                    }
                }
                for (i, fk) in [
                    FixtureKind::BarCounter,
                    FixtureKind::Radio,
                    FixtureKind::CoffeeMachine,
                ]
                .into_iter()
                .enumerate()
                {
                    if push_fixture(Point::new(max.x - 3, min.y + 3 + (i as i32) * 2), fk, 3) {
                        placed_spec.push(fk);
                    }
                }
            }
            Some(R2VenueKind::KaraokeLounge) => {
                for sx in [min.x + 4, min.x + 10] {
                    if push_fixture(Point::new(sx, min.y + 3), FixtureKind::KaraokeStage, 0) {
                        placed_spec.push(FixtureKind::KaraokeStage);
                    }
                }
                for sx in [min.x + 4, min.x + 6, min.x + 10] {
                    if push_fixture(Point::new(sx, min.y + 5), FixtureKind::StageSeat, 0) {
                        placed_spec.push(FixtureKind::StageSeat);
                    }
                }
                for ay in [min.y + 4, min.y + 7] {
                    if push_fixture(Point::new(min.x + 2, ay), FixtureKind::ArcadeCabinet, 1) {
                        placed_spec.push(FixtureKind::ArcadeCabinet);
                    }
                }
                for row_y in [min.y + 7, min.y + 10] {
                    for col_x in [min.x + 4, min.x + 8] {
                        if push_fixture(Point::new(col_x, row_y), FixtureKind::DiningTable, 0) {
                            placed_spec.push(FixtureKind::DiningTable);
                        }
                    }
                }
                for (i, fk) in [
                    FixtureKind::BarCounter,
                    FixtureKind::Radio,
                    FixtureKind::Fridge,
                ]
                .into_iter()
                .enumerate()
                {
                    if push_fixture(Point::new(max.x - 3, min.y + 3 + (i as i32) * 2), fk, 3) {
                        placed_spec.push(fk);
                    }
                }
            }
            Some(R2VenueKind::PartyHall) => {
                if push_fixture(
                    Point::new(min.x + 10, min.y + 3),
                    FixtureKind::KaraokeStage,
                    0,
                ) {
                    placed_spec.push(FixtureKind::KaraokeStage);
                }
                for sx in [min.x + 8, min.x + 10, min.x + 12] {
                    if push_fixture(Point::new(sx, min.y + 5), FixtureKind::StageSeat, 0) {
                        placed_spec.push(FixtureKind::StageSeat);
                    }
                }
                for ay in [min.y + 4, min.y + 7] {
                    if push_fixture(Point::new(min.x + 2, ay), FixtureKind::ArcadeCabinet, 1) {
                        placed_spec.push(FixtureKind::ArcadeCabinet);
                    }
                }
                for row_y in [min.y + 7, min.y + 10] {
                    for col_x in [min.x + 4, min.x + 8, min.x + 12] {
                        if push_fixture(Point::new(col_x, row_y), FixtureKind::DiningTable, 0) {
                            placed_spec.push(FixtureKind::DiningTable);
                        }
                    }
                }
                for (i, fk) in [
                    FixtureKind::BarCounter,
                    FixtureKind::Radio,
                    FixtureKind::CoffeeMachine,
                ]
                .into_iter()
                .enumerate()
                {
                    if push_fixture(Point::new(max.x - 3, min.y + 4 + (i as i32) * 2), fk, 3) {
                        placed_spec.push(fk);
                    }
                }
            }
            None if matches!(
                category,
                VenueCategory::Civic(CivicArchetypeKind::Supermarket)
            ) =>
            {
                // Parallel retail grocery gondola aisles (raw PropRole::Shelf slots, keeping clear
                // 3 m cross-aisles and center_pt open for spawning/navigation).
                let mut push_raw_prop = |pt: Point, role: PropRole, facing: u8| {
                    if pt.x <= min.x
                        || pt.x >= max.x - 1
                        || pt.y <= min.y + 2
                        || pt.y >= max.y - 2
                        || pt == center_pt
                        || (pt.x.abs_diff(door.x) <= 2 && pt.y <= min.y + 4)
                        || extra_raw_props.iter().any(|p| p.point == pt)
                    {
                        return;
                    }
                    extra_raw_props.push(PropSlot {
                        point: pt,
                        role,
                        facing,
                    });
                };
                // Six contiguous parallel retail gondola aisles separated by 3 m walking lanes,
                // keeping a 3 m central cross-aisle and center_pt open for spawning/navigation.
                for gx in [
                    min.x + 4,
                    min.x + 8,
                    min.x + 12,
                    min.x + 16,
                    min.x + 20,
                    min.x + 24,
                ] {
                    for gy in min.y + 7..=max.y - 5 {
                        if gy.abs_diff(center_pt.y) <= 1 {
                            continue;
                        }
                        push_raw_prop(Point::new(gx, gy), PropRole::Shelf, 1);
                    }
                }
                // Front double-tile checkout lane counters flanking the north entrance doors.
                for cx in [min.x + 5, min.x + 9, min.x + 13, min.x + 23, min.x + 27] {
                    push_raw_prop(Point::new(cx, min.y + 4), PropRole::Counter, 2);
                    push_raw_prop(Point::new(cx, min.y + 5), PropRole::Counter, 2);
                }
                // Rear continuous refrigerated dairy/frozen display wall.
                for fx in (min.x + 3..=min.x + 25).step_by(2) {
                    if push_fixture(Point::new(fx, max.y - 3), FixtureKind::Fridge, 0) {
                        placed_spec.push(FixtureKind::Fridge);
                    }
                }
                // East-side deli / café bar & seating inside Retail (west of Storage partition at
                // width_m - 7); rear-east restroom Toilet + Vanity are already placed by `has_bath`.
                for (dx, dy, fk, face) in [
                    (min.x + 28, min.y + 5, FixtureKind::BarCounter, 3),
                    (min.x + 28, min.y + 7, FixtureKind::CoffeeMachine, 3),
                    (min.x + 30, min.y + 6, FixtureKind::DiningTable, 0),
                    (min.x + 30, min.y + 9, FixtureKind::Radio, 0),
                ] {
                    if push_fixture(Point::new(dx, dy), fk, face) {
                        placed_spec.push(fk);
                    }
                }
                for sx in [max.x - 5, max.x - 3] {
                    for sy in min.y + 4..=max.y - 7 {
                        if sy.abs_diff(center_pt.y) <= 1 {
                            continue;
                        }
                        let pt = Point::new(sx, sy);
                        if pt.x > min.x
                            && pt.x < max.x - 1
                            && pt != center_pt
                            && extra_raw_props.iter().all(|p| p.point != pt)
                        {
                            extra_raw_props.push(PropSlot {
                                point: pt,
                                role: PropRole::Shelf,
                                facing: 3,
                            });
                        }
                    }
                }
            }
            _ => {}
        }

        // Guarantee every archetype spec fixture is present at least once.
        let mut cursor_x = min.x + 2;
        let mut cursor_y = min.y + 4;
        for &fk in fixtures_spec {
            if placed_spec.contains(&fk) {
                continue;
            }
            for _ in 0..64 {
                if push_fixture(Point::new(cursor_x, cursor_y), fk, 0) {
                    placed_spec.push(fk);
                    break;
                }
                cursor_x += 2;
                if cursor_x >= max.x - 1 {
                    cursor_x = min.x + 2;
                    cursor_y += 2;
                }
                if cursor_y >= max.y - 1 {
                    cursor_y = min.y + 3;
                }
            }
        }
        for raw in extra_raw_props {
            if props.iter().all(|p| p.point != raw.point) {
                props.push(raw);
            }
        }
        props.sort_unstable_by_key(|p| p.point);

        let mut floors = vec![FloorPlan {
            edges: edges.clone(),
            level: 0,
            cells: cells.clone(),
            props: props.clone(),
        }];
        let mut stairs = Vec::new();
        if storeys > 1 {
            let stair_base = Point::new(min.x + 2, min.y + 1);
            let treads = [
                Point::new(stair_base.x + 1, stair_base.y),
                Point::new(stair_base.x + 2, stair_base.y),
                Point::new(stair_base.x + 3, stair_base.y),
            ];
            let upper_pt = Point::new(stair_base.x + 4, stair_base.y);
            stairs.push(StairFlight {
                lower: StoreyPosition {
                    point: stair_base,
                    level: 0,
                },
                upper: StoreyPosition {
                    point: upper_pt,
                    level: 1,
                },
                treads,
            });
            let mut upper_cells = cells.clone();
            for cell in &mut upper_cells {
                if treads.contains(&cell.point) {
                    cell.kind = FloorCellKind::Opening;
                } else if cell.kind == FloorCellKind::Door {
                    cell.kind = FloorCellKind::Room(RoomKind::Circulation);
                }
            }
            let mut upper_edges = edges.clone();
            let door_out = Point::new(door.x, min.y - 1);
            let door_key_a = door.min(door_out);
            let door_key_b = door.max(door_out);
            for edge in &mut upper_edges {
                if edge.a == door_key_a && edge.b == door_key_b {
                    edge.kind = FloorEdgeKind::Wall;
                }
            }
            // Furnish the upper mezzanine floor of multi-storey venues instead of leaving it bare.
            let mut upper_props = Vec::new();
            for row_y in [min.y + 4, min.y + 7, min.y + 10] {
                for col_x in [min.x + 3, min.x + 7, min.x + 11] {
                    let pt = Point::new(col_x, row_y);
                    if pt.x < max.x - 2
                        && pt.y < max.y - 2
                        && !treads.contains(&pt)
                        && pt != upper_pt
                    {
                        upper_props.push(PropSlot {
                            point: pt,
                            role: PropRole::Table,
                            facing: 0,
                        });
                    }
                }
            }
            for bar_y in [min.y + 4, min.y + 6, min.y + 8] {
                let pt = Point::new(max.x - 3, bar_y);
                if pt.x > min.x + 8 && pt.y < max.y - 2 {
                    upper_props.push(PropSlot {
                        point: pt,
                        role: PropRole::Counter,
                        facing: 3,
                    });
                }
            }
            upper_props.sort_unstable_by_key(|p| p.point);
            floors.push(FloorPlan {
                edges: upper_edges,
                level: 1,
                cells: upper_cells,
                props: upper_props,
            });
        }

        let resolved_storeys = Some(Box::new(BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: door,
            floors,
            stairs,
        }));

        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Civic,
            storeys,
            door,
            supply,
            tiles,
            room_tiles,
            props,
            resolved_storeys,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };

        Some(PlacedVenueV2 {
            id: door,
            spec_id: spec_id.to_string(),
            category,
            era,
            min,
            max,
            plan,
            fixtures,
        })
    }

    fn insert(&mut self, venue: PlacedVenueV2) {
        let idx = self.sites.len();
        self.by_id.insert(venue.id, idx);
        let min_c = venue.min.chunk();
        let max_c = Point::new(venue.max.x - 1, venue.max.y - 1).chunk();
        for cy in min_c.y..=max_c.y {
            for cx in min_c.x..=max_c.x {
                self.chunks
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
        self.sites.push(venue);
    }

    pub fn all(&self) -> &[PlacedVenueV2] {
        &self.sites
    }

    pub fn by_id(&self, id: Point) -> Option<&PlacedVenueV2> {
        self.by_id.get(&id).map(|&i| &self.sites[i])
    }

    pub fn tile_at(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let list = self.chunks.get(&point.chunk())?;
        for &idx in list {
            let v = &self.sites[idx];
            if point.x >= v.min.x && point.x < v.max.x && point.y >= v.min.y && point.y < v.max.y {
                let on_perimeter = point.x == v.min.x
                    || point.x + 1 == v.max.x
                    || point.y == v.min.y
                    || point.y + 1 == v.max.y;
                let feature = if point == v.plan.door {
                    Some(Feature::Door)
                } else if on_perimeter {
                    Some(Feature::Wall)
                } else {
                    None
                };
                return Some(Tile {
                    terrain: Terrain::Floor,
                    feature,
                    elevation: elevation_m.min(255) as u8,
                });
            }
        }
        None
    }

    pub fn building_at(&self, point: Point) -> Option<Point> {
        let list = self.chunks.get(&point.chunk())?;
        for &idx in list {
            let v = &self.sites[idx];
            if point.x >= v.min.x && point.x < v.max.x && point.y >= v.min.y && point.y < v.max.y {
                return Some(v.id);
            }
        }
        None
    }

    pub fn append_buildings_in_chunk(&self, coord: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        if let Some(list) = self.chunks.get(&coord) {
            for &idx in list {
                out.push(self.sites[idx].plan.clone());
            }
        }
    }

    pub fn blocks_ground(&self, point: Point) -> bool {
        let Some(list) = self.chunks.get(&point.chunk()) else {
            return false;
        };
        for &idx in list {
            let v = &self.sites[idx];
            // Interactive fixture stand tiles (restrooms, seating, dining, entertainment,
            // beds, gym equipment, counters, appliances) stay walkable so agents and the
            // player can step onto and interact with them directly.
            if v.fixtures.iter().any(|f| {
                f.point == point
                    && !matches!(
                        f.kind,
                        FixtureKind::FuelPump
                            | FixtureKind::FireTruckBay
                            | FixtureKind::Headstone
                            | FixtureKind::TransformerBay
                    )
            }) {
                return false;
            }
            if v.plan.props.iter().any(|p| p.point == point) {
                return true;
            }
        }
        false
    }
}

pub const fn prop_role_for_fixture(kind: FixtureKind) -> PropRole {
    match kind {
        FixtureKind::CoffeeMachine
        | FixtureKind::Stove
        | FixtureKind::Toaster
        | FixtureKind::Fridge
        | FixtureKind::BarCounter
        | FixtureKind::Vanity
        | FixtureKind::FuelPump => PropRole::Counter,
        FixtureKind::Radio | FixtureKind::DiningTable | FixtureKind::SchoolDesk => PropRole::Table,
        FixtureKind::Toilet
        | FixtureKind::Shower
        | FixtureKind::Headstone
        | FixtureKind::BookshopShelf => PropRole::Shelf,
        FixtureKind::Bed => PropRole::Cot,
        FixtureKind::ChurchPew | FixtureKind::StageSeat => PropRole::Chair,
        FixtureKind::GymEquipment
        | FixtureKind::SportsGoal
        | FixtureKind::FireTruckBay
        | FixtureKind::TransformerBay
        | FixtureKind::ArcadeCabinet => PropRole::MachineFrame,
        // Avoid PropRole::CinemaScreen so KaraokeLounge / PartyHall are never misclassified as
        // CivicVenue::Cinema or occluded by the 4.84 m rear cinema screen slab.
        FixtureKind::KaraokeStage => PropRole::Counter,
    }
}

/// Derive R2 ordinary-life `FixtureSlot`s (kitchen CoffeeMachine/Stove/Toaster/Fridge/Radio,
/// bath Vanity/Toilet/Shower, dining tables, beds, bookshop shelves, stage seats) for any `BuildingPlan`!
pub(crate) fn derive_fixtures_for_plan(plan: &BuildingPlan) -> Vec<FixtureSlot> {
    let mut out = Vec::new();
    let frame = LocalFrame::new(plan.door, [0, 1]);
    let _ = frame;
    for prop in &plan.props {
        let room = plan
            .room_tiles
            .iter()
            .find(|&&(p, _)| p == prop.point)
            .map_or(RoomKind::Living, |&(_, r)| r);
        let kind = match (room, prop.role) {
            (RoomKind::Kitchen, PropRole::Counter) => {
                match (prop.point.x.abs() + prop.point.y.abs()) % 4 {
                    0 => FixtureKind::Stove,
                    1 => FixtureKind::CoffeeMachine,
                    2 => FixtureKind::Toaster,
                    _ => FixtureKind::Fridge,
                }
            }
            (RoomKind::Kitchen, PropRole::Shelf) => FixtureKind::Fridge,
            (RoomKind::Kitchen | RoomKind::Living, PropRole::Table) => {
                if (prop.point.x + prop.point.y) & 1 == 0 {
                    FixtureKind::DiningTable
                } else {
                    FixtureKind::Radio
                }
            }
            (RoomKind::Bath, PropRole::Counter) => FixtureKind::Vanity,
            (RoomKind::Bath, PropRole::Shelf) => FixtureKind::Toilet,
            (RoomKind::Bath, PropRole::Chair) => FixtureKind::Shower,
            (RoomKind::Rest | RoomKind::Ward, PropRole::Cot) => FixtureKind::Bed,
            (RoomKind::Reading, PropRole::Shelf) => FixtureKind::BookshopShelf,
            (RoomKind::Meeting, PropRole::Chair) => FixtureKind::StageSeat,
            _ => continue,
        };
        out.push(FixtureSlot {
            point: prop.point,
            kind,
            facing: prop.facing,
            room,
        });
    }
    // Ensure houses with a Kitchen room always get CoffeeMachine + Stove + Toaster + Fridge + Radio!
    if matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment)
        && let Some((kp, _)) = plan
            .room_tiles
            .iter()
            .find(|&&(_, r)| r == RoomKind::Kitchen)
    {
        for needed in [
            FixtureKind::CoffeeMachine,
            FixtureKind::Stove,
            FixtureKind::Toaster,
            FixtureKind::Fridge,
            FixtureKind::Radio,
        ] {
            if !out.iter().any(|f| f.kind == needed) {
                out.push(FixtureSlot {
                    point: *kp,
                    kind: needed,
                    facing: 0,
                    room: RoomKind::Kitchen,
                });
            }
        }
    }
    // Ensure any building with a `RoomKind::Bath` exposes at least `Toilet` and `Vanity` anchors.
    let bath_tiles: Vec<Point> = plan
        .room_tiles
        .iter()
        .filter_map(|&(p, r)| (r == RoomKind::Bath).then_some(p))
        .collect();
    if let Some(&first_bath) = bath_tiles.first() {
        let second_bath = bath_tiles.get(1).copied().unwrap_or(first_bath);
        if !out.iter().any(|f| f.kind == FixtureKind::Toilet) {
            out.push(FixtureSlot {
                point: first_bath,
                kind: FixtureKind::Toilet,
                facing: 0,
                room: RoomKind::Bath,
            });
        }
        if !out.iter().any(|f| f.kind == FixtureKind::Vanity) {
            out.push(FixtureSlot {
                point: second_bath,
                kind: FixtureKind::Vanity,
                facing: 0,
                room: RoomKind::Bath,
            });
        }
    }
    out
}

pub fn civic_archetype_spec(
    specs: &WorldgenSpecs,
    kind: CivicArchetypeKind,
) -> Option<&CivicArchetypeSpec> {
    specs
        .archetypes
        .civic_archetypes
        .iter()
        .find(|s| s.kind == kind)
}

pub fn r2_venue_spec(specs: &WorldgenSpecs, kind: R2VenueKind) -> Option<&R2VenueSpec> {
    specs.archetypes.r2_venues.iter().find(|s| s.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::{PCG_V2_REGION_GENERATOR_VERSION, RegionalWorld, WorldFeatures};

    #[test]
    fn venues_v2_allocate_walled_accessible_restrooms_and_walkable_fixtures() {
        let mut features = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
        features.venues_v2 = true;
        let world = RegionalWorld::with_features(42, PCG_V2_REGION_GENERATOR_VERSION, features)
            .expect("v300 world");
        let venues = world.venues_v2();
        assert!(!venues.is_empty());

        let specs = WorldgenSpecs::load_embedded().expect("embedded specs");
        let mut saw_bath_venue = 0usize;
        for v in venues {
            let spec_has_bath = match v.category {
                VenueCategory::Civic(k) => civic_archetype_spec(&specs, k)
                    .is_some_and(|s| s.rooms.iter().any(|&r| RoomKind::from(r) == RoomKind::Bath)),
                VenueCategory::R2(k) => r2_venue_spec(&specs, k)
                    .is_some_and(|s| s.rooms.iter().any(|&r| RoomKind::from(r) == RoomKind::Bath)),
            };
            if spec_has_bath {
                saw_bath_venue += 1;
                assert!(
                    v.plan.room_tiles.iter().any(|&(_, r)| r == RoomKind::Bath),
                    "venue {} missing RoomKind::Bath",
                    v.spec_id
                );
                let toilet = v
                    .fixtures
                    .iter()
                    .find(|f| f.kind == FixtureKind::Toilet)
                    .expect("venue toilet");
                let vanity = v
                    .fixtures
                    .iter()
                    .find(|f| f.kind == FixtureKind::Vanity)
                    .expect("venue vanity");
                assert_eq!(toilet.room, RoomKind::Bath);
                assert_eq!(vanity.room, RoomKind::Bath);
                // Walkable fixture stand tiles must NOT be blocked in `blocks_ground`.
                assert!(!world.venues_v2.blocks_ground(toilet.point));
                assert!(!world.venues_v2.blocks_ground(vanity.point));
                if matches!(
                    v.category,
                    VenueCategory::R2(R2VenueKind::Gym)
                        | VenueCategory::Civic(CivicArchetypeKind::FireStation)
                ) {
                    assert!(
                        v.fixtures.iter().any(|f| f.kind == FixtureKind::Shower),
                        "gym/fire station {} missing Shower",
                        v.spec_id
                    );
                }
            }
            if matches!(
                v.category,
                VenueCategory::R2(R2VenueKind::KaraokeLounge | R2VenueKind::PartyHall)
            ) {
                assert!(v.fixtures.iter().any(|f| f.kind == FixtureKind::StageSeat));
                assert!(
                    v.fixtures
                        .iter()
                        .any(|f| f.kind == FixtureKind::ArcadeCabinet)
                );
            }
        }
        assert!(saw_bath_venue >= 10);
    }
}
