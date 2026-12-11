//! Report 14 Spatial P0 — Zero-dep headless `AuditOnly` PCG spatial-signature auditor.
//!
//! Applies Report 12's structural-signature deduplication and Layer-1 hard-axiom inspection to
//! generated regional airports and sampled buildings across seeds, emitting JSON matching the
//! `tools/dedup_commonsense_traces.py` schema so `tools/slm_trace_critic.py` can ingest it directly.
//! Strictly read-only (zero mutation of worldgen outputs or frozen `v215` caches).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;

use worldgen::regional::ShopAccessKind;
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, PropRole, RoomKind,
    regional::{
        AirportFixtureKind, AirportTier, REGION_GENERATOR_VERSION, RegionalWorld, ShopAccess,
    },
    storeys::FloorCellKind,
};

struct SigBucket {
    count: usize,
    actor_kind: String,
    room: String,
    action: String,
    garment: String,
    violated: Vec<&'static str>,
    soft_energy_ml: i32,
    sample_ref: (u64, i32, i32),
}

fn fnv1a_hex12(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:012x}", h & 0xffff_ffff_ffff)
}

fn json_esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn size_bucket(w: i32, d: i32) -> &'static str {
    let area = w.max(0) * d.max(0);
    if area < 120 {
        "xs"
    } else if area < 350 {
        "sm"
    } else if area < 1200 {
        "md"
    } else if area < 3000 {
        "lg"
    } else {
        "xl"
    }
}

