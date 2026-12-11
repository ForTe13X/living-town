//! Census of every registered upstairs gallery bedroom; argument 1 is the seed,
//! optional argument 2 is the regional generator version (defaults to current).
use std::collections::BTreeMap;
use worldgen::{
    furnishing::lodging::{GuestTwinFit, guest_rooms},
    regional::{REGION_GENERATOR_VERSION, RegionalWorld},
};

#[derive(Default)]
struct Counts {
    rooms: usize,
    requested: usize,
    drawers: usize,
    writing: usize,
    fallback: usize,
    single: usize,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args.next().expect("seed").parse().expect("integer seed");
    let version = args
        .next()
        .map_or(REGION_GENERATOR_VERSION, |s| s.parse().expect("version"));
    let world = RegionalWorld::with_version(seed, version).expect("regional generator");
    println!(
        "version\tseed\tproperty_x\tproperty_y\troom_x\troom_y\tstyle\tbedroom_tiles\tbath_tiles\tfit\tbeds\twide_beds\tdrawers\tbed_lamp\tdesk_lamp\tdesk\tchair\twardrobe\tbookshelf\ttelevision\tpainting\tadornment\tclear_bedroom_tiles\tcounter_bays\tcounter_dressing"
    );
    let mut counts = BTreeMap::<(String, usize), Counts>::new();
    for motel in world.motels().iter().filter(|m| m.gallery().is_some()) {
        let building = motel.plan();
        let f = motel.floor_on(1).unwrap();
        for r in guest_rooms(building, 1) {
            let bedroom = f.room_region(r.entrance, |_| true);
            let area = bedroom.len();
            let clear = area
                - f.props
                    .iter()
                    .filter(|s| bedroom.contains(&s.point))
                    .count();
            let bath_area = f.room_region(r.bath_door, |_| true).len();
            let wide = r.beds.iter().filter(|b| b.companion.is_some()).count();
            let group = counts.entry((format!("{:?}", r.style), area)).or_default();
            group.rooms += 1;
            group.requested += usize::from(r.twin_fit != GuestTwinFit::NotRequested);
            group.drawers += usize::from(r.twin_fit == GuestTwinFit::SharedDrawers);
            group.writing += usize::from(r.twin_fit == GuestTwinFit::SharedWritingTable);
            group.fallback += usize::from(r.twin_fit == GuestTwinFit::Unavailable);
            group.single += usize::from(r.beds.len() == 1 && wide == 1);
            println!(
                "{version}\t{seed}\t{}\t{}\t{}\t{}\t{:?}\t{area}\t{bath_area}\t{:?}\t{}\t{wide}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{clear}\t{}\t{:?}",
                building.id.x,
                building.id.y,
                r.entrance.x,
                r.entrance.y,
                r.style,
                r.twin_fit,
                r.beds.len(),
                r.nightstand.is_some(),
                r.has_lamp,
                r.desk_lamp,
                r.desk.is_some(),
                r.chair.is_some(),
                r.wardrobe.is_some(),
                r.bookshelf.is_some(),
                r.television.is_some(),
                r.painting.is_some(),
                r.adornment.map(|(_, kind)| kind),
                r.counters.len(),
                r.counter_dressing().map(|(_, kind)| kind)
            );
        }
    }
    eprintln!(
        "style\tarea\trooms\trequested\tshared_drawers\tshared_writing_table\tfallback\tone_double"
    );
    for (
        (style, area),
        Counts {
            rooms,
            requested,
            drawers,
            writing,
            fallback,
            single,
        },
    ) in counts
    {
        eprintln!(
            "{style}\t{area}\t{rooms}\t{requested}\t{drawers}\t{writing}\t{fallback}\t{single}"
        );
    }
}
