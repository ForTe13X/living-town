//! One row per connected living room, counting each signed unit independently.
use std::collections::BTreeSet;
use worldgen::{
    BuildingPlan, Point, RoomKind,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::{PlantMount, houseplants},
        seating::seating_groups,
    },
    regional::{REGION_GENERATOR_VERSION, RegionalWorld, SiteKind, TractParcelKind},
    storeys::{FloorCellKind, plan_building},
};

fn rooms(seed: u64, version: u32, cohort: &str, building: &BuildingPlan) {
    let storeys = plan_building(building);
    for floor in &storeys.floors {
        let mut seen = BTreeSet::new();
        let pots = houseplants(seed, version, building, floor);
        let marks = room_dressings(seed, version, building, floor);
        let seats = seating_groups(seed, version, building, floor);
        for c in &floor.cells {
            if c.kind != FloorCellKind::Room(RoomKind::Living) || seen.contains(&c.point) {
                continue;
            }
            let region = floor.room_region(c.point, |_| true);
            let paintings = marks
                .iter()
                .filter(|m| m.kind == DressingKind::Painting && region.contains(&m.anchor))
                .count();
            let legacy_bonsai = marks
                .iter()
                .filter(|m| m.kind == DressingKind::Bonsai && region.contains(&m.anchor))
                .count();
            let mut plants = Vec::new();
            for pot in pots.iter().filter(|p| region.contains(&p.anchor)) {
                let mount = match pot.mount {
                    PlantMount::Floor => "floor",
                    PlantMount::Surface(s)
                        if seats.iter().any(|g| g.side_table == Some(s.point)) =>
                    {
                        "drawers"
                    }
                    PlantMount::Surface(s) if s.role == worldgen::PropRole::Counter => "counter",
                    PlantMount::Surface(_) => "table",
                };
                let glazing = pot
                    .window_facing
                    .map_or(String::from("-"), |s| s.to_string());
                plants.push(format!(
                    "{:?}:{mount}:{}:{}:{}:{}:{glazing}",
                    pot.species, pot.anchor.x, pot.anchor.y, pot.approach.x, pot.approach.y
                ));
            }
            let mut rug_cells = 0;
            let mut rug_edge = Vec::new();
            for group in seats
                .iter()
                .filter(|g| g.seats.first().is_some_and(|p| region.contains(p)))
            {
                if let Some(r) = &group.rug {
                    rug_cells += r.cells.len();
                    rug_edge.extend(
                        r.cells
                            .iter()
                            .skip(2 * group.seats.len())
                            .map(|p| format!("{}:{}", p.x, p.y)),
                    );
                }
            }
            let Point { x, y } = building.id;
            println!(
                "{version}\t{seed}\t{cohort}\t{:?}\t{x}\t{y}\t{}\t{}\t{}\t{}\t{paintings}\t{legacy_bonsai}\t{}\t{}\t{}",
                building.kind,
                floor.level,
                c.point.x,
                c.point.y,
                region.len(),
                plants.join(","),
                rug_cells,
                rug_edge.join(",")
            );
            seen.extend(region);
        }
    }
}
fn main() {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .map(|s| s.parse::<u64>().unwrap())
        .collect();
    let seeds = if args.is_empty() {
        vec![42, 191, 170219, 47071, 15749, 81347]
    } else {
        args
    };
    let version = std::env::var("HOUSEHOLD_VERSION")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(REGION_GENERATOR_VERSION);
    println!(
        "version\tseed\tcohort\tbuilding_kind\tbuilding_x\tbuilding_y\tlevel\troom_x\troom_y\tarea\tpaintings\tbonsai_marks\tplants\trug_cells\trug_edge"
    );
    for seed in seeds {
        let w = RegionalWorld::with_version(seed, version).unwrap();
        let mut ids = BTreeSet::new();
        for home in w
            .fringe_sites()
            .iter()
            .filter_map(|s| w.fringe_house_plan(s.id))
            .take(64)
        {
            ids.insert(home.id);
            rooms(seed, version, "fringe", &home);
        }
        for s in w.studio_transfers().take(24) {
            let b = s.receiver.build_plan(seed);
            if ids.insert(b.id) {
                rooms(seed, version, "studio", &b);
            }
        }
        for (label, parcels) in [
            (
                "tract",
                w.settlement_tracts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect::<Vec<_>>(),
            ),
            (
                "urban",
                w.urban_districts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect(),
            ),
        ] {
            for b in parcels
                .into_iter()
                .filter(|p| p.kind == TractParcelKind::Home)
                .filter_map(|p| p.plan())
                .take(12)
            {
                if ids.insert(b.id) {
                    rooms(seed, version, label, &b);
                }
            }
        }
        for kind in [SiteKind::Apartment, SiteKind::Shop] {
            if let Some(b) = w.find_site(w.spawn(), kind, 128, |b| {
                (b.resolved_storeys.is_some() && !b.dwellings.is_empty() && !ids.contains(&b.id))
                    .then(|| b.clone())
            }) {
                ids.insert(b.id);
                rooms(seed, version, "district", &b);
            }
        }
    }
}
