//! Print clinical parcel measurements for private comparisons with installed maps.
use std::env;
use worldgen::{
    RoomKind,
    regional::{REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, RoomNodeKind},
};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut seeds = vec![];
    let mut version = REGION_GENERATOR_VERSION;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--version" {
            version = args
                .next()
                .expect("--version requires an integer")
                .parse()
                .unwrap();
        } else {
            seeds.push(arg.parse().expect("seed must be an integer"));
        }
    }
    if seeds.is_empty() {
        seeds = vec![42, 97, 191, 731];
    }
    println!(
        "seed,version,x,y,class,storeys,width,height,plate_cells,grade_room_cells,rooms,wards,ward_areas,examination_areas,beds_per_ward"
    );
    for seed in seeds {
        let region = RegionalWorld::with_version(seed, version).expect("supported region version");
        for b in region.hospitals().chain(region.clinics()) {
            let f = b.resolved_storeys.as_ref().unwrap();
            let topology = f.room_topology();
            let areas = |k| {
                topology
                    .nodes()
                    .iter()
                    .filter(|n| n.kind == RoomNodeKind::Room(k))
                    .map(|n| n.cells.len().to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let xs = b.tiles.iter().map(|p| p.x);
            let ys = b.tiles.iter().map(|p| p.y);
            let grade = f.floor(0).unwrap();
            let wards = b.patient_rooms();
            println!(
                "{seed},{version},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                b.id.x,
                b.id.y,
                if b.is_outpatient_clinic() {
                    "clinic"
                } else {
                    "hospital"
                },
                b.storeys,
                xs.clone().max().unwrap() - xs.min().unwrap() + 1,
                ys.clone().max().unwrap() - ys.min().unwrap() + 1,
                grade.cells.len(),
                grade
                    .cells
                    .iter()
                    .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                    .count(),
                topology
                    .nodes()
                    .iter()
                    .filter(|n| matches!(n.kind, RoomNodeKind::Room(_)))
                    .count(),
                wards.len(),
                wards
                    .iter()
                    .map(|w| w.cells.len().to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
                areas(RoomKind::Examination),
                wards
                    .iter()
                    .map(|room| f
                        .floor(room.entrance.level)
                        .unwrap()
                        .ward_beds(room.cells[0])
                        .len()
                        .to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
}
