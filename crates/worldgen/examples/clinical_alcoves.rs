//! Natural upper clinical service areas with distinct public and reserve doors.
use worldgen::regional::RegionalWorld;
fn main() {
    let mut seeds: Vec<u64> = std::env::args()
        .skip(1)
        .map(|s| s.parse().expect("integer seed"))
        .collect();
    if seeds.is_empty() {
        seeds.extend([42, 191, 170219]);
    }
    println!(
        "seed\tbuilding_x\tbuilding_y\tsite\tlevel\tpublic_door\tstore_door\twork_tiles\tstore_tiles\tcounters\tshelf_tiles\tnotice_table\tdesktop\twaiting\tbookcase\tplant\tsofa"
    );
    for seed in seeds {
        let world = RegionalWorld::new(seed).unwrap();
        let mut total = 0;
        for h in world.hospitals() {
            let site = if world.medical_campuses().iter().any(|c| c.entrance == h.id) {
                "campus"
            } else {
                "hospital"
            };
            for a in world.clinical_alcoves(h.id) {
                let lounge = a.waiting.as_ref();
                let program = lounge.map_or("none", |w| {
                    if w.facing_seats.is_some() {
                        "opposed"
                    } else {
                        "sofa"
                    }
                });
                let sofa = lounge.map_or_else(
                    || "-".to_owned(),
                    |w| format!("{},{}", w.sofa[0].point.x, w.sofa[0].point.y),
                );
                println!(
                    "{seed}\t{}\t{}\t{site}\t{}\t{},{}\t{},{}\t{}\t{}\t{}\t{}\t{}\t{}\t{program}\t{}\t{}\t{sofa}",
                    h.id.x,
                    h.id.y,
                    a.level,
                    a.public_door.x,
                    a.public_door.y,
                    a.store_door.x,
                    a.store_door.y,
                    a.work_cells.len(),
                    a.store_cells.len(),
                    a.counters.len(),
                    a.shelves.len(),
                    a.notice_table.is_some(),
                    a.desk_computer.is_some(),
                    lounge.is_some_and(|w| w.bookcase.is_some()),
                    a.hall_plant.is_some()
                );
                total += 1;
            }
        }
        let clinics = world.clinics().count();
        let outpatient_fits: usize = world
            .clinics()
            .map(|c| world.clinical_alcoves(c.id).len())
            .sum();
        eprintln!(
            "seed {seed} has {} campuses, {} inpatient facilities (including campuses), {clinics} outpatient clinics, {total} inpatient and {outpatient_fits} outpatient alcoves",
            world.medical_campuses().len(),
            world.hospitals().count()
        );
    }
}
