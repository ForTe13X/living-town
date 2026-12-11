//! Export a generated seating court within its real neighborhood.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point, Terrain,
    regional::{PARK_PAUSE_COURT_REGION_GENERATOR_VERSION, RegionalWorld, TractTile},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: park_court_plan SEED CENTER_X CENTER_Y")?
        .parse()?;
    let center = Point::new(
        args.next().ok_or("missing X")?.parse()?,
        args.next().ok_or("missing Y")?.parse()?,
    );
    let world = RegionalWorld::with_version(seed, PARK_PAUSE_COURT_REGION_GENERATOR_VERSION)
        .ok_or("missing region")?;
    let park = world
        .neighborhood_parks()
        .find(|park| park.center == center)
        .ok_or("no generated park at center")?;
    let court = park
        .pause_court()
        .ok_or("park did not fit a seating court")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tcenter_x\tcenter_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            center.x, center.y, a.x, a.y, b.x, b.y
        )
    };
    let pocket = world
        .urban_district_at(center)
        .and_then(|site| site.pocket_green())
        .is_some_and(|green| green.center == center);
    let name = if pocket {
        "PocketGreen".into()
    } else {
        format!("{:?}", park.kind)
    };
    row(
        "park",
        &name,
        park.min,
        park.max,
        &format!("{:?}", court.size),
    )?;
    let nearest = park
        .frontages
        .iter()
        .copied()
        .min_by_key(|p| p.x.abs_diff(center.x) + p.y.abs_diff(center.y))
        .unwrap_or(center);
    let lo = Point::new(park.min.x.min(nearest.x) - 6, park.min.y.min(nearest.y) - 6);
    let hi = Point::new(
        park.max.x.max(nearest.x + 1) + 6,
        park.max.y.max(nearest.y + 1) + 6,
    );
    row("extent", "Context", lo, hi, "")?;
    for y in lo.y..hi.y {
        for x in lo.x..hi.x {
            let p = Point::new(x, y);
            let label = match park.tile(p) {
                Some(TractTile::Path | TractTile::ParkBench { .. }) if court.cells.contains(&p) => {
                    "Court"
                }
                Some(TractTile::Path | TractTile::ParkBench { .. }) => "Park walk",
                Some(TractTile::Planting) => "Bed",
                Some(TractTile::Lawn) => "Lawn",
                Some(TractTile::PavilionPost) => "Pavilion",
                _ => match world.tile(p).terrain {
                    Terrain::Road | Terrain::Bridge => "Road",
                    Terrain::Pavement => "Sidewalk",
                    Terrain::Floor => "Building",
                    Terrain::Water => "Water",
                    _ => "Ground",
                },
            };
            row("cell", label, p, p, "")?;
        }
    }
    for gate in park.entrances {
        row("gate", "Gate", gate, gate, "")?;
    }
    for door in &park.frontages {
        row("frontage", "Frontage", *door, *door, "")?;
    }
    for plant in park.plants() {
        row(
            "plant",
            &format!("{:?}", plant.kind),
            plant.at,
            plant.at,
            &plant.radius_dm.to_string(),
        )?;
    }
    row("join", "Join", court.join, court.join, "")?;
    for seat in &court.seats {
        row("seat", "Bench", seat.bench, seat.stand, "")?;
        for edge in seat.approach.windows(2) {
            row("walk", "Approach", edge[0], edge[1], "")?;
        }
    }
    Ok(())
}
