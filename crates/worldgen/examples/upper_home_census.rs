//! Enumerate complete attached rows and mixed commercial buildings in fixed metro windows.
#[path = "upper_home_census/setting.rs"]
mod setting;
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingPlan, Point,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::houseplants,
        seating::seating_groups,
        upper_home::upper_rooms,
    },
    region::SettlementKind,
    regional::RegionalWorld,
    storeys::FloorCellKind as Cell,
};

fn export(w: &RegionalWorld, b: &BuildingPlan, row: Point, bays: usize) {
    let Some(s) = b.resolved_storeys.as_ref() else {
        return;
    };
    let grade = s
        .floor(0)
        .unwrap()
        .cells
        .iter()
        .filter(|c| matches!(c.kind, Cell::Room(_)))
        .count();
    for f in &s.floors {
        let rooms = upper_rooms(w.seed(), w.version(), b, f);
        if rooms.is_empty() {
            continue;
        }
        let greenery = houseplants(w.seed(), w.version(), b, f);
        let art = room_dressings(w.seed(), w.version(), b, f);
        let seats = seating_groups(w.seed(), w.version(), b, f);
        for r in rooms {
            let owns = |p| r.cells.binary_search(&p).is_ok();
            let slot = |p: Point| format!("{},{}", p.x, p.y);
            let shelf = r
                .shelves
                .iter()
                .map(|s| format!("{}:{}:{}", slot(s.anchor), s.facing, slot(s.approach)))
                .collect::<Vec<_>>()
                .join(";");
            let gs: Vec<_> = seats.iter().filter(|g| owns(g.seats[0])).collect();
            let plants = greenery
                .iter()
                .filter(|p| owns(p.anchor))
                .map(|p| format!("{:?}:{}", p.species, slot(p.anchor)))
                .collect::<Vec<_>>()
                .join(";");
            let picture_slots = art
                .iter()
                .filter(|m| m.kind == DressingKind::Painting && owns(m.anchor))
                .map(|m| format!("{}:{}", slot(m.anchor), m.facing))
                .collect::<Vec<_>>()
                .join(";");
            let windows = r.frontage.as_ref().map_or_else(
                || "unmanaged".into(),
                |bays| {
                    bays.iter()
                        .map(|bay| {
                            format!(
                                "{}:{}:{},{}",
                                slot(bay.inside),
                                slot(bay.wall.point),
                                bay.outward.0,
                                bay.outward.1
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(";")
                },
            );
            let mut wall_counts = BTreeMap::new();
            for wall in &r.walls {
                *wall_counts
                    .entry(format!("{:?}", wall.relation))
                    .or_insert(0_u32) += 1;
            }
            let walls = wall_counts
                .into_iter()
                .map(|(relation, n)| format!("{relation}:{n}"))
                .collect::<Vec<_>>()
                .join(";");
            let pics = art
                .iter()
                .filter(|m| m.kind == DressingKind::Painting && owns(m.anchor))
                .count();
            println!(
                "{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                w.seed(),
                r.program,
                slot(b.id),
                slot(row),
                bays,
                grade,
                f.level,
                slot(r.entrance.point),
                r.entrance.level,
                slot(r.landing.point),
                slot(r.cells[0]),
                r.cells.len(),
                r.shelves.len(),
                shelf,
                gs.iter().map(|g| g.seats.len()).sum::<usize>(),
                gs.iter().any(|g| g.television.is_some()),
                gs.iter().any(|g| g.coffee_table.is_some()),
                plants,
                pics,
                f.props.iter().filter(|p| owns(p.point)).count(),
                picture_slots,
                windows,
                walls
            );
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args.next().expect("seed").parse().expect("numeric seed");
    let version = std::env::var("UPPER_VERSION")
        .ok()
        .map(|s| s.parse().expect("numeric generator version"))
        .unwrap_or(worldgen::regional::REGION_GENERATOR_VERSION);
    let w = RegionalWorld::with_version(seed, version).expect("supported generator version");
    if std::env::var_os("UPPER_CONTEXT").is_some() {
        let x = args.next().unwrap().parse().unwrap();
        let y = args.next().unwrap().parse().unwrap();
        setting::export(&w, Point::new(x, y));
        return;
    }
    println!(
        "seed\tprogram\tbuilding\trow\tbays\tgrade_rooms_area\tlevel\tunit\tunit_level\tlanding\troom\tarea\tshelves\tshelf_slots\tseats\ttelevision\tcoffee\tplants\tpaintings\tfixture_count\tpicture_slots\tcurtain_bays\twall_relations"
    );
    if let (Some(x), Some(y)) = (args.next(), args.next()) {
        let q = Point::new(x.parse().unwrap(), y.parse().unwrap());
        for b in w.buildings_in_chunk(q.chunk()) {
            let row = w.attached_homes_at(b.id);
            export(
                &w,
                &b,
                row.as_ref().map_or(b.id, |r| r.block),
                row.map_or(1, |r| r.bays.len()),
            );
        }
        return;
    }
    let city = w
        .atlas()
        .settlements()
        .iter()
        .find(|s| s.kind == SettlementKind::Metro)
        .expect("metropolitan district");
    let mut sampled_rows = BTreeSet::new();
    let mut shops = BTreeSet::new();
    let mut selected = BTreeMap::new();
    for offset in [0, -1, 1] {
        let center = Point::new(city.center.x + offset * city.radius / 2, city.center.y);
        let min = Point::new(center.x - 400, center.y - 400);
        let max = Point::new(center.x + 400, center.y + 400);
        let mut sites = w.district_frontages(*city, min, max);
        sites.sort_by_key(|p| {
            (
                p.door.x.abs_diff(center.x) + p.door.y.abs_diff(center.y),
                p.door,
            )
        });
        for parcel in sites {
            if sampled_rows.len() < 8
                && let Some(row) = w.attached_homes_at(parcel.door)
                && row.bays.iter().any(|b| b.door == parcel.door)
                && sampled_rows.insert(row.block)
            {
                for bay in &row.bays {
                    selected.insert(bay.door, (row.block, row.bays.len()));
                }
            }
            if shops.len() < 32
                && parcel.contains_dwellings
                && parcel.contains_retail
                && shops.insert(parcel.door)
            {
                selected.entry(parcel.door).or_insert((parcel.door, 1));
            }
            if sampled_rows.len() >= 8 && shops.len() >= 32 {
                break;
            }
        }
    }
    for (door, (row, bays)) in selected {
        if let Some(b) = w
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|b| b.id == door)
        {
            export(&w, &b, row, bays)
        }
    }
    eprintln!(
        "seed {seed}, {} rows and {} mixed parcels enumerated",
        sampled_rows.len(),
        shops.len()
    );
}
