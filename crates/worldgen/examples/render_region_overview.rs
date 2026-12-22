//! Google-Maps-style multi-zoom cartographic overview exporter + macro spatial-layout metrics.
//! Shares `worldgen::regional::overview_map` with Bevy's live in-game `[M]` slippy atlas.
//! Run: `cargo run --locked --release -p worldgen --example render_region_overview -- [out_dir]`
//! Output directory resolves in order: CLI arg 1, `SURVIVAL_LAB_OVERVIEW_OUT_DIR`, or `local/captures/region-overview`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use worldgen::{
    Point,
    config::WorldgenSpecs,
    region::{
        LandUse, REGION_AREA_KM2, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH,
        RegionAtlas, SettlementKind, WaterBodyKind,
    },
    regional::{
        MapLayers, NonGridTownPlan, UrbanPlanAtlas, overlay_town_arterials, render_region_bbox,
        render_town_z4,
    },
};

fn connected_components(n: usize, edges: &[(usize, usize)]) -> usize {
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for &(a, b) in edges {
        let ra = find(&mut parent, a);
        let rb = find(&mut parent, b);
        if ra != rb {
            parent[ra] = rb;
        }
    }
    (0..n)
        .map(|i| find(&mut parent, i))
        .collect::<BTreeSet<_>>()
        .len()
}

