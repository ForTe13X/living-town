//! All admitted collector district programs in one region, measured from grade indoor footprints.
use worldgen::{
    furnishing::lodging::{GuestTwinFit, guest_rooms},
    regional::RegionalWorld,
};
fn main() {
    let seed = std::env::args()
        .nth(1)
        .expect("seed")
        .parse()
        .expect("integer seed");
    let world = RegionalWorld::with_version(seed, 60).expect("region");
    println!(
        "seed\tx\ty\tprogram\troad\troad_gap\tcollector_gap\tparking_gap\tn50\tn150\tgrade\tupper\tdeck\tstairs\tdrawer_twins\twriting_twins"
    );
    for m in world.motels() {
        let Some(program) = m.district_fit else {
            continue;
        };
        let d = world.motel_district_measurements(m);
        let rooms = guest_rooms(m.plan(), 1);
        println!(
            "{seed}\t{}\t{}\t{program:?}\t{:?}\t{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            m.site.entrance.x,
            m.site.entrance.y,
            m.road_class,
            f64::from(d.road_distance_squared).sqrt(),
            f64::from(d.access_road_distance_squared).sqrt(),
            f64::from(d.parking_distance_squared).sqrt(),
            d.neighbors_within_50,
            d.neighbors_within_150,
            guest_rooms(m.plan(), 0).len(),
            rooms.len(),
            m.gallery().map_or(0, |g| g.deck.len()),
            m.gallery().map_or(0, |g| g.stairs.len()),
            rooms
                .iter()
                .filter(|r| r.twin_fit == GuestTwinFit::SharedDrawers)
                .count(),
            rooms
                .iter()
                .filter(|r| r.twin_fit == GuestTwinFit::SharedWritingTable)
                .count()
        );
    }
}