fn check_building(
    seed: u64,
    plan: &BuildingPlan,
    shop_access: Option<ShopAccess>,
    neighbors: &[&BuildingPlan],
    buckets: &mut BTreeMap<String, SigBucket>,
    axiom_counts: &mut BTreeMap<&'static str, usize>,
) -> (bool, bool) {
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for p in &plan.tiles {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let w = max_x.saturating_sub(min_x) + 1;
    let d = max_y.saturating_sub(min_y) + 1;

    let mut violated: Vec<&'static str> = Vec::new();
    let mut orphan_walls = 0usize;
    let mut disconnected = false;
    if let Some(storeys) = plan.resolved_storeys.as_deref() {
        if let Some(floor) = storeys.floor(0) {
            let mut cell_map: BTreeMap<Point, FloorCellKind> = BTreeMap::new();
            let mut walkable_count = 0usize;
            for c in &floor.cells {
                cell_map.insert(c.point, c.kind);
                if c.kind.walkable() {
                    walkable_count += 1;
                }
            }
            // Seed BFS from `plan.door` plus every perimeter `FloorCellKind::Door` cell so
            // multi-entrance apartments and storefronts are not flagged as disconnected wings.
            let mut seen = BTreeSet::new();
            let mut q = VecDeque::new();
            if cell_map.get(&plan.door).is_some_and(|k| k.walkable()) && seen.insert(plan.door) {
                q.push_back(plan.door);
            }
            // Mixed-use `ExteriorStair` open-air recesses are intentionally `Room(Circulation)`
            // with an outdoor resident entrance separate from the storefront (matching
            // `mixed_use.rs`'s `customer ∪ resident == walkable(grade)` invariant).
            if let Some(access) = shop_access
                && access.kind == ShopAccessKind::ExteriorStair
                && cell_map
                    .get(&access.resident_entrance)
                    .is_some_and(|k| k.walkable())
                && seen.insert(access.resident_entrance)
            {
                q.push_back(access.resident_entrance);
            }
            for c in &floor.cells {
                if c.kind == FloorCellKind::Door {
                    let on_perimeter =
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dy)| {
                                !cell_map.contains_key(&Point::new(c.point.x + dx, c.point.y + dy))
                            });
                    if on_perimeter && seen.insert(c.point) {
                        q.push_back(c.point);
                    }
                }
            }
            if walkable_count > 0 && !q.is_empty() {
                while let Some(cur) = q.pop_front() {
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        let nxt = Point::new(cur.x + dx, cur.y + dy);
                        if cell_map.get(&nxt).is_some_and(|k| k.walkable()) && seen.insert(nxt) {
                            q.push_back(nxt);
                        }
                    }
                }
                if seen.len() < walkable_count {
                    disconnected = true;
                }
            }
            for c in &floor.cells {
                if c.kind == FloorCellKind::Wall
                    && c.point.x > min_x
                    && c.point.x < max_x
                    && c.point.y > min_y
                    && c.point.y < max_y
                {
                    let adj = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .any(|(dx, dy)| {
                            matches!(
                                cell_map.get(&Point::new(c.point.x + dx, c.point.y + dy)),
                                Some(FloorCellKind::Wall | FloorCellKind::Door)
                            )
                        });
                    if !adj {
                        orphan_walls += 1;
                    }
                }
            }
        }
        // Union all storeys when checking core domestic traits on detached/multi-storey houses.
        if matches!(plan.kind, BuildingKind::House) {
            let has_bath = storeys.floors.iter().any(|f| {
                f.cells
                    .iter()
                    .any(|c| c.kind == FloorCellKind::Room(RoomKind::Bath))
            });
            let has_surface = storeys.floors.iter().any(|f| {
                f.props.iter().any(|p| {
                    matches!(
                        p.role,
                        PropRole::Table | PropRole::Counter | PropRole::Shelf
                    )
                })
            });
            if !has_bath || !has_surface {
                violated.push("P06_home_missing_core_agent_trait");
            }
        }
    }
    if disconnected {
        violated.push("P04_room_disconnected_from_door");
    }
    if orphan_walls > 0 {
        violated.push("P05_orphan_single_tile_interior_wall");
    }

    let max_jump = neighbors
        .iter()
        .filter(|n| {
            n.id != plan.id && n.id.x.abs_diff(plan.id.x) + n.id.y.abs_diff(plan.id.y) <= 28
        })
        .map(|n| n.storeys.abs_diff(plan.storeys))
        .max()
        .unwrap_or(0);
    let skyline_jump = max_jump > 6;
    let soft_energy_ml = if skyline_jump { -1800 } else { 0 };

    for &ax in &violated {
        *axiom_counts.entry(ax).or_insert(0) += 1;
    }
    let kind_str = format!("{:?}", plan.kind);
    let sb = size_bucket(w, d);
    let sig_key = format!(
        "bldg|{kind_str}|st={}|sz={sb}|jmp={}|v={}",
        plan.storeys.min(12),
        u8::from(max_jump > 6),
        violated.join(",")
    );
    let sig = fnv1a_hex12(&sig_key);
    let entry = buckets.entry(sig).or_insert_with(|| SigBucket {
        count: 0,
        actor_kind: "building".to_string(),
        room: format!("{kind_str}_{sb}"),
        action: format!("storeys_{}", plan.storeys),
        garment: if max_jump > 6 {
            "skyline_jump"
        } else {
            "balanced"
        }
        .to_string(),
        violated: violated.clone(),
        soft_energy_ml,
        sample_ref: (seed, plan.id.x, plan.id.y),
    });
    entry.count += 1;
    (!violated.is_empty(), skyline_jump)
}

