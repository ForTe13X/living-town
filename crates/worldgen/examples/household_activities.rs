//! Inspect private sitting rooms at signed building addresses on one seed.
//! Reads tab-separated x/y addresses from stdin. Pass --fixtures for operating squares.
use std::io::{self, BufRead};
use worldgen::{
    Point,
    furnishing::{
        activity::{ActivityKind, ActivityRole},
        upper_home::UpperProgram,
    },
    regional::RegionalWorld,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .expect("world seed")
        .parse()
        .expect("numeric seed");
    let fixtures = args.next().as_deref() == Some("--fixtures");
    let world =
        RegionalWorld::with_version(seed, worldgen::regional::REGION_GENERATOR_VERSION).unwrap();
    println!(
        "seed\tbuilding\tlevel\tentrance\tarea\tstudy\tdining\tmusic\tbookcases\tdining_chairs\tstudy_desks\trug_squares\tpantry\tpantry_approach\tpantry_added"
    );
    let xy = |p: Point| format!("{},{}", p.x, p.y);
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let Some((x, y)) = line.split_once('\t') else {
            continue;
        };
        let id = Point::new(x.trim().parse().expect("x"), y.trim().parse().expect("y"));
        let Some(b) = world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
        else {
            continue;
        };
        let Some(levels) = b.resolved_storeys.as_ref() else {
            continue;
        };
        for (z, rooms) in &levels.upper_home {
            for room in rooms
                .iter()
                .filter(|r| r.program == UpperProgram::ShopSitting)
            {
                let has = |kind| u8::from(room.activities.iter().any(|g| g.kind == kind));
                let count = |role| {
                    room.activities
                        .iter()
                        .flat_map(|g| &g.fixtures)
                        .filter(|s| s.role == role)
                        .count()
                };
                println!(
                    "{seed}\t{}\t{z}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    xy(id),
                    xy(room.entrance.point),
                    room.cells.len(),
                    has(ActivityKind::Study),
                    has(ActivityKind::Dining),
                    has(ActivityKind::Music),
                    count(ActivityRole::Bookcase),
                    count(ActivityRole::DiningChair),
                    count(ActivityRole::ComputerDesk) + count(ActivityRole::LampDesk),
                    room.activities.iter().map(|g| g.rug.len()).sum::<usize>(),
                    room.pantry.map(|s| xy(s.point)).unwrap_or_default(),
                    room.pantry.map(|s| xy(s.approach)).unwrap_or_default(),
                    u8::from(room.pantry.is_some_and(|s| s.added))
                );
                if fixtures {
                    for g in &room.activities {
                        eprintln!("{g:?}");
                    }
                }
            }
        }
    }
}