fn analyze_seed(seed: u64, atlas: &RegionAtlas, plan: &UrbanPlanAtlas, label: &str) {
    let s = atlas.settlements();
    let n = s.len();
    let id_map: BTreeMap<u32, usize> = s.iter().enumerate().map(|(i, x)| (x.id, i)).collect();
    let mut nn_sum = 0.0;
    let mut near_river = 0usize;
    let mut near_edge = 0usize;
    let mut reg_near_edge = 0usize;
    let river_pts: Vec<Point> = atlas.rivers().iter().map(|r| r.from).collect();
    for (i, a) in s.iter().enumerate() {
        let mut best = f64::INFINITY;
        for (j, b) in s.iter().enumerate() {
            if i == j {
                continue;
            }
            let d = f64::from(a.center.x - b.center.x).hypot(f64::from(a.center.y - b.center.y));
            if d < best {
                best = d;
            }
        }
        nn_sum += best;
        if river_pts
            .iter()
            .any(|r| f64::from(r.x - a.center.x).hypot(f64::from(r.y - a.center.y)) <= 2_500.0)
        {
            near_river += 1;
        }
        let mx = (a.center.x - REGION_MIN_X).min(REGION_MIN_X + REGION_WIDTH - a.center.x);
        let my = (a.center.y - REGION_MIN_Y).min(REGION_MIN_Y + REGION_HEIGHT - a.center.y);
        if mx.min(my) < 12_000 {
            near_edge += 1;
            if a.kind == SettlementKind::Regional {
                reg_near_edge += 1;
            }
        }
    }
    let area_m2 = f64::from(REGION_WIDTH) * f64::from(REGION_HEIGHT);
    let r_obs = nn_sum / n.max(1) as f64;
    let r_exp = 0.5 / (n as f64 / area_m2).sqrt();
    let ce_r = r_obs / r_exp;

    let mut base_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut chord_water_hits = 0usize;
    let mut chord_pts_sum = 0usize;
    for r in atlas.roads() {
        if let (Some(&a), Some(&b)) = (id_map.get(&r.from), id_map.get(&r.to))
            && a != b
        {
            base_edges.insert((a.min(b), a.max(b)));
        }
    }
    let e0 = base_edges.len();
    let c0 = connected_components(n, &base_edges.iter().copied().collect::<Vec<_>>());
    let mu0 = (e0 + c0).saturating_sub(n);
    let beta0 = e0 as f64 / n.max(1) as f64;

    let mut all_edges = base_edges.clone();
    for ch in plan.gravity_links() {
        if let (Some(&a), Some(&b)) = (id_map.get(&ch.from_id), id_map.get(&ch.to_id))
            && a != b
        {
            all_edges.insert((a.min(b), a.max(b)));
        }
        let pts = ch.polyline();
        chord_pts_sum += pts.len();
        let mut hit = false;
        'chord: for seg in pts.windows(2) {
            for step in 1..4 {
                let t = f64::from(step) / 4.0;
                let p = Point::new(
                    (f64::from(seg[0].x) + f64::from(seg[1].x - seg[0].x) * t) as i32,
                    (f64::from(seg[0].y) + f64::from(seg[1].y - seg[0].y) * t) as i32,
                );
                if atlas.is_lake(p) || atlas.is_inland_water(p) {
                    hit = true;
                    break 'chord;
                }
            }
        }
        if hit {
            chord_water_hits += 1;
        }
    }
    let e1 = all_edges.len();
    let c1 = connected_components(n, &all_edges.iter().copied().collect::<Vec<_>>());
    let mu1 = (e1 + c1).saturating_sub(n);
    let beta1 = e1 as f64 / n.max(1) as f64;
    let avg_chord_pts = chord_pts_sum as f64 / plan.gravity_links().len().max(1) as f64;

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total = 0usize;
    let mut min_e = i32::MAX;
    let mut max_e = i32::MIN;
    for gy in 0..150 {
        let wy = REGION_MIN_Y + gy * (REGION_HEIGHT / 150) + 2_000;
        for gx in 0..60 {
            let wx = REGION_MIN_X + gx * (REGION_WIDTH / 60) + 2_000;
            let p = Point::new(wx, wy);
            if let Some(sp) = atlas.sample(p) {
                let h = atlas.base_height_cm(p) / 100;
                min_e = min_e.min(h);
                max_e = max_e.max(h);
                let k = match sp.land_use {
                    LandUse::Cropland => "crop",
                    LandUse::Pasture => "pasture",
                    LandUse::Woodland => "wood",
                    LandUse::Wetland => "wet",
                    LandUse::Water => "water",
                    _ => "urban",
                };
                *counts.entry(k).or_insert(0) += 1;
                total += 1;
            }
        }
    }
    let inland_lakes = atlas
        .inland_water_bodies()
        .iter()
        .filter(|b| b.kind != WaterBodyKind::Wetland)
        .count();
    let Some(metro) = s.iter().find(|x| x.kind == SettlementKind::Metro) else {
        eprintln!("MAP_STATS seed={seed} mode={label}: skipped (no metro settlement)");
        return;
    };
    let pct = |k: &str| (*counts.get(k).unwrap_or(&0) as f64 / total.max(1) as f64) * 100.0;
    println!(
        "MAP_STATS seed={seed} mode={label} area_km2={REGION_AREA_KM2} V={n} metro_km=({:.0},{:.0}) CE_R={ce_r:.3} nn_km={:.1} near_river={near_river} ({:.1}%) near_edge={near_edge} reg_edge={reg_near_edge} roads_base={e0} beta0={beta0:.3} loops0={mu0} comp0={c0} roads_v8a={e1} beta1={beta1:.3} loops1={mu1} comp1={c1} chord_lake_hits={chord_water_hits}/{} chord_avg_pts={avg_chord_pts:.1} lakes={}+{inland_lakes} rivers={} max_strahler={} elev_m={min_e}..{max_e} lu_pct=(crop:{:.1} past:{:.1} wood:{:.1} wet:{:.1} water:{:.1} urb:{:.1})",
        f64::from(metro.center.x) / 1000.0,
        f64::from(metro.center.y) / 1000.0,
        r_obs / 1000.0,
        near_river as f64 * 100.0 / n.max(1) as f64,
        plan.gravity_links().len(),
        atlas.lakes().len(),
        atlas.rivers().len(),
        atlas.max_strahler_order(),
        pct("crop"),
        pct("pasture"),
        pct("wood"),
        pct("wet"),
        pct("water"),
        pct("urban"),
    );
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("SURVIVAL_LAB_OVERVIEW_OUT_DIR").ok())
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("local/captures/region-overview"));
    fs::create_dir_all(&out_dir).expect("mkdir out_dir");
    let specs = WorldgenSpecs::load_embedded().expect("specs");
    let x0 = f64::from(REGION_MIN_X);
    let y0 = f64::from(REGION_MIN_Y);
    let x1 = f64::from(REGION_MIN_X + REGION_WIDTH);
    let y1 = f64::from(REGION_MIN_Y + REGION_HEIGHT);
    let base_layers = MapLayers::default();
    let z3_layers = MapLayers {
        county_grid: true,
        ..MapLayers::default()
    };

    // Baseline v300 seed 42 reference.
    let a42_v300 = RegionAtlas::new_v2(42);
    let p42_v300 = UrbanPlanAtlas::build_macro(42, &a42_v300, &specs);
    analyze_seed(42, &a42_v300, &p42_v300, "v300_pcgv2");
    render_region_bbox(
        &a42_v300,
        Some(&p42_v300),
        x0,
        y0,
        x1,
        y1,
        480,
        1200,
        base_layers,
        &[],
    )
    .write_ppm(&out_dir.join("s42_z1_v300_ref.ppm"))
    .expect("write v300");

    // Opt-in v8f (`macro_atlas_v2`) across seeds 42, 731, and 573114.
    for seed in [42_u64, 731, 573_114] {
        let a = RegionAtlas::new_macro_v2(seed);
        let p = UrbanPlanAtlas::build_macro(seed, &a, &specs);
        analyze_seed(seed, &a, &p, "v8f_macro_v2");
        render_region_bbox(&a, Some(&p), x0, y0, x1, y1, 480, 1200, base_layers, &[])
            .write_ppm(&out_dir.join(format!("s{seed}_z1_v8f_macro.ppm")))
            .expect("write z1");
        if seed == 42
            && let Some(&metro) = a
                .settlements()
                .iter()
                .find(|s| s.kind == SettlementKind::Metro)
        {
            let mx = f64::from(metro.center.x);
            let my = f64::from(metro.center.y);
            let town = NonGridTownPlan::build_planned(42, &a, metro, &[], true);
            render_region_bbox(
                &a,
                Some(&p),
                mx - 36_000.0,
                my - 36_000.0,
                mx + 36_000.0,
                my + 36_000.0,
                800,
                800,
                base_layers,
                &[],
            )
            .write_ppm(&out_dir.join("s42_z2_v8f_72km.ppm"))
            .expect("write z2");
            let mut z3 = render_region_bbox(
                &a,
                Some(&p),
                mx - 7_500.0,
                my - 7_500.0,
                mx + 7_500.0,
                my + 7_500.0,
                800,
                800,
                z3_layers,
                &[],
            );
            overlay_town_arterials(
                &mut z3,
                &town,
                mx - 7_500.0,
                my - 7_500.0,
                mx + 7_500.0,
                my + 7_500.0,
            );
            z3.write_ppm(&out_dir.join("s42_z3_v8f_15km.ppm"))
                .expect("write z3");
            println!(
                "Z4_STATS seed=42 nodes={} edges={} blocks={} parcels={} buildings={} poly_hearts={}",
                town.nodes.len(),
                town.edges.len(),
                town.blocks.len(),
                town.parcels.len(),
                town.buildings.len(),
                town.polycentric_centers.len(),
            );
            let mut typ_counts: BTreeMap<String, usize> = BTreeMap::new();
            for b in &town.buildings {
                *typ_counts.entry(format!("{:?}", b.typology)).or_default() += 1;
            }
            let rep = town.city_checkup();
            println!(
                "PLACEMENT_STATS seed=42 gsi_gross={:.3} storeys={}..{} mean={:.2} std={:.2} parks={} civic={} brown={} reuse={} wf={} culled={} bike={:.2} filt={:.2} slots={} pass={} types={:?}",
                rep.gsi_gross,
                rep.storey_min,
                rep.storey_max,
                rep.storey_mean,
                rep.storey_std,
                rep.central_parks,
                rep.civic_squares,
                rep.reclaimed_brownfields,
                rep.adaptive_reuse_buildings,
                rep.waterfront_capped_buildings,
                rep.party_faces_culled,
                rep.bike_lane_share,
                rep.freight_filtered_share,
                rep.venue_slots,
                rep.passed,
                typ_counts,
            );
            render_town_z4(
                &town,
                mx - 1_200.0,
                my - 1_200.0,
                mx + 1_200.0,
                my + 1_200.0,
                800,
                800,
                base_layers,
                &[],
            )
            .write_ppm(&out_dir.join("s42_z4_v8f_2p4km.ppm"))
            .expect("write z4");
        }
    }
    println!("OVERVIEW_EXPORT_OK dir={}", out_dir.display());
}