fn main() {
    let mut version = REGION_GENERATOR_VERSION;
    let mut seeds = vec![42u64, 731, 573_114, 20_261_117];
    let mut out_json: Option<PathBuf> = None;
    let mut out_md: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    version = v;
                }
            }
            "--seeds" => {
                if let Some(s) = args.next() {
                    let parsed: Vec<u64> =
                        s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                    if !parsed.is_empty() {
                        seeds = parsed;
                    }
                }
            }
            "--out" => out_json = args.next().map(PathBuf::from),
            "--md" => out_md = args.next().map(PathBuf::from),
            _ => {}
        }
    }

    let mut buckets: BTreeMap<String, SigBucket> = BTreeMap::new();
    let mut axiom_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut total_rows = 0usize;
    let mut airport_rows = 0usize;
    let mut bus_loop_rows = 0usize;
    let mut subway_rows = 0usize;
    let mut subway_min_m = usize::MAX;
    let mut subway_max_m = 0usize;
    let mut subway_sum_m = 0usize;
    let mut subway_ge_60 = 0usize;
    let mut subway_45_59 = 0usize;
    let mut bldg_rows = 0usize;
    let mut viol_rows = 0usize;
    let mut skyline_jump_rows = 0usize;
    let mut ring_bldg_rows = 0usize;
    let mut ring_skyline_jump_rows = 0usize;
    let mut ring_max_storeys = 0u8;
    let mut airport_lines: Vec<String> = Vec::new();

    for &seed in &seeds {
        let Some(world) = RegionalWorld::load_or_build_cached(seed, version) else {
            eprintln!("WARN: seed {seed} v{version} failed to build RegionalWorld");
            continue;
        };
        for site in world.airports() {
            airport_rows += 1;
            total_rows += 1;
            let half = site.half_width();
            let depth = site.depth();
            let frontage = half * 2 + 1;
            let ap_a = site.local(site.apron_bounds().min);
            let ap_b = site.local(site.apron_bounds().max);
            let ap_z_max = ap_a.y.max(ap_b.y);
            let tw_a = site.local(site.taxiway_bounds().min);
            let tw_b = site.local(site.taxiway_bounds().max);
            let tw_w = (tw_a.x - tw_b.x).abs() + 1;
            let tw_len = (tw_a.y - tw_b.y).abs() + 1;
            let local_stands: Vec<Point> = site.stands.iter().map(|&p| site.local(p)).collect();
            let pitch = if local_stands.len() == 2 {
                (local_stands[0].x - local_stands[1].x).abs()
            } else {
                99
            };
            let (craft_len, craft_span, req_tw_w) = match site.tier {
                AirportTier::Municipal => (32.19_f32, 26.0_f32, 11),
                AirportTier::Regional => (39.97_f32, 35.79_f32, 15),
            };
            let req_frontage = if local_stands.len() == 2 {
                pitch as f32 + craft_span
            } else {
                craft_span
            };
            let min_nose_gap = local_stands
                .iter()
                .map(|s| s.y as f32 - craft_len * 0.5 - depth as f32)
                .fold(f32::INFINITY, f32::min);
            let max_tail_over = local_stands
                .iter()
                .map(|s| s.y as f32 + craft_len * 0.5 - ap_z_max as f32)
                .fold(f32::NEG_INFINITY, f32::max);
            let gates = site
                .fixtures
                .iter()
                .filter(|f| f.kind == AirportFixtureKind::Gate)
                .count();
            let claims = site
                .fixtures
                .iter()
                .filter(|f| f.kind == AirportFixtureKind::Claim)
                .count();

            let mut violated: Vec<&'static str> = Vec::new();
            if (frontage as f32) < req_frontage
                || pitch < 42
                || min_nose_gap < 6.0
                || max_tail_over > 0.0
            {
                violated.push("P01_airport_frontage_or_stand_clear");
            }
            if tw_w < req_tw_w || tw_len < 30 {
                violated.push("P02_airport_taxiway_adg_or_stub");
            }
            if gates < site.stands.len() || (site.stands.len() >= 2 && claims < 2) {
                violated.push("P03_airport_gate_or_claim_shortfall");
            }
            if !violated.is_empty() {
                viol_rows += 1;
                for &ax in &violated {
                    *axiom_counts.entry(ax).or_insert(0) += 1;
                }
            }
            let tier_s = format!("{:?}", site.tier);
            airport_lines.push(format!(
                "| {seed} | {tier_s} | {frontage}×{} m | {} (pitch {pitch} m) | {min_nose_gap:.1} m | {max_tail_over:+.1} m | {tw_w}×{tw_len} m | {gates}/{claims} | {} |",
                depth + 1,
                site.stands.len(),
                if violated.is_empty() { "PASS".to_string() } else { violated.join(", ") }
            ));
            let sig_key = format!(
                "airport|{tier_s}|{frontage}x{depth}|tw={tw_w}x{tw_len}|g={gates}|v={}",
                violated.join(",")
            );
            let sig = fnv1a_hex12(&sig_key);
            let entry = buckets.entry(sig).or_insert_with(|| SigBucket {
                count: 0,
                actor_kind: "airport".to_string(),
                room: format!("airport_{}", tier_s.to_lowercase()),
                action: format!("{frontage}x{}", depth + 1),
                garment: format!("tw_{tw_w}x{tw_len}"),
                violated,
                soft_energy_ml: 0,
                sample_ref: (seed, site.id.x, site.id.y),
            });
            entry.count += 1;
        }

        bus_loop_rows += world.bus_loops().count();
        for station in world.subway_stations() {
            subway_rows += 1;
            total_rows += 1;
            let len_m = station.track.len();
            subway_min_m = subway_min_m.min(len_m);
            subway_max_m = subway_max_m.max(len_m);
            subway_sum_m += len_m;
            if len_m >= 60 {
                subway_ge_60 += 1;
            } else if len_m >= 45 {
                subway_45_59 += 1;
            }
            let violated = if len_m < 45 {
                viol_rows += 1;
                *axiom_counts.entry("P08_subway_platform_ratio").or_insert(0) += 1;
                vec!["P08_subway_platform_ratio"]
            } else {
                Vec::new()
            };
            let sig_key = format!("subway|len={len_m}|v={}", violated.join(","));
            let sig = fnv1a_hex12(&sig_key);
            let entry = buckets.entry(sig).or_insert_with(|| SigBucket {
                count: 0,
                actor_kind: "subway".to_string(),
                room: "subway_platform".to_string(),
                action: format!("len_{len_m}m"),
                garment: if len_m >= 45 { "real_scale" } else { "short" }.to_string(),
                violated,
                soft_energy_ml: if len_m < 45 { -1200 } else { 0 },
                sample_ref: (seed, station.id.x, station.id.y),
            });
            entry.count += 1;
        }

        // Sample an 11x11 chunk neighborhood (264 m x 264 m) centered on regional spawn.
        let center = world.spawn().chunk();
        let mut seen_ids = BTreeSet::new();
        let mut plans = Vec::new();
        for dy in -5..=5 {
            for dx in -5..=5 {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                for plan in world.buildings_in_chunk(coord) {
                    if seen_ids.insert(plan.id) {
                        plans.push(plan.clone());
                    }
                }
            }
        }
        let refs: Vec<&BuildingPlan> = plans.iter().collect();
        for plan in &plans {
            bldg_rows += 1;
            total_rows += 1;
            let (viol, jump) = check_building(
                seed,
                plan,
                world.shop_access_at(plan.id),
                &refs,
                &mut buckets,
                &mut axiom_counts,
            );
            if viol {
                viol_rows += 1;
            }
            if jump {
                skyline_jump_rows += 1;
            }
        }

        // Also sample four 7x7-chunk outer downtown transition-ring patches (±640 m from spawn,
        // covering the 440..1050 m ramp band outside the high-rise metro core).
        let spawn = world.spawn();
        for (ox, oy) in [(640, 0), (-640, 0), (0, 640), (0, -640)] {
            let rc = Point::new(spawn.x + ox, spawn.y + oy).chunk();
            let mut r_seen = BTreeSet::new();
            let mut r_plans = Vec::new();
            for dy in -3..=3 {
                for dx in -3..=3 {
                    for plan in world.buildings_in_chunk(ChunkCoord::new(rc.x + dx, rc.y + dy)) {
                        if r_seen.insert(plan.id) {
                            r_plans.push(plan.clone());
                        }
                    }
                }
            }
            for plan in &r_plans {
                ring_bldg_rows += 1;
                ring_max_storeys = ring_max_storeys.max(plan.storeys);
                let max_jump = r_plans
                    .iter()
                    .filter(|n| {
                        n.id != plan.id
                            && n.id.x.abs_diff(plan.id.x) + n.id.y.abs_diff(plan.id.y) <= 28
                    })
                    .map(|n| n.storeys.abs_diff(plan.storeys))
                    .max()
                    .unwrap_or(0);
                if max_jump > 6 {
                    ring_skyline_jump_rows += 1;
                }
            }
        }
    }

    let unique_sigs = buckets.len();
    let ratio = if unique_sigs == 0 {
        0.0
    } else {
        total_rows as f64 / unique_sigs as f64
    };
    let mut viol_list: Vec<(&String, &SigBucket)> = buckets
        .iter()
        .filter(|(_, b)| !b.violated.is_empty())
        .collect();
    viol_list.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(b.0)));
    let mut low_list: Vec<(&String, &SigBucket)> = buckets.iter().collect();
    low_list.sort_by(|a, b| {
        a.1.soft_energy_ml
            .cmp(&b.1.soft_energy_ml)
            .then_with(|| b.1.count.cmp(&a.1.count))
    });

    let subway_avg_m = if subway_rows == 0 {
        0.0
    } else {
        subway_sum_m as f64 / subway_rows as f64
    };
    let subway_min_disp = if subway_rows == 0 { 0 } else { subway_min_m };
    println!(
        "WORLDGEN_AUDIT v={version} seeds={} rows={total_rows} (airports={airport_rows} bus_loops={bus_loop_rows} subways={subway_rows} bldgs={bldg_rows}) unique_sigs={unique_sigs} compression={ratio:.2}x viol_rows={viol_rows} viol_sigs={} core_skyline_jumps={skyline_jump_rows} ring_640m_bldgs={ring_bldg_rows} ring_640m_jumps={ring_skyline_jump_rows} ring_640m_max_st={ring_max_storeys}",
        seeds.len(),
        viol_list.len()
    );
    println!(
        "  SUBWAY_PLATFORMS count={subway_rows} min={subway_min_disp}m avg={subway_avg_m:.1}m max={subway_max_m}m ge60m={subway_ge_60} m45_59={subway_45_59} lt45m={}",
        subway_rows.saturating_sub(subway_ge_60 + subway_45_59)
    );
    for (ax, cnt) in &axiom_counts {
        println!("  AXIOM {ax}: {cnt}");
    }

    if let Some(path) = out_json {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut j = String::from("{\n");
        j.push_str(&format!("  \"files_read\": {},\n", seeds.len()));
        j.push_str(&format!("  \"pack_hashes\": [\"worldgen-v{version}\"],\n"));
        j.push_str(&format!("  \"total_rows\": {total_rows},\n"));
        j.push_str(&format!("  \"airport_rows\": {airport_rows},\n"));
        j.push_str(&format!("  \"bus_loop_rows\": {bus_loop_rows},\n"));
        j.push_str(&format!("  \"subway_rows\": {subway_rows},\n"));
        j.push_str(&format!("  \"subway_min_m\": {subway_min_disp},\n"));
        j.push_str(&format!("  \"subway_avg_m\": {subway_avg_m:.1},\n"));
        j.push_str(&format!("  \"subway_max_m\": {subway_max_m},\n"));
        j.push_str(&format!("  \"subway_ge_60m\": {subway_ge_60},\n"));
        j.push_str(&format!("  \"subway_45_59m\": {subway_45_59},\n"));
        j.push_str(&format!("  \"building_rows\": {bldg_rows},\n"));
        j.push_str(&format!("  \"skyline_jump_rows\": {skyline_jump_rows},\n"));
        j.push_str(&format!("  \"ring_640m_bldgs\": {ring_bldg_rows},\n"));
        j.push_str(&format!(
            "  \"ring_640m_jumps\": {ring_skyline_jump_rows},\n"
        ));
        j.push_str(&format!(
            "  \"ring_640m_max_storeys\": {ring_max_storeys},\n"
        ));
        j.push_str(&format!("  \"unique_signatures\": {unique_sigs},\n"));
        j.push_str(&format!("  \"compression_ratio\": {ratio:.2},\n"));
        j.push_str(&format!("  \"total_violation_rows\": {viol_rows},\n"));
        j.push_str(&format!(
            "  \"unique_violation_signatures\": {},\n",
            viol_list.len()
        ));
        j.push_str("  \"axiom_counts\": {");
        for (i, (ax, cnt)) in axiom_counts.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            j.push_str(&format!("\n    \"{ax}\": {cnt}"));
        }
        if !axiom_counts.is_empty() {
            j.push_str("\n  ");
        }
        j.push_str("},\n  \"violation_signatures\": [");
        let fmt_sig = |sig: &str, b: &SigBucket| -> String {
            let vs: Vec<String> = b.violated.iter().map(|v| format!("\"{v}\"")).collect();
            format!(
                "\n    {{\"sig\":\"{sig}\",\"count\":{},\"actor_kind\":\"{}\",\"room\":\"{}\",\"action\":\"{}\",\"garment\":\"{}\",\"weather\":\"clear\",\"temp_bucket\":\"mild\",\"posture\":\"static\",\"violated_axioms\":[{}],\"soft_energy_ml\":{},\"sample_ref\":[{},{},{}]}}",
                b.count,
                json_esc(&b.actor_kind),
                json_esc(&b.room),
                json_esc(&b.action),
                json_esc(&b.garment),
                vs.join(","),
                b.soft_energy_ml,
                b.sample_ref.0,
                b.sample_ref.1,
                b.sample_ref.2
            )
        };
        for (i, (sig, b)) in viol_list.iter().take(40).enumerate() {
            if i > 0 {
                j.push(',');
            }
            j.push_str(&fmt_sig(sig, b));
        }
        j.push_str("\n  ],\n  \"lowest_soft_energy_signatures\": [");
        for (i, (sig, b)) in low_list.iter().take(25).enumerate() {
            if i > 0 {
                j.push(',');
            }
            j.push_str(&fmt_sig(sig, b));
        }
        j.push_str("\n  ]\n}\n");
        let _ = fs::write(path, j);
    }

    if let Some(path) = out_md {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut m = format!(
            "# Spatial P1 Worldgen Audit (`v{version}`)\n\n- **Rows:** `{total_rows}` (`{airport_rows}` airports, `{bus_loop_rows}` bus loops, `{subway_rows}` subways, `{bldg_rows}` buildings across `{}` seeds)\n- **Subway platforms:** min `{subway_min_disp} m`, avg `{subway_avg_m:.1} m`, max `{subway_max_m} m` (`>=60 m`: `{subway_ge_60}`, `45..59 m`: `{subway_45_59}`, `<45 m`: `{}`)\n- **Skyline jumps (`> 6` storeys within `28 m`):** core `{skyline_jump_rows}` / `{bldg_rows}` bldgs; `±640 m` transition ring `{ring_skyline_jump_rows}` / `{ring_bldg_rows}` bldgs (max `{ring_max_storeys}` storeys)\n- **Unique structural signatures:** `{unique_sigs}` (**`{ratio:.2}×`** compression)\n- **Violations:** `{viol_rows}` rows across `{}` unique signatures\n\n## Axiom Counts\n\n| Axiom | Rows |\n|---|---:|\n",
            seeds.len(),
            subway_rows.saturating_sub(subway_ge_60 + subway_45_59),
            viol_list.len()
        );
        if axiom_counts.is_empty() {
            m.push_str("| *(none)* | 0 |\n");
        } else {
            for (ax, cnt) in &axiom_counts {
                m.push_str(&format!("| `{ax}` | {cnt} |\n"));
            }
        }
        m.push_str("\n## Airport Matrix\n\n| Seed | Tier | Terminal | Stands | Nose Gap | Tail Overhang | Taxiway W×L | Gates/Claims | Status |\n|---:|---|---|---|---:|---:|---|---|---|\n");
        for ln in &airport_lines {
            m.push_str(ln);
            m.push('\n');
        }
        let _ = fs::write(path, m);
    }
}
